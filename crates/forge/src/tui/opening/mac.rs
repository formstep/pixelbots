//! What opening a file takes of your Mac: where a document really is, and
//! `open`, which hands a file to your text editor.
//!
//! A bot may have written the file, its name too, after reading something
//! from outside. So `open` runs without a shell, always with `-t`, or a page
//! would open in your browser and run what's in it; and it's given a whole
//! path, which starts with `/` and so is none of its options.

use anyhow::{Context, anyhow, bail, ensure};
use forge::text::one_line;
use std::fs::File;
use std::io::{self, Read as _};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;

/// What opening takes of this Mac, which a test has its own of.
#[derive(Debug, Clone)]
pub struct Mac {
    /// The program that hands a file to your editor.
    pub open: PathBuf,
    /// How long that may take.
    pub within: Duration,
    /// Forge's data folder, which the copies are in.
    pub data: PathBuf,
}

impl Mac {
    pub fn this() -> Self {
        Self {
            // The system's own, whatever `$PATH` has first.
            open: "/usr/bin/open".into(),
            within: Duration::from_secs(30),
            data: forge_proto::paths::data_dir(),
        }
    }
}

/// What `open` gets of Forge's own environment. The editor it starts
/// inherits that, and a key you exported in your shell isn't for it.
const PASSED_ON: [&str; 6] = ["HOME", "USER", "LOGNAME", "PATH", "LANG", "TMPDIR"];

/// Where the document `path` in the folder `root` really is, if it's a plain
/// file in there: no link, nor reached through one, also not through one that
/// stays inside.
///
/// `open` takes a path and no open file, so what's there may be swapped
/// between this look, [`reads_as_text`]'s and the editor's. Whoever can do
/// that can write in the folder, and has the editor show another file of
/// yours at worst, or a web page; nothing runs, and nothing is written.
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
    ensure!(real == at, NOT_PLAIN);
    Ok(real)
}

fn unfound(e: io::Error) -> anyhow::Error {
    match e.kind() {
        io::ErrorKind::NotFound => anyhow!("it isn't there any more"),
        _ => e.into(),
    }
}

/// The largest document that's looked through, in bytes.
const MOST: u64 = 4 * 1024 * 1024;

/// Whether the Mac's own editor shows the document `file` as the text it is.
/// `open -t` only says which program opens it, and that one draws a web page,
/// a web archive or an RTF document by its ending, or by what's in it if the
/// ending is `.md`. One larger than [`MOST`] isn't looked through, so it
/// doesn't count as text.
pub fn reads_as_text(file: &Path) -> anyhow::Result<bool> {
    if file.extension().is_none_or(|ending| ending != "md") {
        return Ok(false);
    }
    let mut holds = Vec::new();
    let opened = File::open(file).map_err(unfound)?;
    opened.take(MOST + 1).read_to_end(&mut holds)?;
    Ok(holds.len() as u64 <= MOST && is_plain(&holds))
}

/// Whether a document that holds this is text through and through, and
/// begins as no web page and no RTF does.
fn is_plain(holds: &[u8]) -> bool {
    // In another encoding what it begins with isn't seen here.
    let Ok(text) = std::str::from_utf8(holds) else {
        return false;
    };
    // A web archive or a zipped document has some, wherever they are.
    let control = |c: char| c.is_control() && !matches!(c, '\t' | '\n' | '\r');
    let blank = |c: char| c.is_whitespace() || c == '\u{feff}';
    !text.contains(control) && !text.trim_start_matches(blank).starts_with(['<', '{'])
}

/// Open `file` as text in your editor. It's done once the editor has been
/// asked, not once you're through.
pub async fn as_text(mac: &Mac, file: &Path) -> anyhow::Result<()> {
    ensure!(file.is_absolute(), "its path isn't whole");
    let open = &mac.open;
    let kept = PASSED_ON.map(|name| std::env::var_os(name).map(|value| (name, value)));
    let asked = Command::new(open)
        .arg("-t")
        .arg(file)
        .env_clear()
        .envs(kept.into_iter().flatten())
        .stdin(Stdio::null())
        // One that hangs is ended.
        .kill_on_drop(true)
        .output();
    let Ok(ran) = tokio::time::timeout(mac.within, asked).await else {
        let seconds = mac.within.as_secs();
        bail!("your Mac didn't open it in {seconds} seconds");
    };
    let ran = ran.with_context(|| format!("{} didn't start", open.display()))?;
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

    /// A Mac with its data in `dir` and a stand-in for `open` there, which
    /// keeps what it's given a line each in `asked` and then does `more`.
    pub(in crate::tui) fn stand_in(dir: &Path, more: &str) -> Mac {
        let open = dir.join("open");
        let asked = dir.join("asked");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n{more}\n",
            asked.display()
        );
        std::fs::write(&open, script).expect("written");
        let runs = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(&open, runs).expect("it may run");
        Mac {
            open,
            within: Duration::from_secs(60),
            data: dir.into(),
        }
    }

    pub(in crate::tui) fn asked(dir: &Path) -> Vec<String> {
        let asked = std::fs::read_to_string(dir.join("asked")).expect("it ran");
        asked.lines().map(String::from).collect()
    }

    #[tokio::test]
    async fn a_file_opens_as_text_whatever_its_called() {
        let dir = tempfile::tempdir().expect("a folder");
        let mac = stand_in(dir.path(), "");
        for name in ["page.html", "-a Calculator.md", "$(touch x);.md"] {
            let file = dir.path().join(name);
            as_text(&mac, &file).await.expect("opened");
            let file = file.display().to_string();
            assert_eq!(asked(dir.path()), ["-t", &file], "{name}");
        }
    }

    #[tokio::test]
    async fn a_name_alone_that_could_be_an_option_is_never_handed_over() {
        let dir = tempfile::tempdir().expect("a folder");
        let mac = stand_in(dir.path(), "");
        let refused = as_text(&mac, Path::new("-aCalculator.md")).await;
        assert!(refused.is_err());
        assert!(!dir.path().join("asked").exists());
    }

    /// The test's own environment stands for your shell's: cargo puts its
    /// variables in it, which are nothing to an editor.
    #[tokio::test]
    async fn open_gets_nothing_of_your_environment_but_what_it_needs() {
        assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
        let dir = tempfile::tempdir().expect("a folder");
        let got = dir.path().join("got");
        let mac = stand_in(dir.path(), &format!("env > '{}'", got.display()));
        as_text(&mac, &dir.path().join("a.md")).await.expect("ran");
        let got = std::fs::read_to_string(got).expect("its environment");
        // The stand-in's shell sets these itself.
        let shells = ["PWD", "SHLVL", "_"];
        for line in got.lines() {
            let (name, _) = line.split_once('=').expect("a variable");
            let passed = PASSED_ON.contains(&name) || shells.contains(&name);
            assert!(passed, "{name} was passed on");
        }
        let home = std::env::var("HOME").expect("your home");
        assert!(got.lines().any(|line| line == format!("HOME={home}")));
    }

    #[tokio::test]
    async fn one_that_hangs_is_given_up() {
        let dir = tempfile::tempdir().expect("a folder");
        let mac = Mac {
            within: Duration::from_millis(50),
            ..stand_in(dir.path(), "exec sleep 600")
        };
        let hung = as_text(&mac, &dir.path().join("a.md")).await;
        let why = hung.expect_err("it hangs").to_string();
        assert!(why.starts_with("your Mac didn't open it in"), "{why}");
    }

    #[tokio::test]
    async fn why_it_didnt_open_is_one_line() {
        let dir = tempfile::tempdir().expect("a folder");
        let file = dir.path().join("a.md");
        let says = |more: &str| stand_in(dir.path(), more);
        let mac = says("printf '\\nNo application\\nmore of it\\n' >&2; exit 1");
        let why = as_text(&mac, &file).await.expect_err("it failed");
        assert_eq!(why.to_string(), "No application");
        let why = as_text(&says("exit 3"), &file).await;
        let why = why.expect_err("it failed").to_string();
        assert!(why.ends_with("ended with exit status: 3"), "{why}");
        let none = Mac {
            open: dir.path().join("none"),
            ..mac
        };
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
        // One that stays inside may still lead out of Knowledge.
        forge_testkit::write(&root, "bots/lead/SOUL.md", "The lead.");
        link("acme/bots/lead", "knowledge/adr");
        let whole = dir.path().join("outside/secret.md");
        for path in [
            "knowledge/link.md",
            "knowledge/near.md",
            "knowledge/dangling.md",
            "knowledge/away/secret.md",
            "knowledge/adr/SOUL.md",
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
            assert_eq!(why.to_string(), "it isn't there any more");
        }
    }

    #[test]
    fn only_plain_markdown_reads_as_text() {
        let dir = tempfile::tempdir().expect("a folder");
        let reads = |name: &str, holds: &[u8]| {
            let file = dir.path().join(name);
            std::fs::write(&file, holds).expect("written");
            reads_as_text(&file).expect("read")
        };
        let late = [b"\n".repeat(64 * 1024), b"<html>".to_vec()].concat();
        // A web archive's start, with a long string of plain characters.
        let archive = [&b"bplist00\x5f\x12\0\x01\0\0"[..], &b"a".repeat(64 * 1024)].concat();
        let words = b"a".repeat(100_000);
        let ends_with = |end: &[u8]| [&words, end].concat();
        let most = usize::try_from(MOST).expect("it fits");
        for (holds, reads_so) in [
            (&b"# Words\n"[..], true),
            (b"", true),
            (b" \n\t\n", true),
            (b"\xef\xbb\xbf# Words", true),
            (b"---\ntitle: a\n---\n<b>x</b>", true),
            (b"A line first.\n<html>", true),
            (b"# Words\r\n\r\n\t- one\r\n\t- two\r\n", true),
            (&ends_with("é".as_bytes()), true),
            (&b"a".repeat(most), true),
            (&b"a".repeat(most + 1), false),
            (&archive, false),
            (b"PK\x03\x04 and plain words", false),
            (&ends_with(b"\0"), false),
            (&ends_with(b"\x0c"), false),
            (&ends_with(b"\x7f"), false),
            (&ends_with("\u{85}".as_bytes()), false),
            // Cut in the middle of a character.
            (&ends_with(b"\xc3"), false),
            (b"\x0c# Words", false),
            (b"<html><body>", false),
            (b"<!DOCTYPE html>", false),
            (b"\n \r\n\t<!doctype html>", false),
            (b"\xef\xbb\xbf<html>", false),
            (b"\n\xef\xbb\xbf \n<html>", false),
            (b"<!-- a comment -->\n# Words", false),
            (b"{\\rtf1 x}", false),
            (b"  {\\rtf1 x}", false),
            // Another encoding, with and without its mark.
            (b"\xff\xfe<\0h\0", false),
            (b"\0<\0h", false),
            (&late, false),
        ] {
            let start = String::from_utf8_lossy(holds.get(..20).unwrap_or(holds));
            assert_eq!(reads("a.md", holds), reads_so, "{start:?}");
        }
        for name in [
            "a.html",
            "a.HTML",
            "a.rtf",
            "a.svg",
            "a.doc",
            "a.webarchive",
            "a.txt",
            "a.md.html",
            "a.MD",
            ".md",
            "notes",
        ] {
            assert!(!reads(name, b"# Words\n"), "{name}");
        }
        let gone = reads_as_text(&dir.path().join("gone.md"));
        let why = gone.expect_err("gone").to_string();
        assert_eq!(why, "it isn't there any more");
    }
}
