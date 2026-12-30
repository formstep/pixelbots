//! What opening a file takes of your Mac: where a document really is, and
//! `open`, which hands a file to your text editor.
//!
//! A bot may have written the file, its name too, after reading something
//! from outside. So `open` runs without a shell, always with `-t`, or a page
//! would open in your browser and run what's in it; and it's given a whole
//! path, which starts with `/` and so is none of its options.

use anyhow::{Context, anyhow, bail, ensure};
use forge::text::one_line;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command;

/// What opening takes of this Mac, which a test has its own of.
#[derive(Debug, Clone)]
pub struct Mac {
    /// The program that hands a file to your editor.
    pub open: PathBuf,
    /// Forge's data folder, which the copies are in.
    pub data: PathBuf,
}

impl Mac {
    pub fn this() -> Self {
        Self {
            // The system's own, whatever `$PATH` has first.
            open: "/usr/bin/open".into(),
            data: forge_proto::paths::data_dir(),
        }
    }
}

/// Where the document `path` in the folder `root` really is, if it's a plain
/// file in there: no link, nor reached through one that leads out.
pub fn document(root: &Path, path: &str) -> anyhow::Result<PathBuf> {
    const NOT_PLAIN: &str = "it isn't a plain file in its folder";
    let mut parts = Path::new(path).components();
    ensure!(
        parts.all(|part| matches!(part, Component::Normal(_))),
        NOT_PLAIN
    );
    let root = root.canonicalize().map_err(unfound)?;
    let at = root.join(path);
    let is = at.symlink_metadata().map_err(unfound)?;
    ensure!(is.is_file(), NOT_PLAIN);
    let real = at.canonicalize().map_err(unfound)?;
    ensure!(real.starts_with(&root), NOT_PLAIN);
    Ok(real)
}

fn unfound(e: io::Error) -> anyhow::Error {
    match e.kind() {
        io::ErrorKind::NotFound => anyhow!("it isn't there anymore"),
        _ => e.into(),
    }
}

/// Open `file` as text in your editor with `open` ([`Mac::open`]). It's done once the editor has been asked, not once you're through.
pub async fn as_text(open: &Path, file: &Path) -> anyhow::Result<()> {
    ensure!(file.is_absolute(), "its path isn't whole");
    let ran = Command::new(open)
        .arg("-t")
        .arg(file)
        .stdin(Stdio::null())
        .output()
        .await
        .with_context(|| format!("{} didn't start", open.display()))?;
    if ran.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&ran.stderr);
    match said.lines().find(|line| !line.trim().is_empty()) {
        Some(why) => bail!("{}", one_line(why)),
        None => bail!("{} ended with {}", open.display(), ran.status),
    }
}

#[cfg(test)]
pub(in crate::tui) mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    /// A stand-in for `open` in `dir`, which keeps what it's given a line
    /// each in `asked` and then does `more`.
    pub(in crate::tui) fn stand_in(dir: &Path, more: &str) -> PathBuf {
        let open = dir.join("open");
        let asked = dir.join("asked");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n{more}\n",
            asked.display()
        );
        std::fs::write(&open, script).expect("written");
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&open, runs).expect("it may run");
        open
    }

    pub(in crate::tui) fn asked(dir: &Path) -> Vec<String> {
        let asked = std::fs::read_to_string(dir.join("asked")).expect("it ran");
        asked.lines().map(String::from).collect()
    }

    #[tokio::test]
    async fn a_file_opens_as_text_whatever_its_called() {
        let dir = tempfile::tempdir().expect("a folder");
        let open = stand_in(dir.path(), "");
        for name in ["page.html", "-a Calculator.md", "$(touch x);.md"] {
            let file = dir.path().join(name);
            as_text(&open, &file).await.expect("opened");
            let file = file.display().to_string();
            assert_eq!(asked(dir.path()), ["-t", &file], "{name}");
        }
    }

    #[tokio::test]
    async fn a_name_alone_that_could_be_an_option_is_never_handed_over() {
        let dir = tempfile::tempdir().expect("a folder");
        let open = stand_in(dir.path(), "");
        let refused = as_text(&open, Path::new("-aCalculator.md")).await;
        assert!(refused.is_err());
        assert!(!dir.path().join("asked").exists());
    }

    #[tokio::test]
    async fn why_it_didnt_open_is_one_line() {
        let dir = tempfile::tempdir().expect("a folder");
        let file = dir.path().join("a.md");
        let says = |more: &str| stand_in(dir.path(), more);
        let open = says("printf '\\nNo application\\nmore of it\\n' >&2; exit 1");
        let why = as_text(&open, &file).await.expect_err("it failed");
        assert_eq!(why.to_string(), "No application");
        let why = as_text(&says("exit 3"), &file).await;
        let why = why.expect_err("it failed").to_string();
        assert!(why.ends_with("ended with exit status: 3"), "{why}");
        let none = dir.path().join("none");
        let why = as_text(&none, &file).await.expect_err("no program");
        assert!(why.to_string().ends_with("didn't start"), "{why}");
    }

    #[test]
    fn a_document_is_where_it_really_is() {
        let dir = tempfile::tempdir().expect("a folder");
        let real = dir.path().canonicalize().expect("its real path");
        forge_testkit::write(&real, "acme/knowledge/GLOSSARY.md", "Words.");
        // The way to the folder may have a link in it, as /tmp is one.
        symlink(real.join("acme"), real.join("mine")).expect("a link");
        for root in ["acme", "mine"] {
            let found = document(&real.join(root), "knowledge/GLOSSARY.md");
            let there = real.join("acme/knowledge/GLOSSARY.md");
            assert_eq!(found.expect("found"), there);
        }
    }

    #[test]
    fn a_link_or_a_way_out_of_the_folder_isnt_opened() {
        let dir = tempfile::tempdir().expect("a folder");
        let root = dir.path().join("acme");
        forge_testkit::write(&root, "knowledge/GLOSSARY.md", "Words.");
        forge_testkit::write(dir.path(), "outside/secret.md", "Not yours.");
        let link = |to: &str, at: &str| {
            symlink(dir.path().join(to), root.join(at)).expect("a link");
        };
        link("outside/secret.md", "knowledge/link.md");
        link("acme/knowledge/GLOSSARY.md", "knowledge/near.md");
        link("nowhere.md", "knowledge/dangling.md");
        link("outside", "knowledge/away");
        let whole = dir.path().join("outside/secret.md");
        for path in [
            "knowledge/link.md",
            "knowledge/near.md",
            "knowledge/dangling.md",
            "knowledge/away/secret.md",
            "../outside/secret.md",
            "knowledge/../../outside/secret.md",
            whole.to_str().expect("text"),
            "knowledge",
            "",
        ] {
            let why = document(&root, path).expect_err(path).to_string();
            assert_eq!(why, "it isn't a plain file in its folder", "{path}");
        }
    }

    #[test]
    fn a_document_thats_gone_says_so() {
        let dir = tempfile::tempdir().expect("a folder");
        for root in [dir.path().to_path_buf(), dir.path().join("gone")] {
            let why = document(&root, "knowledge/GLOSSARY.md").expect_err("gone");
            assert_eq!(why.to_string(), "it isn't there anymore");
        }
    }
}
