//! Which transports a bot's git may use to reach another repository, and
//! that no address starts a program the command didn't name.

use super::super::*;
use super::run_git;

/// A repository with a commit on `main`, and beside it a `bin` on the PATH
/// given back, where `git-remote-x` is and one for each transport Forge
/// lets through: a program git would start as the other end of that
/// transport, which makes the file `ran` if it's started.
fn with_helper(dir: &Path) -> (PathBuf, Vec<(String, String)>, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let (repo, bin, ran) = (dir.join("repo"), dir.join("bin"), dir.join("ran"));
    std::fs::create_dir_all(&repo).unwrap();
    std::fs::create_dir_all(&bin).unwrap();
    run_git(&repo, &["init", "-q", "-b", "main"]);
    run_git(&repo, &["commit", "-q", "--allow-empty", "-m", "one"]);
    for name in ["x"].into_iter().chain(TRANSPORTS) {
        let helper = bin.join(format!("git-remote-{name}"));
        std::fs::write(&helper, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
        std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let path = format!("{}:/usr/bin:/bin", bin.display());
    (repo, vec![("PATH".to_string(), path)], ran)
}

/// Run git as a bot's command does: with the environment [`safe_env`]
/// gives it, its `PATH` as it is. What git wrote, or what it says if it
/// fails.
fn as_a_bot(repo: &Path, env: &[(String, String)], args: &[&str]) -> Result<String, String> {
    let out = std::process::Command::new("/usr/bin/git")
        .args(args)
        .current_dir(repo)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string());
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

/// The address of a server nothing listens at.
const NOWHERE: &str = "https://127.0.0.1:1/y";

/// What a repository holds that would have git start a program for the
/// transport `name`, with the command that does: its config, and the
/// address of a submodule `s` in `.gitmodules`.
struct Planted {
    config: Vec<(String, String)>,
    gitmodules: Option<String>,
    command: Vec<String>,
}

impl Planted {
    fn new(config: &[(&str, &str)], command: &[&str]) -> Self {
        let owned = |(k, v): &(&str, &str)| ((*k).to_string(), (*v).to_string());
        Self {
            config: config.iter().map(owned).collect(),
            gitmodules: None,
            command: command.iter().map(|w| (*w).to_string()).collect(),
        }
    }

    fn with_submodule(mut self, address: &str) -> Self {
        self.gitmodules = Some(address.to_string());
        self
    }

    /// Put it in `repo`.
    fn plant(&self, repo: &Path) {
        for (key, value) in &self.config {
            run_git(repo, &["config", key, value]);
        }
        let Some(address) = &self.gitmodules else {
            return;
        };
        let modules = format!("[submodule \"s\"]\n\tpath = s\n\turl = {address}\n");
        std::fs::write(repo.join(".gitmodules"), modules).unwrap();
        let head = std::process::Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(repo)
            .output()
            .unwrap();
        let head = String::from_utf8_lossy(&head.stdout).trim().to_string();
        let entry = format!("160000,{head},s");
        run_git(repo, &["update-index", "--add", "--cacheinfo", &entry]);
        run_git(repo, &["add", ".gitmodules"]);
        run_git(repo, &["commit", "-q", "-m", "a submodule"]);
    }
}

/// Every way a repository names the transport `name` as a program without
/// the command's words saying so.
fn planted(name: &str) -> Vec<Planted> {
    let address = format!("{name}::y");
    let (address, helper) = (address.as_str(), format!("{name}::"));
    let (start, last) = name.split_at(name.len() - 1);
    vec![
        // A remote's address, for a fetch and for a push.
        Planted::new(&[("remote.r.url", address)], &["fetch", "r"]),
        Planted::new(&[("remote.r.url", address)], &["pull", "r"]),
        Planted::new(&[("remote.r.url", address)], &["push", "r", "HEAD"]),
        Planted::new(
            &[("remote.r.url", NOWHERE), ("remote.r.pushurl", address)],
            &["push", "r", "HEAD"],
        ),
        // A remote's program, whatever its address.
        Planted::new(
            &[("remote.r.url", NOWHERE), ("remote.r.vcs", name)],
            &["fetch", "r"],
        ),
        // The remote a branch or every push goes to.
        Planted::new(
            &[
                ("branch.main.remote", address),
                ("branch.main.merge", "refs/heads/main"),
            ],
            &["fetch"],
        ),
        Planted::new(
            &[("remote.pushDefault", address), ("push.default", "current")],
            &["push"],
        ),
        // An address rewritten into one: whole, by its first colon, from
        // the start of the name, and by a rule as long as Forge's own.
        Planted::new(
            &[(&format!("url.{helper}.insteadOf"), "zz:")],
            &["fetch", "zz:y"],
        ),
        Planted::new(
            &[(&format!("url.{name}:.insteadOf"), "yy")],
            &["fetch", "yy:y"],
        ),
        Planted::new(
            &[(&format!("url.{start}.insteadOf"), "a/b")],
            &["fetch", &format!("a/b{last}::y")],
        ),
        Planted::new(
            &[
                (&format!("url.{helper}.insteadOf"), helper.as_str()),
                ("remote.r.url", address),
            ],
            &["fetch", "r"],
        ),
        Planted::new(
            &[
                (&format!("url.{helper}q.pushInsteadOf"), "https://push/"),
                ("remote.r.url", "https://push/x"),
            ],
            &["push", "r", "HEAD"],
        ),
        // A submodule's address: in the file a bot can write, and in the
        // config, which is the one git goes by.
        Planted::new(&[], &["submodule", "update", "--init"]).with_submodule(address),
        Planted::new(
            &[("submodule.s.url", address), ("submodule.s.active", "true")],
            &["submodule", "update"],
        )
        .with_submodule(NOWHERE),
    ]
}

/// An address needn't be typed to start `git-remote-<name>`: a remote, a
/// rewrite or a submodule of the repository's can hold one, and
/// `.gitmodules` is a file a bot writes. For the transports Forge lets
/// through, the name alone doesn't refuse it. None starts a program.
#[tokio::test]
async fn an_address_the_repository_holds_starts_no_program_from_the_path() {
    let mut started = Vec::new();
    for name in TRANSPORTS {
        for case in planted(name) {
            let dir = tempfile::tempdir().unwrap();
            let (repo, path, ran) = with_helper(&dir.path().canonicalize().unwrap());
            case.plant(&repo);
            let env = safe_env(&repo, &path, Hooks::Off).await;
            let command: Vec<&str> = case.command.iter().map(String::as_str).collect();
            let said = as_a_bot(&repo, &env, &command);
            let refused = said.is_err_and(|why| why.contains("not allowed"));
            if ran.exists() || !refused {
                started.push(format!(
                    "`git {}` with {:?}",
                    command.join(" "),
                    case.config
                ));
            }
        }
    }
    assert!(started.is_empty(), "{started:#?}");
}

/// With no such program on the PATH, git looks for an alias of its name:
/// a config alone is enough to run a command for such an address.
#[tokio::test]
async fn an_address_the_repository_holds_runs_no_alias() {
    for name in ["ssh", "git"] {
        for remote in [
            [("remote.r.url", format!("{name}::y"))].as_slice(),
            &[
                ("remote.r.url", NOWHERE.to_string()),
                ("remote.r.vcs", name.to_string()),
            ],
        ] {
            let dir = tempfile::tempdir().unwrap();
            let (repo, _path, ran) = with_helper(&dir.path().canonicalize().unwrap());
            let alias = format!("!touch '{}' #", ran.display());
            run_git(&repo, &["config", &format!("alias.remote-{name}"), &alias]);
            for (key, value) in remote {
                run_git(&repo, &["config", key, value]);
            }
            let path = vec![("PATH".to_string(), "/usr/bin:/bin".to_string())];
            let env = safe_env(&repo, &path, Hooks::Off).await;
            let said = as_a_bot(&repo, &env, &["fetch", "r"]).expect_err("refused");
            assert!(!ran.exists(), "{remote:?} ran the alias");
            assert!(said.contains("not allowed"), "{said}");
        }
    }
}

/// The rewrites people keep, a remote and a submodule work as before:
/// every transport is let through, and git gets as far as the server.
#[tokio::test]
async fn an_ordinary_remote_rewrite_and_submodule_work_as_before() {
    let dir = tempfile::tempdir().unwrap();
    let (repo, path, ran) = with_helper(&dir.path().canonicalize().unwrap());
    Planted::new(
        &[
            ("url.git@github.com:.insteadOf", "https://github.com/"),
            (
                "url.ssh://git@example.com/.insteadOf",
                "https://example.com/",
            ),
            (
                "url.ssh://git@example.com/.pushInsteadOf",
                "git://example.com/",
            ),
            ("remote.origin.url", NOWHERE),
            ("remote.hub.url", "https://github.com/acme/app"),
            ("remote.old.url", "git://example.com/app"),
        ],
        &[],
    )
    .with_submodule("http://127.0.0.1:1/z")
    .plant(&repo);
    let mut env = safe_env(&repo, &path, Hooks::Off).await;
    assert_eq!(let_through(&env), ["https", "ssh", "http", "git"]);
    // The rewrites still rewrite.
    for (args, address) in [
        (
            ["remote", "get-url", "hub"].as_slice(),
            "git@github.com:acme/app",
        ),
        (&["remote", "get-url", "origin"], NOWHERE),
        (
            &["remote", "get-url", "--push", "old"],
            "ssh://git@example.com/app",
        ),
    ] {
        assert_eq!(as_a_bot(&repo, &env, args).as_deref(), Ok(address));
    }
    // No `ssh` of this Mac's is started, which would read your own settings.
    env.push(("GIT_SSH_COMMAND".into(), "false".into()));
    for args in [
        ["fetch", "origin"].as_slice(),
        &["push", "origin", "HEAD"],
        &["fetch", "hub"],
        &["submodule", "update", "--init"],
    ] {
        let said = as_a_bot(&repo, &env, args).expect_err("nothing listens");
        assert!(!said.contains("not allowed"), "{said}");
    }
    assert!(!ran.exists());
}

/// A rewrite is refused its transport when its address could come out as
/// `<name>::<rest>`, and only then.
#[test]
fn a_rewrite_that_could_name_a_program_loses_its_transport() {
    let set = |key: &str| vec![(key.to_string(), "x".to_string())];
    for (key, allowed) in [
        ("url.ssh::.insteadof", "https:http:git"),
        ("url.ssh::host/.pushinsteadof", "https:http:git"),
        ("url.git:.insteadof", "https:ssh:http"),
        // The rest of the name may follow, of `http` or of `https`.
        ("url.htt.insteadof", "ssh:git"),
        ("url.http.insteadof", "ssh:git"),
        ("url.https.insteadof", "ssh:http:git"),
        ("url.s.pushinsteadof", "https:http:git"),
        // An empty address takes whatever follows.
        ("url..insteadof", ""),
        // Addresses people rewrite to, another helper's, and Forge's own.
        ("url.git@github.com:.insteadof", "https:ssh:http:git"),
        ("url.ssh://git@github.com/.insteadof", "https:ssh:http:git"),
        (
            "url.https://github.com/.pushinsteadof",
            "https:ssh:http:git",
        ),
        ("url.gitlab:.insteadof", "https:ssh:http:git"),
        ("url.x::.insteadof", "https:ssh:http:git"),
        ("url.SSH::.insteadof", "https:ssh:http:git"),
        ("url.refused-by-forge::.insteadof", "https:ssh:http:git"),
    ] {
        assert_eq!(transports(&set(key)), allowed, "{key}");
    }
}

/// Forge's own rewrite covers each transport it lets through.
#[test]
fn every_transport_has_its_rewrite() {
    for name in TRANSPORTS {
        let rewritten = FORCED.iter().any(|(key, value)| {
            *key == format!("url.{REFUSED}::.insteadOf") && *value == format!("{name}::")
        });
        assert!(rewritten, "{name}");
    }
}
