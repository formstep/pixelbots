//! Which transports a bot's git may use to reach another repository, and
//! that no address starts a program the command didn't name.

use super::super::*;
use super::run_git;

/// A repository with a commit, and beside it a `bin` on the PATH given
/// back, where `git-remote-x` is: a program git would start as the other
/// end of the transport `x`, which makes the file `ran` if it's started.
fn with_helper(dir: &Path) -> (PathBuf, Vec<(String, String)>, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let (repo, bin, ran) = (dir.join("repo"), dir.join("bin"), dir.join("ran"));
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    run_git(&repo, &["init", "-q"]);
    run_git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    let helper = bin.join("git-remote-x");
    std::fs::write(&helper, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:/usr/bin:/bin", bin.display());
    (repo, vec![("PATH".to_string(), path)], ran)
}

/// Run git as a bot's command does: with the environment [`safe_env`]
/// gives it, its `PATH` as it is. What git says if it fails.
fn as_a_bot(repo: &Path, env: &[(String, String)], args: &[&str]) -> Result<(), String> {
    let out = std::process::Command::new("/usr/bin/git")
        .args(args)
        .current_dir(repo)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    if out.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&out.stderr).into_owned())
}

/// Every way a git command takes an address that names the transport `x`.
const BY_X: [&[&str]; 12] = [
    &["fetch", "x::y"],
    &["fetch", "x://y"],
    &["pull", "x::y"],
    &["pull", "x://y"],
    &["clone", "x::y", "copy"],
    &["clone", "x://y", "copy"],
    &["push", "x::y", "HEAD"],
    &["push", "x://y", "HEAD"],
    &["ls-remote", "x::y"],
    &["ls-remote", "x://y"],
    // A remote of the repository's whose address, or whose `vcs`, is `x`.
    &["fetch", "by-address"],
    &["fetch", "by-vcs"],
];

/// git starts `git-remote-<name>` from the PATH for an address
/// `<name>::<rest>`, and for a `<name>://` it doesn't know: a program the
/// command didn't name. No command that takes an address starts one,
/// whatever the repository's config says of the transport.
#[tokio::test]
async fn an_address_never_starts_a_program_from_the_path() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, path, ran) = with_helper(&dir.path().canonicalize().unwrap());
    run_git(&repo, &["config", "remote.by-address.url", "x::y"]);
    run_git(&repo, &["config", "remote.by-vcs.vcs", "x"]);
    for allowed in [false, true] {
        if allowed {
            run_git(&repo, &["config", "protocol.x.allow", "always"]);
        }
        let env = safe_env(&repo, &path, Hooks::Off).await;
        for args in BY_X {
            let refused = as_a_bot(&repo, &env, args).expect_err("refused");
            assert!(!ran.exists(), "`git {}` started it", args.join(" "));
            assert!(refused.contains("not allowed"), "{refused}");
        }
    }
}

/// What `safe_env` lets git use to reach another repository.
fn let_through(env: &[(String, String)]) -> Vec<&str> {
    let mut set = env.iter().filter(|(k, _)| k == "GIT_ALLOW_PROTOCOL");
    let (_, list) = set.next().expect("it's set");
    assert!(set.next().is_none(), "set once");
    list.split(':').filter(|name| !name.is_empty()).collect()
}

/// The transports people use are let through as before; a repository on
/// this Mac and a command aren't, whatever the config says.
#[tokio::test]
async fn the_transports_people_use_are_let_through() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, mut path, _ran) = with_helper(&dir.path().canonicalize().unwrap());
    // What a bot's own environment says of it counts for nothing.
    path.push(("GIT_ALLOW_PROTOCOL".into(), "x:file:ext".into()));
    for key in ["protocol.file.allow", "protocol.ext.allow"] {
        run_git(&repo, &["config", key, "always"]);
    }
    let env = safe_env(&repo, &path, Hooks::Off).await;
    assert_eq!(let_through(&env), ["https", "ssh", "http", "git"]);
    // No `ssh` of this Mac's is started, which would read your own settings.
    let mut tried = env.clone();
    tried.push(("GIT_SSH_COMMAND".into(), "false".into()));
    for name in ["https", "ssh", "http", "git"] {
        // Nothing listens there: git tries, and says so.
        let address = format!("{name}://127.0.0.1:1/y");
        let said = as_a_bot(&repo, &tried, &["ls-remote", &address]).expect_err("nothing listens");
        assert!(!said.contains("not allowed"), "{said}");
    }
    let here = format!("file://{}", repo.display());
    for address in [here.as_str(), "ext::git-upload-pack ."] {
        let said = as_a_bot(&repo, &env, &["ls-remote", address]).expect_err("refused");
        assert!(said.contains("not allowed"), "{said}");
    }
}

/// A transport your config refuses stays refused: Forge lets through no
/// more than the config does.
#[tokio::test]
async fn a_transport_the_config_refuses_stays_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, path, _ran) = with_helper(&dir.path().canonicalize().unwrap());
    run_git(&repo, &["config", "protocol.http.allow", "never"]);
    let env = safe_env(&repo, &path, Hooks::Off).await;
    assert_eq!(let_through(&env), ["https", "ssh", "git"]);
    let said = as_a_bot(&repo, &env, &["ls-remote", "http://127.0.0.1:1/y"]).expect_err("refused");
    assert!(said.contains("transport 'http' not allowed"), "{said}");

    run_git(&repo, &["config", "protocol.allow", "never"]);
    run_git(&repo, &["config", "protocol.ssh.allow", "always"]);
    let env = safe_env(&repo, &path, Hooks::Off).await;
    assert_eq!(let_through(&env), ["ssh"]);
    let said = as_a_bot(&repo, &env, &["ls-remote", "https://127.0.0.1:1/y"]).expect_err("refused");
    assert!(said.contains("transport 'https' not allowed"), "{said}");
}

/// Where git's config can't be read, Forge can't know what it refuses:
/// git reaches no other repository from there.
#[tokio::test]
async fn nothing_is_let_through_where_the_config_cant_be_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
    let env = safe_env(&dir.path().join("gone"), &path, Hooks::Off).await;
    assert_eq!(let_through(&env), [""; 0]);
}

#[test]
fn a_transport_is_let_through_only_if_the_config_lets_every_git_use_it() {
    let set = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        let owned = |(k, v): &(&str, &str)| ((*k).to_string(), (*v).to_string());
        pairs.iter().map(owned).collect()
    };
    for (config, allowed) in [
        (set(&[]), "https:ssh:http:git"),
        // What Forge forces, and one for a transport Forge doesn't know.
        (
            set(&[
                ("protocol.ext.allow", "never"),
                ("protocol.x.allow", "always"),
            ]),
            "https:ssh:http:git",
        ),
        (set(&[("protocol.http.allow", "never")]), "https:ssh:git"),
        (set(&[("protocol.allow", "never")]), ""),
        (
            set(&[
                ("protocol.allow", "never"),
                ("protocol.https.allow", "Always"),
            ]),
            "https",
        ),
        // Only a git you start yourself: a bot's isn't.
        (set(&[("protocol.allow", "user")]), ""),
        (set(&[("protocol.git.allow", "user")]), "https:ssh:http"),
        // The last is the one git goes by.
        (
            set(&[
                ("protocol.git.allow", "never"),
                ("protocol.git.allow", "always"),
            ]),
            "https:ssh:http:git",
        ),
        (
            set(&[
                ("protocol.git.allow", "always"),
                ("protocol.git.allow", "never"),
            ]),
            "https:ssh:http",
        ),
        // A value git doesn't know, which it stops at, and a key without one.
        (set(&[("protocol.ssh.allow", "yes")]), "https:http:git"),
        (set(&[("protocol.ssh.allow", "")]), "https:http:git"),
        // Another transport's name is no part of this one's.
        (
            set(&[("protocol.HTTPS.allow", "never")]),
            "https:ssh:http:git",
        ),
    ] {
        assert_eq!(transports(&config), allowed, "{config:?}");
    }
}
