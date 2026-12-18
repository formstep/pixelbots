//! A pull request's commits, fetched from GitHub with your token (ADR 10).
//!
//! forged fetches them from the address it makes itself, from GitHub's API
//! address in its config and the repository a project is tied to, not from
//! `origin`, which a bot could write. The token is written to git's file 3
//! alone ([`crate::git::fetch_pulls`]): it's in no variable or argument a
//! process list shows. The credential helper forged gives git hands it on
//! only when git asks for that protocol, host and repository, so never to
//! another address; and git follows no redirect. A repository whose own
//! config could send the request elsewhere or read it on the way
//! ([`STEERS`]) isn't given the token.

use crate::git;
use forge_core::github::Repo;
use std::path::Path;

/// What a repository's own config may set that could send git's request,
/// and the token with it, elsewhere, let it be read on the way, or run a
/// helper of its own: another address for an address, any `http` setting
/// (a proxy, certificates, headers), a remote's proxy or helper program,
/// the address of a remote named for an address (git reads the config of
/// the remote named as what it fetches, and forged fetches an address), an
/// included file, a credential setting. git lists a key with its last part
/// in lowercase.
const STEERS: &str = r"^(url\..+\.(insteadof|pushinsteadof)|http\..+|remote\..+\.(proxy|proxyauthmethod|vcs)|remote\..*[:/].*\.(url|pushurl)|include\..+|includeif\..+|credential\..+)$";

/// Where git fetches a repository from, and what git must ask the
/// credential helper for to be given the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    url: String,
    protocol: String,
    host: String,
    path: String,
}

/// Where git reaches `repo` on the GitHub whose API is at `api`.
///
/// On `github.com` for `api.github.com`, on a GitHub Enterprise's own host
/// for its `/api/v3`, and on the API's own address on this Mac (a GitHub
/// stand-in). `None` for any other API, or one a token wouldn't be private
/// on the way to.
pub fn place(api: &str, repo: &Repo) -> Option<Place> {
    use forge_core::address::{keeps_secrets, on_this_mac};
    if !keeps_secrets(api) {
        return None;
    }
    let parsed = url::Url::parse(api).ok()?;
    let (name, path) = (parsed.host_str()?, parsed.path().trim_end_matches('/'));
    let web = match path {
        "" if name == "api.github.com" => "github.com",
        "/api/v3" => name,
        "" if on_this_mac(api) => name,
        _ => return None,
    };
    let host = match parsed.port() {
        Some(port) => format!("{web}:{port}"),
        None => web.to_string(),
    };
    let protocol = parsed.scheme().to_string();
    let path = format!("{repo}.git");
    // Each is put in the helper's script between single quotes.
    let plain = |s: &str| {
        s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.:/[]".contains(c))
    };
    if ![&protocol, &host, &path].into_iter().all(|s| plain(s)) {
        return None;
    }
    Some(Place {
        url: format!("{protocol}://{host}/{path}"),
        protocol,
        host,
        path,
    })
}

/// Fetch the commits of pull requests `numbers` from `place` into the
/// repository at `cwd`, with `token`. `env` must come from
/// [`git::safe_env`].
pub async fn pulls(
    cwd: &Path,
    env: &[(String, String)],
    place: &Place,
    token: &str,
    numbers: &[u64],
) -> Result<(), String> {
    if numbers.is_empty() {
        return Ok(());
    }
    let steering = git::repo_settings(cwd, env, STEERS).await?;
    if let Some(key) = steering.first() {
        return Err(format!(
            "the project's own git config sets `{key}`, which could send your GitHub token \
             elsewhere, so it isn't given"
        ));
    }
    let env = git::with_settings(env, &settings(place));
    let fetched = git::fetch_pulls(cwd, &env, &place.url, numbers, &credentials(token)?).await;
    // What git says is logged and may be shown: never with the token in it.
    fetched.map_err(|said| said.replace(token, "[redacted]"))
}

/// What the credential helper gives git: the token, as GitHub takes it.
fn credentials(token: &str) -> Result<String, String> {
    if token.contains(['\n', '\0']) {
        return Err("the GitHub token can't be given to git".into());
    }
    Ok(format!("username=x-access-token\npassword={token}\n"))
}

/// The settings a fetch from `place` runs with, after Forge's own: the
/// credential helpers any config names are dropped for forged's
/// ([`helper`]), git tells it the repository too, and follows no redirect.
fn settings(place: &Place) -> Vec<(String, String)> {
    [
        ("credential.helper", String::new()),
        ("credential.helper", helper(place)),
        ("credential.useHttpPath", "true".into()),
        ("http.followRedirects", "false".into()),
        // Your own config may say otherwise for this address alone.
        (
            &format!("http.{}.followRedirects", place.url),
            "false".into(),
        ),
        // Nothing git would start while it has the token: no `gc` or
        // maintenance after the fetch, nor what lists another store's refs
        // or objects.
        ("gc.auto", "0".into()),
        ("maintenance.auto", "false".into()),
        ("core.alternateRefsCommand", String::new()),
        ("gc.recentObjectsHook", String::new()),
    ]
    .map(|(key, value)| (key.to_string(), value))
    .into()
}

/// A credential helper that reads what git asks for and, if it's `place`'s
/// protocol, host and repository, hands on what's on file 3. It holds no
/// secret itself.
fn helper(place: &Place) -> String {
    format!(
        "!f() {{ test \"$1\" = get || exit 0; p=; h=; a=; \
         while IFS= read -r l && test -n \"$l\"; do case \"$l\" in \
         protocol=*) p=\"${{l#protocol=}}\";; host=*) h=\"${{l#host=}}\";; \
         path=*) a=\"${{l#path=}}\";; esac; done; \
         test \"$p\" = '{}' && test \"$h\" = '{}' && test \"$a\" = '{}' && cat <&3; }}; f",
        place.protocol, place.host, place.path
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> Repo {
        Repo::parse("acme/shop").expect("a repository")
    }

    #[test]
    fn git_reaches_github_where_its_api_says() {
        let url = |api: &str| place(api, &repo()).map(|p| p.url);
        for (api, at) in [
            ("https://api.github.com", "https://github.com/acme/shop.git"),
            (
                "https://api.github.com/",
                "https://github.com/acme/shop.git",
            ),
            (
                "https://ghe.example.com/api/v3",
                "https://ghe.example.com/acme/shop.git",
            ),
            (
                "https://ghe.example.com:8443/api/v3/",
                "https://ghe.example.com:8443/acme/shop.git",
            ),
            (
                "http://127.0.0.1:4000",
                "http://127.0.0.1:4000/acme/shop.git",
            ),
        ] {
            assert_eq!(url(api).as_deref(), Some(at), "{api}");
        }
        for api in [
            // Not private on the way.
            "http://api.github.com",
            "http://ghe.example.com/api/v3",
            // No GitHub address Forge knows the git address of.
            "https://example.com",
            "https://ghe.example.com/api",
            "http://127.0.0.1:4000/api",
            "ftp://api.github.com",
            // What would end the helper's quotes.
            "https://gh'e.example/api/v3",
        ] {
            assert_eq!(url(api), None, "{api}");
        }
    }

    /// The helper gives what's on file 3 only to what was asked for, and
    /// holds nothing of the token itself.
    #[tokio::test]
    async fn the_helper_gives_the_token_only_for_its_repository() {
        let place = place("https://api.github.com", &repo()).expect("a place");
        let script = helper(&place);
        assert!(!script.contains("ghp_"), "{script}");
        let script = script.strip_prefix('!').expect("a shell helper");
        let ask = |asked: &'static str| {
            let script = script.to_string();
            async move {
                use tokio::io::AsyncWriteExt;
                let run = format!("exec 3<&0; {script} get <<'EOF'\n{asked}\nEOF");
                let mut child = tokio::process::Command::new("/bin/sh")
                    .args(["-c", &run])
                    .stdin(std::process::Stdio::piped())
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .expect("sh");
                let mut stdin = child.stdin.take().expect("stdin");
                stdin
                    .write_all(b"password=ghp_kept\n")
                    .await
                    .expect("written");
                drop(stdin);
                let out = child.wait_with_output().await.expect("ran");
                String::from_utf8_lossy(&out.stdout).into_owned()
            }
        };
        let right = "protocol=https\nhost=github.com\npath=acme/shop.git\n";
        assert_eq!(ask(right).await, "password=ghp_kept\n");
        for wrong in [
            "protocol=http\nhost=github.com\npath=acme/shop.git\n",
            "protocol=https\nhost=github.com.evil.example\npath=acme/shop.git\n",
            "protocol=https\nhost=evil.example\npath=acme/shop.git\n",
            "protocol=https\nhost=github.com\npath=acme/other.git\n",
            "protocol=https\nhost=github.com\n",
            "protocol=https\npath=acme/shop.git\n",
        ] {
            assert_eq!(ask(wrong).await, "", "{wrong}");
        }
    }

    /// A folder for a fake `git` outside the temporary folders, whose
    /// programs forged doesn't start (`git::absolute_path`).
    fn outside_temp() -> tempfile::TempDir {
        let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
        tempfile::tempdir_in(target).expect("a folder")
    }

    /// The token reaches git on file 3 alone: in no variable, argument or
    /// stdin of it.
    #[tokio::test]
    async fn the_token_is_on_gits_file_3_alone() {
        let dir = outside_temp();
        let saw = dir.path().display().to_string();
        let records = "#!/bin/sh\nenv > \"$SAW/env\"; printf '%s\\n' \"$@\" > \"$SAW/args\"\n\
                       cat <&3 > \"$SAW/fd3\"; cat > \"$SAW/stdin\"\n";
        forge_testkit::write(dir.path(), "git", records);
        let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(dir.path().join("git"), runs).expect("it may run");
        let env = [("PATH", format!("{saw}:/usr/bin:/bin")), ("SAW", saw)];
        let env: Vec<(String, String)> = env.map(|(k, v)| (k.to_string(), v)).into();
        let place = place("https://api.github.com", &repo()).expect("a place");
        let env = git::with_settings(&env, &settings(&place));
        let given = credentials("ghp_kept_0123456789").expect("credentials");
        git::fetch_pulls(dir.path(), &env, &place.url, &[7], &given)
            .await
            .expect("fetched");
        let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).expect(name);
        assert_eq!(read("fd3"), given);
        for name in ["env", "args", "stdin"] {
            assert!(!read(name).contains("ghp_kept"), "{name}: {}", read(name));
        }
        assert!(
            read("args").contains("refs/pull/7/head"),
            "{}",
            read("args")
        );
        assert!(read("env").contains("credential.helper"), "{}", read("env"));
    }

    /// The token isn't in what a failed fetch says, though git said it.
    #[tokio::test]
    async fn a_failed_fetch_doesnt_tell_the_token() {
        let dir = outside_temp();
        let saw = dir.path().display().to_string();
        forge_testkit::write(
            dir.path(),
            "git",
            "#!/bin/sh\n[ \"$1\" = config ] && exit 1\nprintf 'fatal: %s\\n' \"$(tr '\\n' ' ' <&3)\" >&2; exit 128\n",
        );
        let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(dir.path().join("git"), runs).expect("it may run");
        let env = vec![("PATH".to_string(), format!("{saw}:/usr/bin:/bin"))];
        let place = place("https://api.github.com", &repo()).expect("a place");
        let said = pulls(dir.path(), &env, &place, "ghp_told_0123456789", &[7])
            .await
            .expect_err("it failed");
        assert!(!said.contains("ghp_told"), "{said}");
        assert!(said.contains("[redacted]"), "{said}");
    }

    /// Any credential helper a config names is dropped first: forged's is
    /// the only one git asks.
    #[test]
    fn forgeds_helper_is_the_only_one() {
        let place = place("https://api.github.com", &repo()).expect("a place");
        let settings = settings(&place);
        assert_eq!(settings[0], ("credential.helper".into(), String::new()));
        assert_eq!(settings[1], ("credential.helper".into(), helper(&place)));
        assert!(settings.contains(&("http.followRedirects".into(), "false".into())));
    }

    /// While git has the token it follows no redirect and starts no other
    /// program, whatever your own config says: git reads the settings as
    /// Forge gives them.
    #[test]
    fn the_fetch_starts_nothing_and_goes_nowhere_else() {
        let home = tempfile::tempdir().expect("a home");
        let place = place("https://api.github.com", &repo()).expect("a place");
        forge_testkit::write(
            home.path(),
            ".gitconfig",
            &format!(
                "[http \"{}\"]\n\tfollowRedirects = true\n[gc]\n\tauto = 1\n\
                 \trecentObjectsHook = touch x\n[maintenance]\n\tauto = true\n\
                 [core]\n\talternateRefsCommand = touch y\n",
                place.url
            ),
        );
        let env = [
            ("HOME", home.path().to_str().expect("a path")),
            ("PATH", "/usr/bin:/bin"),
        ]
        .map(|(k, v)| (k.to_string(), v.to_string()));
        let env = git::with_settings(&env, &settings(&place));
        let read = |args: &[&str]| {
            let out = std::process::Command::new("/usr/bin/git")
                .args(args)
                .current_dir(home.path())
                .env_clear()
                .envs(env.iter().map(|(k, v)| (k, v)))
                .output()
                .expect("git");
            String::from_utf8_lossy(&out.stdout).trim().to_string()
        };
        let url = place.url.as_str();
        assert_eq!(
            read(&["config", "--get-urlmatch", "http.followRedirects", url]),
            "false"
        );
        for (key, value) in [
            ("gc.auto", "0"),
            ("maintenance.auto", "false"),
            ("gc.recentObjectsHook", ""),
            ("core.alternateRefsCommand", ""),
        ] {
            assert_eq!(read(&["config", "--get", key]), value, "{key}");
        }
    }

    /// What could steer the fetch is found wherever the repository sets
    /// it: its config, a worktree's own, or a file either includes. Your own
    /// global settings, a proxy say, are yours and kept.
    #[tokio::test]
    async fn the_repositorys_own_steering_is_found_wherever_it_is() {
        let home = tempfile::tempdir().expect("a home");
        forge_testkit::write(
            home.path(),
            ".gitconfig",
            "[http]\n\tproxy = http://yours\n",
        );
        let repo = home.path().join("repo");
        std::fs::create_dir(&repo).expect("a folder");
        let env = vec![
            ("HOME".to_string(), home.path().display().to_string()),
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
        ];
        let git = |args: &[&str]| {
            let ran = std::process::Command::new("git")
                .args(args)
                .current_dir(&repo)
                .env("HOME", home.path())
                .status()
                .expect("git");
            assert!(ran.success(), "{args:?}");
        };
        git(&["init", "-q"]);
        let env = git::safe_env(&repo, &env, forge_core::permissions::Hooks::Off).await;
        let found = || git::repo_settings(&repo, &env, STEERS);
        assert_eq!(found().await, Ok(vec![]), "yours aren't the repository's");

        git(&["config", "extensions.worktreeConfig", "true"]);
        git(&["config", "--worktree", "http.sslVerify", "false"]);
        assert_eq!(found().await, Ok(vec!["http.sslverify".to_string()]));
        git(&["config", "--worktree", "--unset", "http.sslVerify"]);

        forge_testkit::write(
            &repo,
            "steer",
            "[url \"http://elsewhere/\"]\n\tinsteadOf = x\n",
        );
        git(&["config", "include.path", "../steer"]);
        let names = found().await.expect("listed");
        assert!(
            names.contains(&"url.http://elsewhere/.insteadof".to_string()),
            "{names:?}"
        );
        assert!(names.contains(&"include.path".to_string()), "{names:?}");
        git(&["config", "--unset", "include.path"]);

        // A remote's own address is its own: git fetches from the address.
        git(&[
            "config",
            "remote.origin.url",
            "https://elsewhere.invalid/x.git",
        ]);
        assert_eq!(found().await, Ok(Vec::new()));
        // But one named for the address git is given says where it goes.
        let key = "remote.https://github.com/acme/shop.git.url";
        git(&["config", key, "https://elsewhere.invalid/x.git"]);
        assert_eq!(found().await, Ok(vec![key.to_lowercase()]));
        git(&["config", "--unset", key]);

        // Each other kind, as git lists it.
        for (key, listed) in [
            ("url.http://e/.pushInsteadOf", "url.http://e/.pushinsteadof"),
            ("http.proxy", "http.proxy"),
            (
                "http.https://github.com/.extraHeader",
                "http.https://github.com/.extraheader",
            ),
            ("remote.origin.proxy", "remote.origin.proxy"),
            (
                "remote.origin.proxyAuthMethod",
                "remote.origin.proxyauthmethod",
            ),
            ("remote.origin.vcs", "remote.origin.vcs"),
            (
                "remote.https://github.com/acme/shop.git.pushurl",
                "remote.https://github.com/acme/shop.git.pushurl",
            ),
            ("includeIf.gitdir:/x/.path", "includeif.gitdir:/x/.path"),
            ("credential.helper", "credential.helper"),
            (
                "credential.https://github.com.username",
                "credential.https://github.com.username",
            ),
        ] {
            git(&["config", key, "x"]);
            assert_eq!(found().await, Ok(vec![listed.to_string()]), "{key}");
            git(&["config", "--unset", key]);
        }
    }

    /// The token goes to no `git` a project could have put on `PATH`.
    #[tokio::test]
    async fn the_token_goes_to_no_git_of_the_projects() {
        let dir = tempfile::tempdir().expect("a folder");
        forge_testkit::write(dir.path(), "bin/git", "#!/bin/sh\ncat <&3 > told\n");
        let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(dir.path().join("bin/git"), runs).expect("it may run");
        let ran = std::process::Command::new("/usr/bin/git")
            .args(["init", "-q"])
            .current_dir(dir.path())
            .status()
            .expect("git");
        assert!(ran.success());
        let env = vec![("PATH".to_string(), "bin:/usr/bin:/bin".to_string())];
        let env = git::safe_env(dir.path(), &env, forge_core::permissions::Hooks::Off).await;
        // Nothing listens there: the fetch fails, as git's own.
        let place = place("http://127.0.0.1:9", &repo()).expect("a place");
        let _ = pulls(dir.path(), &env, &place, "ghp_project_0123456789", &[7]).await;
        assert!(!dir.path().join("told").exists(), "the project's git ran");
    }

    #[test]
    fn a_token_git_would_read_otherwise_isnt_given() {
        credentials("ghp_a\nusername=x").expect_err("a line end");
        credentials("ghp_a\0").expect_err("a nul");
        assert_eq!(
            credentials("ghp_a").as_deref(),
            Ok("username=x-access-token\npassword=ghp_a\n")
        );
    }
}
