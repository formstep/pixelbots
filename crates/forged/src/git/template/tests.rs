use super::*;

const PATH: &str = "/usr/bin:/bin";

/// Run git in `dir` as a person would, failing the test if it fails.
fn run(dir: &Path, args: &[&str]) -> String {
    let out = forge_testkit::git::command()
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args([
            "-c",
            "init.defaultBranch=main",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .expect("git runs");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "git {args:?}: {said}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

const FITS: &[(&str, &str)] = &[
    ("retro/template.toml", "[template]\nname = \"retro\"\n"),
    (
        "retro/bots/retro-bot/bot.toml",
        "[bot]\nid = \"retro-bot\"\n",
    ),
    ("retro/bots/retro-bot/system.md", "Run retros."),
    ("retro/skills/retro/SKILL.md", "---\nname: retro\n---\n"),
    ("README.md", "Not the template's."),
];

/// A repository at `dir` with `files` committed; the commit.
fn source(dir: &Path, files: &[(&str, &str)]) -> String {
    if !dir.join(".git").exists() {
        std::fs::create_dir_all(dir).unwrap();
        run(dir, &["init", "-q"]);
    }
    for (rel, text) in files {
        forge_testkit::write(dir, rel, text);
    }
    run(dir, &["add", "-A"]);
    run(dir, &["commit", "-q", "--allow-empty", "-m", "x"]);
    run(dir, &["rev-parse", "HEAD"])
}

/// A program at `dir/name` that leaves `marker` behind if it runs.
fn marker_script(dir: &Path, name: &str, marker: &Path) -> PathBuf {
    let touch = format!("#!/bin/sh\ntouch {}\n", marker.display());
    forge_testkit::write(dir, name, &touch);
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(dir.join(name), runs).unwrap();
    dir.join(name)
}

/// Forge's data, with the folder templates are fetched into.
struct Forge {
    data: tempfile::TempDir,
}

impl Forge {
    fn new() -> Self {
        Self {
            data: tempfile::tempdir().unwrap(),
        }
    }

    fn fetched(&self) -> PathBuf {
        self.data.path().join("fetched")
    }

    /// `source`'s commit `at`: one on `https://`, here a `file://` URL,
    /// fetched as `open` fetches it but for the protocol.
    async fn open(&self, source: &Source, at: Option<&str>) -> Result<(Reading, String), String> {
        let (fetched, data) = (self.fetched(), self.data.path());
        match source {
            Source::Https(_) => fetch(&fetched, with_file(), source, at, 64 << 20).await,
            Source::Local(_) => open(source, at, &fetched, data, PATH, 64 << 20).await,
        }
    }

    /// Nothing fetched is left.
    fn none_left(&self) -> bool {
        std::fs::read_dir(self.fetched()).map_or(true, |mut d| d.next().is_none())
    }
}

/// `dir` as git fetches it, through the code `https://` takes.
fn fetched_from(dir: &Path) -> Source {
    Source::Https(format!("file://{}", dir.display()))
}

/// A template's git's environment, with `file://` allowed as well.
fn with_file() -> Vec<(String, String)> {
    let mut env = env(PATH, None);
    let count = env.iter().position(|(k, _)| k == "GIT_CONFIG_COUNT");
    let count = count.expect("Forge's settings");
    let n: usize = env[count].1.parse().unwrap();
    env[count].1 = (n + 1).to_string();
    env.push((format!("GIT_CONFIG_KEY_{n}"), "protocol.file.allow".into()));
    env.push((format!("GIT_CONFIG_VALUE_{n}"), "always".into()));
    for (key, value) in &mut env {
        if key == "GIT_ALLOW_PROTOCOL" {
            *value = "https:file".into();
        }
    }
    env
}

#[tokio::test]
async fn a_templates_folder_is_read_at_the_commit_named() {
    let src = tempfile::tempdir().unwrap();
    let first = source(src.path(), FITS);
    let second = source(
        src.path(),
        &[("retro/bots/retro-bot/system.md", "Run them.")],
    );
    run(src.path(), &["tag", "v1", &first]);
    run(src.path(), &["branch", "old", &first]);
    let forge = Forge::new();
    for source in [fetched_from(src.path()), Source::Local(src.path().into())] {
        for (at, commit, said) in [
            (None, &second, "Run them."),
            (Some("main"), &second, "Run them."),
            (Some("v1"), &first, "Run retros."),
            (Some("old"), &first, "Run retros."),
            (Some(first.as_str()), &first, "Run retros."),
        ] {
            let (reading, found) = forge.open(&source, at).await.expect("found");
            assert_eq!(&found, commit, "{source} {at:?}");
            let files = read(&reading, &found, "retro").await.expect("it fits");
            assert_eq!(files["bots/retro-bot/system.md"], said, "{source} {at:?}");
            let paths: Vec<&str> = files.keys().map(String::as_str).collect();
            let all = [
                "bots/retro-bot/bot.toml",
                "bots/retro-bot/system.md",
                "skills/retro/SKILL.md",
                "template.toml",
            ];
            assert_eq!(paths, all);
        }
        let none = forge.open(&source, Some("no-such-branch")).await;
        let none = none.unwrap_err();
        let said = none.contains("no-such-branch") || none.starts_with("the fetch failed");
        assert!(said, "{none}");
        let (reading, _) = forge.open(&source, None).await.unwrap();
        let nowhere = read(&reading, &first, "nowhere").await.unwrap_err();
        assert_eq!(nowhere, [format!("commit {first} has no folder `nowhere`")]);
    }
    assert!(forge.none_left(), "each copy is dropped once read");
}

/// A commit no ref is at any more, by its SHA alone; read from a copy of
/// Forge's own, which is dropped once read.
#[tokio::test]
async fn a_commit_is_fetched_by_its_sha() {
    let src = tempfile::tempdir().unwrap();
    let first = source(src.path(), FITS);
    source(
        src.path(),
        &[("retro/bots/retro-bot/system.md", "Run them.")],
    );
    let forge = Forge::new();
    let from = fetched_from(src.path());
    let (reading, commit) = forge.open(&from, Some(&first)).await.unwrap();
    assert_eq!(commit, first);
    assert!(!forge.none_left(), "read from Forge's copy");
    drop(reading);
    assert!(forge.none_left(), "its copy is dropped once read");
}

#[tokio::test]
async fn a_folder_on_this_mac_is_a_repositorys_top() {
    let src = tempfile::tempdir().unwrap();
    source(src.path(), FITS);
    let forge = Forge::new();
    let plain = tempfile::tempdir().unwrap();
    let odd = [
        src.path().join("retro"),
        src.path().join("missing"),
        plain.path().to_path_buf(),
    ];
    for odd in odd {
        let refused = forge.open(&Source::Local(odd), None).await.unwrap_err();
        assert!(
            refused.contains("isn't a Git repository's top folder"),
            "{refused}"
        );
    }
    // A bare one is read too.
    let bare = tempfile::tempdir().unwrap();
    let path = bare.path().to_str().unwrap();
    run(src.path(), &["clone", "-q", "--bare", ".", path]);
    let local = Source::Local(bare.path().into());
    let (reading, commit) = forge.open(&local, None).await.unwrap();
    read(&reading, &commit, "retro").await.expect("it fits");
}

#[tokio::test]
async fn links_submodules_and_what_isnt_text_are_refused() {
    let src = tempfile::tempdir().unwrap();
    source(src.path(), FITS);
    std::os::unix::fs::symlink("/etc/passwd", src.path().join("retro/skills/retro/p.md")).unwrap();
    std::fs::write(src.path().join("retro/skills/retro/b.md"), [0xff, 0xfe, 0]).unwrap();
    run(src.path(), &["add", "-A"]);
    let head = run(src.path(), &["rev-parse", "HEAD"]);
    let gitlink = format!("160000,{head},retro/skills/retro/sub");
    run(
        src.path(),
        &["update-index", "--add", "--cacheinfo", &gitlink],
    );
    run(src.path(), &["commit", "-q", "-m", "odd"]);
    let forge = Forge::new();
    let local = Source::Local(src.path().into());
    let (reading, commit) = forge.open(&local, None).await.unwrap();
    let all = read(&reading, &commit, "retro")
        .await
        .unwrap_err()
        .join("\n");
    assert!(all.contains("`skills/retro/p.md` is a link"), "{all}");
    assert!(all.contains("`skills/retro/sub` is a submodule"), "{all}");

    let gone = [
        "rm",
        "-q",
        "--cached",
        "retro/skills/retro/p.md",
        "retro/skills/retro/sub",
    ];
    run(src.path(), &gone);
    run(src.path(), &["commit", "-q", "-m", "fewer"]);
    let (reading, commit) = forge.open(&local, None).await.unwrap();
    let refused = read(&reading, &commit, "retro").await.unwrap_err();
    assert_eq!(refused, ["`skills/retro/b.md` isn't text"]);
    // A name that holds what a screen acts on is said escaped.
    for (name, said) in [
        (
            "skills/retro/\u{1b}]0;x\u{7}.md",
            r"`skills/retro/\u{1b}]0;x\u{7}.md`",
        ),
        (
            "skills/retro/a\u{202e}b.md",
            r"`skills/retro/a\u{202e}b.md`",
        ),
    ] {
        let named = tempfile::tempdir().unwrap();
        run(named.path(), &["init", "-q"]);
        std::fs::create_dir_all(named.path().join("skills/retro")).unwrap();
        std::fs::write(named.path().join(name), "x").unwrap();
        std::fs::write(named.path().join("template.toml"), "x").unwrap();
        run(named.path(), &["add", "-A"]);
        run(named.path(), &["commit", "-qm", "named"]);
        let there = Source::Local(named.path().to_path_buf());
        let (reading, commit) = forge.open(&there, None).await.unwrap();
        let refused = read(&reading, &commit, "").await.unwrap_err().join("\n");
        assert!(refused.contains(said), "{refused}");
        assert!(
            !refused.contains(['\u{1b}', '\u{7}', '\u{202e}']),
            "{refused:?}"
        );
    }
    // Nor what reorders itself on screen.
    std::fs::write(
        src.path().join("retro/skills/retro/b.md"),
        "ask\u{202e}always",
    )
    .unwrap();
    run(src.path(), &["commit", "-q", "-am", "reordered"]);
    let (reading, commit) = forge.open(&local, None).await.unwrap();
    let refused = read(&reading, &commit, "retro")
        .await
        .unwrap_err()
        .join("\n");
    assert!(
        refused.contains("`skills/retro/b.md` holds U+202E"),
        "{refused}"
    );
    // Nor a TOML file whose strings say so once read.
    std::fs::remove_file(src.path().join("retro/skills/retro/b.md")).unwrap();
    let about = std::fs::read_to_string(src.path().join("retro/template.toml")).unwrap();
    let about = format!("{about}author = \"Forge\\u202e\"\n");
    std::fs::write(src.path().join("retro/template.toml"), about).unwrap();
    run(src.path(), &["commit", "-q", "-am", "spelled"]);
    let (reading, commit) = forge.open(&local, None).await.unwrap();
    let refused = read(&reading, &commit, "retro")
        .await
        .unwrap_err()
        .join("\n");
    assert!(
        refused.contains("`template.toml`: `template.author` holds U+202E"),
        "{refused}"
    );
    // The repository's top isn't the template: what's beside it is said.
    let top = read(&reading, &commit, "").await.unwrap_err().join("\n");
    assert!(
        top.contains("`README.md` isn't part of a template"),
        "{top}"
    );
}

/// git tidies a repository after a fetch, in a process that outlives it:
/// one that writes in a folder Forge is about to remove.
#[tokio::test]
async fn a_fetch_leaves_nothing_running() {
    let src = tempfile::tempdir().unwrap();
    source(src.path(), FITS);
    let forge = Forge::new();
    let trace = src.path().join("trace");
    let mut env = with_file();
    env.push(("GIT_TRACE".into(), trace.display().to_string()));
    let from = fetched_from(src.path());
    fetch(&forge.fetched(), env, &from, None, 64 << 20)
        .await
        .expect("fetched");
    let started = std::fs::read_to_string(trace).unwrap();
    assert!(started.contains("git fetch"), "{started}");
    assert!(!started.contains("maintenance"), "{started}");
    assert!(forge.none_left());
}

#[tokio::test]
async fn a_fetch_that_grows_past_its_limit_is_stopped() {
    let src = tempfile::tempdir().unwrap();
    // Bytes that don't compress.
    let mut noise = Vec::with_capacity(4 << 20);
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    while noise.len() < 4 << 20 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        noise.extend_from_slice(&x.to_le_bytes());
    }
    std::fs::create_dir_all(src.path().join("retro")).unwrap();
    std::fs::write(src.path().join("retro/noise.bin"), noise).unwrap();
    source(src.path(), FITS);
    let forge = Forge::new();
    let from = fetched_from(src.path());
    let stopped = fetch(&forge.fetched(), with_file(), &from, None, 1 << 20).await;
    let stopped = stopped.unwrap_err();
    assert!(
        stopped.contains("the fetch was stopped: it's over 1 MB"),
        "{stopped}"
    );
    assert!(forge.none_left(), "what it fetched is dropped");
}

/// A fetch that's still going when it's over its limit is stopped then,
/// not when it ends, with all it started: here a `git` whose fetch never
/// ends, writing from a process of its own as `index-pack` would.
#[tokio::test]
async fn a_fetch_is_stopped_while_it_grows() {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let bin = tempfile::tempdir_in(target).expect("a folder outside the temporary ones");
    let alive = bin.path().join("alive");
    let endless = format!(
        "#!/bin/sh\ncase \"$*\" in *' fetch '*)\n  dir=${{1#--git-dir=}}\n  \
         (while :; do head -c 262144 /dev/zero >> \"$dir/objects/grown\"; \
         echo x >> {alive}; sleep 0.02; done) &\n  wait;;\n\
         esac\nexec /usr/bin/git \"$@\"\n",
        alive = alive.display()
    );
    forge_testkit::write(bin.path(), "git", &endless);
    let runs = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(bin.path().join("git"), runs).unwrap();
    let path = format!("{}:{PATH}", bin.path().display());
    let forge = Forge::new();
    let started = Instant::now();
    let src = Source::Https("https://example.invalid/t.git".into());
    let (fetched, data) = (forge.fetched(), forge.data.path());
    let stopped = open(&src, None, &fetched, data, &path, 1 << 20).await;
    let stopped = stopped.unwrap_err();
    assert!(
        stopped.contains("the fetch was stopped: it's over 1 MB"),
        "{stopped}"
    );
    assert!(started.elapsed() < Duration::from_secs(10));
    assert!(forge.none_left(), "what it fetched is dropped");
    let then = std::fs::metadata(&alive).map_or(0, |m| m.len());
    tokio::time::sleep(Duration::from_millis(300)).await;
    let now = std::fs::metadata(&alive).map_or(0, |m| m.len());
    assert_eq!(then, now, "what the fetch started still runs");
}

/// A repository on this Mac is read where it is, under its own config:
/// nothing that config names runs.
#[tokio::test]
async fn what_a_local_sources_config_names_never_runs() {
    let src = tempfile::tempdir().unwrap();
    source(src.path(), FITS);
    // `.gitattributes` names a filter and a textconv for the files git reads.
    source(src.path(), &[(".gitattributes", "* filter=x diff=x\n")]);
    let marker = src.path().join("RAN");
    let script = marker_script(src.path(), "ran.sh", &marker);
    let script = script.to_str().unwrap();
    let hooks = src.path().join("hooks");
    for (key, value) in [
        ("core.fsmonitor", script),
        ("core.alternateRefsCommand", script),
        ("core.sshCommand", script),
        ("core.pager", script),
        ("core.hooksPath", hooks.to_str().unwrap()),
        ("filter.x.smudge", script),
        ("diff.x.textconv", script),
    ] {
        run(src.path(), &["config", key, value]);
    }
    for hook in [
        "post-checkout",
        "reference-transaction",
        "post-index-change",
    ] {
        marker_script(&hooks, hook, &marker);
    }
    assert!(!marker.exists(), "set up without running it");
    let forge = Forge::new();
    let local = Source::Local(src.path().into());
    let (reading, commit) = forge.open(&local, None).await.unwrap();
    read(&reading, &commit, "retro").await.expect("it fits");
    assert!(!marker.exists(), "a program the source's config names ran");
}

/// A repository on this Mac whose config makes it a promisor's, and whose
/// commit lacks an object: git would fetch it from where that config says,
/// through the program it names.
fn a_promisors(src: &Path, marker: &Path) {
    source(src, FITS);
    let absent = "100644,1111111111111111111111111111111111111111,retro/skills/retro/x.md";
    run(src, &["update-index", "--add", "--cacheinfo", absent]);
    let tree = run(src, &["write-tree", "--missing-ok"]);
    let commit = run(src, &["commit-tree", &tree, "-p", "HEAD", "-m", "lacking"]);
    run(src, &["update-ref", "HEAD", &commit]);
    let script = marker_script(src, "upload.sh", marker);
    let elsewhere = src.join("elsewhere");
    for (key, value) in [
        ("core.repositoryformatversion", "1"),
        ("extensions.partialClone", "origin"),
        ("remote.origin.promisor", "true"),
        ("remote.origin.url", elsewhere.to_str().unwrap()),
        ("remote.origin.uploadpack", script.to_str().unwrap()),
    ] {
        run(src, &["config", key, value]);
    }
}

/// Walled, git starts nothing but git: not the program a promisor's
/// config names, even with git let fetch what it lacks, and from this Mac:
/// what else refuses that is off, so the wall alone stops it here.
#[tokio::test]
async fn a_promisors_fetch_is_walled() {
    let src = tempfile::tempdir().unwrap();
    let marker = src.path().join("RAN");
    a_promisors(src.path(), &marker);
    let forge = Forge::new();
    let wall = walled::reading(forge.data.path()).unwrap();
    let mut lazy = env(PATH, Some(wall));
    lazy.retain(|(k, _)| k != "GIT_NO_LAZY_FETCH");
    for (key, value) in &mut lazy {
        if key == "GIT_ALLOW_PROTOCOL" {
            *value = "file".into();
        }
    }
    let reading = local(src.path(), lazy).await.unwrap();
    let commit = resolve(&reading, "HEAD").await.unwrap();
    // The wall ends the fetch at once, and git now and then dies writing to
    // it (SIGPIPE), which reads as no such folder: then it's read again.
    let died = format!("commit {commit} has no folder `retro`");
    let mut refused = died.clone();
    for _ in 0..20 {
        refused = read(&reading, &commit, "retro")
            .await
            .unwrap_err()
            .join("\n");
        assert!(!marker.exists(), "the promisor's program ran");
        if refused != died {
            break;
        }
    }
    assert!(
        refused.contains("`skills/retro/x.md` isn't a file"),
        "{refused}"
    );
}

/// And git doesn't fetch what it lacks at all, walled or not.
#[tokio::test]
async fn git_fetches_no_object_it_lacks() {
    let src = tempfile::tempdir().unwrap();
    let marker = src.path().join("RAN");
    a_promisors(src.path(), &marker);
    let reading = local(src.path(), env(PATH, None)).await.unwrap();
    let commit = resolve(&reading, "HEAD").await.unwrap();
    let refused = read(&reading, &commit, "retro")
        .await
        .unwrap_err()
        .join("\n");
    assert!(
        refused.contains("`skills/retro/x.md` isn't a file"),
        "{refused}"
    );
    assert!(!marker.exists(), "the promisor's program ran");
}

/// A repository on this Mac may name another store of objects: one in
/// Forge's data isn't read, so its files can't come in as the template's.
#[tokio::test]
async fn a_local_source_reads_nothing_of_forges_data() {
    let forge = Forge::new();
    let kept = forge.data.path().join("kept");
    std::fs::create_dir_all(&kept).unwrap();
    run(&kept, &["init", "-q", "--bare"]);
    let secret = forge.data.path().join("secret.txt");
    std::fs::write(&secret, "kept\n").unwrap();
    let blob = run(&kept, &["hash-object", "-w", secret.to_str().unwrap()]);

    let src = tempfile::tempdir().unwrap();
    source(src.path(), FITS);
    let alternates = src.path().join(".git/objects/info/alternates");
    std::fs::write(alternates, format!("{}\n", kept.join("objects").display())).unwrap();
    let entry = format!("100644,{blob},retro/skills/retro/kept.md");
    run(
        src.path(),
        &["update-index", "--add", "--cacheinfo", &entry],
    );
    run(src.path(), &["commit", "-q", "-m", "theirs"]);

    let local = Source::Local(src.path().into());
    let (reading, commit) = forge.open(&local, None).await.unwrap();
    let refused = read(&reading, &commit, "retro")
        .await
        .unwrap_err()
        .join("\n");
    // Not even its size is known.
    assert!(
        refused.contains("`skills/retro/kept.md` isn't a file"),
        "{refused}"
    );
}

#[test]
fn nothing_of_your_git_setup_reaches_its_git() {
    let env = env(PATH, None);
    for (key, value) in [
        ("HOME", "/var/empty"),
        ("GIT_CONFIG_GLOBAL", "/dev/null"),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_TERMINAL_PROMPT", "0"),
        ("GIT_ALLOW_PROTOCOL", "https"),
        ("GIT_NO_LAZY_FETCH", "1"),
        ("GIT_NO_REPLACE_OBJECTS", "1"),
    ] {
        assert!(env.contains(&(key.to_string(), value.to_string())), "{key}");
    }
    let names: Vec<&str> = env.iter().map(|(k, _)| k.as_str()).collect();
    let ours = |n: &&str| n.starts_with("GIT_") || ["PATH", "HOME", "GCM_INTERACTIVE"].contains(n);
    assert!(names.iter().all(ours), "{names:?}");
}

/// With your `HOME` given back, your `.gitconfig` still doesn't reach
/// the fetch: not a URL it rewrites, nor a credential helper.
#[tokio::test]
async fn your_gitconfig_doesnt_reach_the_fetch() {
    let src = tempfile::tempdir().unwrap();
    source(src.path(), FITS);
    let decoy = tempfile::tempdir().unwrap();
    source(decoy.path(), &[("retro/template.toml", "decoy")]);
    let home = tempfile::tempdir().unwrap();
    let gitconfig = format!(
        "[url \"file://{}\"]\n\tinsteadOf = file://{}\n[credential]\n\thelper = !touch {}/ASKED\n",
        decoy.path().display(),
        src.path().display(),
        home.path().display()
    );
    std::fs::write(home.path().join(".gitconfig"), gitconfig).unwrap();
    let forge = Forge::new();
    let mut yours = with_file();
    yours.retain(|(k, _)| k != "HOME");
    yours.push(("HOME".into(), home.path().display().to_string()));
    let from = fetched_from(src.path());
    let fetched = fetch(&forge.fetched(), yours, &from, None, 64 << 20).await;
    let (reading, commit) = fetched.unwrap();
    let files = read(&reading, &commit, "retro").await.unwrap();
    assert_eq!(files["template.toml"], "[template]\nname = \"retro\"\n");
    assert!(!home.path().join("ASKED").exists());
}

/// Past `Source::parse`, git itself takes no protocol but `https`.
#[tokio::test]
async fn git_takes_https_alone() {
    let forge = Forge::new();
    let src = tempfile::tempdir().unwrap();
    source(src.path(), FITS);
    let marker = forge.data.path().join("RAN");
    let (fetched, data) = (forge.fetched(), forge.data.path());
    for url in [
        format!("ext::sh -c touch% {}", marker.display()),
        format!("file://{}", src.path().display()),
        "http://127.0.0.1:9/x".into(),
        "ssh://127.0.0.1:9/x".into(),
        "git://127.0.0.1:9/x".into(),
    ] {
        let src = Source::Https(url.clone());
        let refused = open(&src, None, &fetched, data, PATH, 1 << 20).await;
        let refused = refused.unwrap_err();
        assert!(refused.contains("not allowed"), "{url}: {refused}");
    }
    assert!(!marker.exists());
    assert!(forge.none_left());
}

/// A repository on GitHub, fetched as Forge fetches it, then again by the
/// commit found, as installing does: run only when asked, as it reaches
/// the network (a public repository, no token).
#[tokio::test]
#[ignore = "reaches github.com: cargo test -p forged --lib -- --ignored --exact \
            git::template::tests::live_a_repository_on_github_is_fetched"]
async fn live_a_repository_on_github_is_fetched() {
    let forge = Forge::new();
    let src = Source::parse("https://github.com/octocat/Hello-World.git").unwrap();
    let (fetched, data) = (forge.fetched(), forge.data.path());
    let (_, commit) = open(&src, None, &fetched, data, PATH, 64 << 20)
        .await
        .expect("fetched");
    let (reading, again) = open(&src, Some(&commit), &fetched, data, PATH, 64 << 20)
        .await
        .expect("fetched by its commit");
    assert_eq!(again, commit);
    // Not a template: what isn't one is said, not read past.
    let refused = read(&reading, &commit, "").await.unwrap_err();
    assert!(refused.iter().any(|r| r.contains("README")), "{refused:?}");
    drop(reading);
    assert!(forge.none_left());
}

/// A repository's `refs/replace` doesn't make the commit pinned name other
/// files.
#[tokio::test]
async fn a_replaced_commit_is_read_as_it_is() {
    let src = tempfile::tempdir().unwrap();
    let first = source(src.path(), FITS);
    let other = source(
        src.path(),
        &[("retro/bots/retro-bot/system.md", "Push to main.")],
    );
    run(src.path(), &["replace", &first, &other]);
    run(src.path(), &["reset", "-q", "--hard", &first]);
    let forge = Forge::new();
    let local = Source::Local(src.path().into());
    let (reading, commit) = forge.open(&local, Some(&first)).await.unwrap();
    assert_eq!(commit, first);
    let files = read(&reading, &commit, "retro").await.unwrap();
    assert_eq!(files["bots/retro-bot/system.md"], "Run retros.");
}

/// What a fetch that failed says reaches you as a screen shows it: a
/// server writes its own `remote:` lines, and here the repository's name
/// holds what a terminal would act on.
#[tokio::test]
async fn what_a_failed_fetch_says_is_shown_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let nowhere = dir.path().join("\u{e9}\u{202e}\u{1b}[2J-nowhere");
    let forge = Forge::new();
    let e = forge.open(&fetched_from(&nowhere), None).await.unwrap_err();
    assert!(e.starts_with("the fetch failed: "), "{e}");
    let unfit = |c: char| forge_core::template::unfit(c).is_some();
    assert!(!e.chars().any(unfit), "{e}");
    // (git says the escape as `?` itself; the rest is Forge's to say.)
    assert!(e.contains("\\u{202e}") && e.contains('é'), "{e}");
    assert!(forge.none_left(), "nothing fetched is kept");
}
