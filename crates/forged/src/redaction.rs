//! Which secrets to remove from what bots and people see (spec §16.2).
//!
//! The values come from what forged holds: secrets it has read or stored
//! (every secret a factory's bots are granted is read as the factory
//! loads), variables in your login environment and its own whose names say
//! they're secret, and the `.env` files at the top of the project.
//! Key-shaped tokens are removed whatever their source.

use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::platform::login_env;
use crate::platform::sandbox::walled;
use forge_core::redact::Redactor;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// The most of a `.env` file read for its values.
const MAX_DOTENV: u64 = 256 * 1024;

/// A redactor for a run working in `root`, or for text about no project.
/// A run in a copy of a commit has no `.env` that Git ignores beside it,
/// but its commands can read your checkout's: those values too, also once
/// that checkout is unlinked.
pub async fn redactor(daemon: &Daemon, root: Option<&Path>) -> Redactor {
    let root = root.map(Path::to_path_buf);
    let folders = linked_roots(daemon);
    with_dotenv(daemon, move || workspace_roots(root.as_deref(), folders)).await
}

/// The workspace and linked checkouts of the same repository, even once
/// unlinked: a copy's commands can still read their ignored `.env` files.
fn workspace_roots(root: Option<&Path>, folders: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = root.map(Path::to_path_buf).into_iter().collect();
    if let Some(repo) = root.and_then(walled::shared) {
        let shares =
            |at: &PathBuf| root != Some(at.as_path()) && walled::shared(at).as_ref() == Some(&repo);
        roots.extend(folders.into_iter().filter(shares));
    }
    roots
}

/// Every folder bots work in or have worked in here, of any factory. It's
/// read from memory: looking at the folders themselves is blocking work.
fn linked_roots(daemon: &Daemon) -> Vec<PathBuf> {
    daemon
        .hosts()
        .into_iter()
        .flat_map(|h| h.local.once_worked_in())
        .collect()
}

/// A redactor for text about any project of the factory, such as a bot's
/// memories: with the `.env` values of every folder linked to it here, now
/// or before, since what bots wrote then stays, and of every card's copy.
pub async fn for_factory(daemon: &Daemon, host: &FactoryHost) -> Redactor {
    for_factory_in(daemon, host, None).await
}

/// Factory-wide text read in a workspace, such as stored card comments.
/// Keep both scopes before clipping or paging: a copy can have `.env`
/// values of its own, beyond those of the factory's linked checkouts.
pub async fn for_factory_in(daemon: &Daemon, host: &FactoryHost, root: Option<&Path>) -> Redactor {
    let root = root.map(Path::to_path_buf);
    let folders = linked_roots(daemon);
    let mut factory = host.local.once_worked_in();
    // What a run starts from is written before it's placed in its card's
    // copy: the values there have to be known without its root.
    let copies = host.store.read(forge_store::card_copies::paths).await;
    match copies {
        Ok(copies) => factory.extend(copies.into_iter().map(PathBuf::from)),
        Err(error) => tracing::warn!(%error, "could not read copy paths for redaction"),
    }
    with_dotenv(daemon, move || {
        let mut roots = workspace_roots(root.as_deref(), folders);
        roots.extend(factory);
        roots.sort();
        roots.dedup();
        roots
    })
    .await
}

/// What forged holds, and the `.env` values in `roots`, which is called
/// where it may block.
async fn with_dotenv(
    daemon: &Daemon,
    roots: impl FnOnce() -> Vec<PathBuf> + Send + 'static,
) -> Redactor {
    let mut kept = daemon.cfg.secrets.seen();
    let login = daemon.login_env().await;
    kept.extend(
        login
            .iter()
            .filter(|(name, value)| holds_secret(name, value))
            .map(|(_, v)| v.clone()),
    );
    kept.extend(
        login_env::own_env()
            .into_iter()
            .filter(|(name, value)| holds_secret(name, value))
            .map(|(_, v)| v),
    );
    let secrets = Redactor::new(kept);
    let found = tokio::task::spawn_blocking(move || {
        roots()
            .iter()
            .flat_map(|r| dotenv_values(r))
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    secrets.and_found(found)
}

/// `value` without `secrets`: each name, text and number in it by itself,
/// so that what's hidden in one hides nothing beside it. A name is cleared
/// as [`Redactor::name`] has it, and none is lost for reading like another.
pub fn json(value: Value, secrets: &Redactor) -> Value {
    cleared(value, secrets, Redactor::name)
}

/// `value` as [`json`] has it, but each name cleared as a text is: for the
/// log, where no name is shown for you to judge it by.
pub fn json_logged(value: Value, secrets: &Redactor) -> Value {
    cleared(value, secrets, Redactor::redact)
}

fn cleared(
    value: Value,
    secrets: &Redactor,
    names: for<'t> fn(&Redactor, &'t str) -> Cow<'t, str>,
) -> Value {
    match value {
        Value::String(text) => secrets.redact(&text).into_owned().into(),
        Value::Number(n) => match secrets.redact(&n.to_string()) {
            Cow::Borrowed(_) => n.into(),
            Cow::Owned(hidden) => hidden.into(),
        },
        Value::Array(each) => each
            .into_iter()
            .map(|v| cleared(v, secrets, names))
            .collect(),
        Value::Object(fields) => {
            let mut clear = Map::new();
            for (name, value) in fields {
                let name = names(secrets, &name).into_owned();
                let mut unlike = name.clone();
                let mut nth = 1;
                while clear.contains_key(&unlike) {
                    nth += 1;
                    unlike = format!("{name} ({nth})");
                }
                clear.insert(unlike, cleared(value, secrets, names));
            }
            clear.into()
        }
        plain @ (Value::Null | Value::Bool(_)) => plain,
    }
}

/// Whether a variable holds a secret, as far as its name says.
fn holds_secret(name: &str, value: &str) -> bool {
    looks_secret(name) && !names_a_git_setting(name, value)
}

/// Whether a variable is one git takes a setting's name from
/// (`GIT_CONFIG_KEY_0=core.fsmonitor`, as Forge gives a command, spec §8.6):
/// `KEY` isn't a secret's there. A name with an address in it, which has a
/// `/` or an `@`, may carry a password: `url.https://me:pw@host/.insteadOf`.
fn names_a_git_setting(name: &str, value: &str) -> bool {
    let numbered = name
        .strip_prefix("GIT_CONFIG_KEY_")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    let plain = |b: u8| b.is_ascii_alphanumeric() || b".-:".contains(&b);
    numbered && value.contains('.') && value.bytes().all(plain)
}

/// Whether a variable's name says it holds a secret.
fn looks_secret(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    if name.ends_with("_SOCK") || name.ends_with("PATH") || name.ends_with("_FILE") {
        return false;
    }
    [
        "KEY",
        "TOKEN",
        "SECRET",
        "PASSWORD",
        "PASSWD",
        "CREDENTIAL",
        "AUTH",
    ]
    .iter()
    .any(|word| name.contains(word))
}

/// The values in the `.env` files at the top of a project: `.env`,
/// `.env.local` and the like.
fn dotenv_values(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut values = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let is_dotenv = name
            .to_str()
            .is_some_and(|n| n == ".env" || n.starts_with(".env."));
        // Through a symlink too: `cat .env` reads what it points to.
        if !is_dotenv || !std::fs::metadata(entry.path()).is_ok_and(|m| m.is_file()) {
            continue;
        }
        let mut bytes = Vec::new();
        let read = std::fs::File::open(entry.path())
            .and_then(|file| file.take(MAX_DOTENV).read_to_end(&mut bytes));
        if read.is_ok() {
            // A command's output has the same mark for a byte that isn't text.
            values.extend(parse_dotenv(&String::from_utf8_lossy(&bytes)));
        }
    }
    values
}

/// `KEY=value` lines, with `export`, quotes and comments handled. Each line
/// of a quoted value of several is a value: a command may print one alone.
fn parse_dotenv(text: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((_, value)) = line.split_once('=').filter(|_| !line.starts_with('#')) else {
            continue;
        };
        let value = value.trim();
        let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            values.push(value.split(" #").next().unwrap_or(value).trim());
            continue;
        };
        let value = &value[1..];
        if let Some((value, _)) = value.split_once(quote) {
            values.push(value);
            continue;
        }
        values.push(value);
        // The lines up to the one that closes it, if one does. They're read
        // on their own too: a quote left open hides no value after it.
        let mut rest = lines.clone();
        if let Some(last) = rest.clone().position(|l| l.contains(quote)) {
            values.extend(rest.by_ref().take(last));
            values.extend(rest.next().and_then(|l| l.split(quote).next()));
        }
    }
    let values = values.into_iter().map(str::trim).filter(|v| !v.is_empty());
    values.map(String::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn factory_text_in_a_workspace_keeps_both_sets_of_secrets() {
        let (_home, daemon, host) = crate::testing::forged_with_factory().await;
        let linked = tempfile::tempdir().expect("linked checkout");
        let workspace = tempfile::tempdir().expect("unlinked workspace");
        host.local
            .link(
                forge_core::Slug::new("other").expect("folder name"),
                linked.path().to_path_buf(),
            )
            .expect("linked");
        forge_testkit::write(linked.path(), ".env", "TOKEN=dummy-linked-value\n");
        forge_testkit::write(workspace.path(), ".env", "TOKEN=dummy-workspace-value\n");
        let secrets = for_factory_in(&daemon, &host, Some(workspace.path())).await;
        assert_eq!(
            secrets.redact("before dummy-linked-value / dummy-workspace-value after"),
            "before [redacted] / [redacted] after"
        );
        let factory = for_factory(&daemon, &host).await;
        assert_eq!(
            factory.redact("before dummy-linked-value / dummy-workspace-value after"),
            "before [redacted] / dummy-workspace-value after",
            "the workspace's value is not already in the factory scope"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn path_discovery_and_dotenv_reads_run_off_the_async_thread() {
        let (_home, daemon, _host) = crate::testing::forged_with_factory().await;
        let folder = tempfile::tempdir().expect("synthetic root");
        forge_testkit::write(folder.path(), ".env", "TOKEN=dummy-worker-value\n");
        let root = folder.path().to_path_buf();
        let calling_thread = std::thread::current().id();
        let secrets = with_dotenv(&daemon, move || {
            assert_ne!(
                std::thread::current().id(),
                calling_thread,
                "root discovery must not block Tokio"
            );
            workspace_roots(Some(&root), Vec::new())
        })
        .await;
        assert_eq!(secrets.redact("dummy-worker-value"), "[redacted]");
    }

    #[test]
    fn dotenv_values_are_read_as_written() {
        let text = "# a comment\nAPI_TOKEN=plain-value-1\nexport DB_PASSWORD=\"quoted value 2\"\n\
                    SINGLE='single-3' # note\nTRAILING=bare-value-4 # note\nEMPTY=\nnot a line\n";
        assert_eq!(
            parse_dotenv(text),
            [
                "plain-value-1",
                "quoted value 2",
                "single-3",
                "bare-value-4"
            ]
        );
    }

    #[test]
    fn a_quoted_value_of_several_lines_is_each_of_them() {
        let text = "KEY='{\n  \"private\": \"line-two\",\n  end-of-it' # note\nB=\"left open\n\
                    C=still-read\n";
        assert_eq!(
            parse_dotenv(text),
            [
                "{",
                "\"private\": \"line-two\",",
                "end-of-it",
                "left open",
                "still-read"
            ]
        );
    }

    #[test]
    fn secret_names_are_told_from_paths() {
        for name in [
            "XAI_API_KEY",
            "GITHUB_TOKEN",
            "db_password",
            "AWS_SECRET_ACCESS_KEY",
        ] {
            assert!(looks_secret(name), "{name}");
        }
        for name in [
            "PATH",
            "SSH_AUTH_SOCK",
            "HOME",
            "KEYCHAIN_PATH",
            "GOOGLE_APPLICATION_CREDENTIALS_FILE",
        ] {
            assert!(!looks_secret(name), "{name}");
        }
    }

    #[test]
    fn a_git_settings_name_is_no_secret() {
        for (name, value) in [
            ("GIT_CONFIG_KEY_0", "core.fsmonitor"),
            ("GIT_CONFIG_KEY_12", "gpg.x509.program"),
            ("GIT_CONFIG_KEY_3", "remote.my-fork.skipFetchAll"),
            ("GIT_CONFIG_KEY_20", "url.refused-by-forge::.insteadOf"),
        ] {
            assert!(!holds_secret(name, value), "{name}={value}");
        }
    }

    #[test]
    fn what_only_resembles_a_git_settings_name_is_a_secret() {
        for (name, value) in [
            // An address may carry a password.
            (
                "GIT_CONFIG_KEY_0",
                "url.https://me:pass.word@host/.insteadOf",
            ),
            ("GIT_CONFIG_KEY_0", "url.me:pw@host:.insteadOf"),
            ("GIT_CONFIG_KEY_0", "url.https://host/t0ken/.insteadOf"),
            ("GIT_CONFIG_KEY_0", "credential.my_token.helper"),
            // No setting has a name without a dot.
            ("GIT_CONFIG_KEY_0", "hunter2"),
            // Not a variable git takes a setting's name from.
            ("GIT_CONFIG_KEY", "core.fsmonitor"),
            ("GIT_CONFIG_KEY_", "core.fsmonitor"),
            ("GIT_CONFIG_KEY_1_TOKEN", "core.fsmonitor"),
            ("GIT_CONFIG_KEY_x", "core.fsmonitor"),
            ("git_config_key_1", "core.fsmonitor"),
            ("MY_GIT_CONFIG_KEY_1", "core.fsmonitor"),
            ("GIT_TOKEN", "core.fsmonitor"),
            ("GITHUB_TOKEN", "core.fsmonitor"),
        ] {
            assert!(holds_secret(name, value), "{name}={value}");
        }
    }

    #[test]
    fn what_hides_a_part_of_json_hides_nothing_beside_it() {
        let secrets = Redactor::new(["kept-value-1", "kept-value-2"].map(String::from))
            .and_found(["1234567890", "\",\"force\":true,\"x\":\"", "force_it"].map(String::from));
        let value = serde_json::json!({
            "a": 1_234_567_890, "b": "\",\"force\":true,\"x\":\"", "force": true, "force_it": true,
            "kept-value-1": [1], "kept-value-2": [2, "kept-value-2"],
        });
        let clear = serde_json::json!({
            "a": "[redacted]", "b": "[redacted]", "force": true, "force_it": true,
            "[redacted]": [1], "[redacted] (2)": [2, "[redacted]"],
        });
        assert_eq!(json(value, &secrets), clear);
        assert_eq!(json(clear.clone(), &secrets), clear, "cleared again");
    }

    #[test]
    fn only_dotenv_files_at_the_top_are_read() {
        let dir = tempfile::tempdir().unwrap();
        forge_testkit::write(dir.path(), ".env", "A=from-dot-env\n");
        forge_testkit::write(dir.path(), ".env.local", "B=from-env-local\n");
        forge_testkit::write(dir.path(), "env.txt", "C=not-a-dotenv\n");
        forge_testkit::write(dir.path(), "sub/.env", "D=too-deep-value\n");
        let mut found = dotenv_values(dir.path());
        found.sort();
        assert_eq!(found, ["from-dot-env", "from-env-local"]);
    }

    /// One bad byte, or a file too big to read whole, hides no value it has.
    #[test]
    fn a_dotenv_that_isnt_plain_text_or_is_big_gives_its_values() {
        let dir = tempfile::tempdir().unwrap();
        let latin = b"# caf\xe9\nA=beside-a-bad-byte\nB=b\xe9ta-value\n";
        std::fs::write(dir.path().join(".env"), latin).unwrap();
        let big = format!("C=before-the-rest\n#{}\n", "x".repeat(300 * 1024));
        forge_testkit::write(dir.path(), ".env.local", &big);
        let mut found = dotenv_values(dir.path());
        found.sort();
        assert_eq!(
            found,
            ["before-the-rest", "beside-a-bad-byte", "b\u{fffd}ta-value"]
        );
    }

    #[test]
    fn a_dotenv_that_is_a_symlink_is_read_where_it_points() {
        let dir = tempfile::tempdir().unwrap();
        forge_testkit::write(
            dir.path(),
            "secrets/prod.env",
            "A=through-the-link
",
        );
        let project = dir.path().join("app");
        std::fs::create_dir_all(&project).unwrap();
        std::os::unix::fs::symlink(dir.path().join("secrets/prod.env"), project.join(".env"))
            .unwrap();
        assert_eq!(dotenv_values(&project), ["through-the-link"]);
    }
}
