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
use forge_core::redact::Redactor;
use serde_json::{Map, Value};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

/// The most of a `.env` file read for its values.
const MAX_DOTENV: u64 = 256 * 1024;

/// A redactor for a run working in `root`, or for text about no project.
pub async fn redactor(daemon: &Daemon, root: Option<&Path>) -> Redactor {
    with_dotenv(daemon, root.map(Path::to_path_buf).into_iter().collect()).await
}

/// A redactor for text about any project of the factory, such as a bot's
/// memories: with the `.env` values of every project linked to it here.
pub async fn for_factory(daemon: &Daemon, host: &FactoryHost) -> Redactor {
    let roots = host.local.projects().into_iter().map(|p| p.path).collect();
    with_dotenv(daemon, roots).await
}

async fn with_dotenv(daemon: &Daemon, roots: Vec<PathBuf>) -> Redactor {
    let mut kept = daemon.cfg.secrets.seen();
    let login = daemon.login_env().await;
    kept.extend(
        login
            .iter()
            .filter(|(name, _)| looks_secret(name))
            .map(|(_, v)| v.clone()),
    );
    kept.extend(
        login_env::own_env()
            .into_iter()
            .filter(|(name, _)| looks_secret(name))
            .map(|(_, v)| v),
    );
    let secrets = Redactor::new(kept);
    if roots.is_empty() {
        return secrets;
    }
    let found = tokio::task::spawn_blocking(move || {
        roots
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
        let small_file =
            std::fs::metadata(entry.path()).is_ok_and(|m| m.is_file() && m.len() <= MAX_DOTENV);
        if !is_dotenv || !small_file {
            continue;
        }
        if let Ok(text) = std::fs::read_to_string(entry.path()) {
            values.extend(parse_dotenv(&text));
        }
    }
    values
}

/// `KEY=value` lines, with `export`, quotes and comments handled.
fn parse_dotenv(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let line = line.strip_prefix("export ").unwrap_or(line);
            if line.starts_with('#') {
                return None;
            }
            let (_, value) = line.split_once('=')?;
            let value = value.trim();
            let value = match value.chars().next() {
                Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or(""),
                _ => value.split(" #").next().unwrap_or(value).trim(),
            };
            (!value.is_empty()).then(|| value.to_string())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
