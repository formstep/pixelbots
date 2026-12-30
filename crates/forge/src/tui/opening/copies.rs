//! The copies of projects' files that you opened. Such a file is a row in the
//! factory's database and has no path, so your editor gets a copy: read-only,
//! and in a temporary folder of its own that only you can read.
//!
//! An editor may read its file again at any time, so a copy stays until Forge
//! opens the next time. Only what's surely a copy goes then.

use anyhow::ensure;
use std::fs::{DirEntry, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

/// What the name of a copy's folder starts with.
const FOLDER: &str = "forge-copy-";
/// Only yours.
const FOLDERS_MODE: u32 = 0o700;
/// Only yours, and only to read.
const COPYS_MODE: u32 = 0o400;

/// A copy with this `text` of the file called `name`, in a new folder in
/// `temp`; its whole path.
pub fn make(temp: &Path, name: &str, text: &str) -> anyhow::Result<PathBuf> {
    let mut parts = Path::new(name).components();
    let is_a_name = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(only)), None) if only == name
    );
    ensure!(is_a_name, "its name is a path");
    let folder = tempfile::Builder::new()
        .prefix(FOLDER)
        .permissions(Permissions::from_mode(FOLDERS_MODE))
        .tempdir_in(temp.canonicalize()?)?;
    let at = folder.path().join(shown_as(name));
    let mut copy = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(COPYS_MODE)
        .open(&at)?;
    copy.write_all(text.as_bytes())?;
    // From here on it's `remove_old`'s.
    let _kept = folder.keep();
    Ok(at)
}

/// What the copy of the file `name` is called: the same, but for a web page.
/// The Mac's own text editor draws one as a page and loads the pictures it
/// names, unless its name says that it's text.
fn shown_as(name: &str) -> String {
    let ending = Path::new(name).extension();
    let is_page = ending.is_some_and(|e| {
        let page = |of| e.eq_ignore_ascii_case(of);
        page("html") || page("htm")
    });
    if is_page {
        format!("{name}.txt")
    } else {
        name.into()
    }
}

/// Remove the copies in `temp` from before. What can't be read or removed
/// stays for the next time, and so does whatever isn't a copy.
pub fn remove_old(temp: &Path) {
    let Ok(all) = std::fs::read_dir(temp) else {
        return;
    };
    for folder in all.flatten().filter(is_copys_folder) {
        let Ok(files) = std::fs::read_dir(folder.path()) else {
            continue;
        };
        for copy in files.flatten().filter(is_copy) {
            let _ = std::fs::remove_file(copy.path());
        }
        // With something of yours in it, it isn't empty and stays.
        let _ = std::fs::remove_dir(folder.path());
    }
}

/// Neither of these follows a link.
fn is_copys_folder(entry: &DirEntry) -> bool {
    let named = entry.file_name().to_string_lossy().starts_with(FOLDER);
    named && is_yours(entry, FOLDERS_MODE).is_ok_and(|kind| kind.is_dir())
}

fn is_copy(entry: &DirEntry) -> bool {
    is_yours(entry, COPYS_MODE).is_ok_and(|kind| kind.is_file())
}

/// What `entry` is, if it's yours with these rights.
fn is_yours(entry: &DirEntry, mode: u32) -> io::Result<std::fs::FileType> {
    let is = entry.metadata()?;
    let yours = is.uid() == nix::unistd::getuid().as_raw();
    if yours && is.mode() & 0o777 == mode {
        Ok(is.file_type())
    } else {
        Err(io::ErrorKind::PermissionDenied.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn mode(at: &Path) -> u32 {
        at.metadata().expect("it's there").mode() & 0o777
    }

    fn temp() -> tempfile::TempDir {
        tempfile::tempdir().expect("a folder")
    }

    #[test]
    fn a_copy_has_the_files_name_and_text_and_only_you_can_read_it() {
        let temp = temp();
        let at = make(temp.path(), "plan.md", "Ask three first.\n").expect("a copy");
        assert!(at.is_absolute() && at.ends_with("plan.md"), "{at:?}");
        let text = std::fs::read_to_string(&at).expect("its text");
        assert_eq!(text, "Ask three first.\n");
        assert_eq!(mode(&at), 0o400);
        assert_eq!(mode(at.parent().expect("a folder")), 0o700);
        let again = make(temp.path(), "plan.md", "Newer.").expect("another");
        assert_ne!(again, at, "one you read stays as it is");
    }

    #[test]
    fn a_web_pages_copy_is_called_text() {
        let temp = temp();
        for (name, called) in [
            ("page.html", "page.html.txt"),
            ("page.HTM", "page.HTM.txt"),
            ("html", "html"),
            ("sites.csv", "sites.csv"),
            ("-a.md", "-a.md"),
        ] {
            let at = make(temp.path(), name, "x").expect("a copy");
            assert!(at.is_absolute() && at.ends_with(called), "{at:?}");
        }
    }

    #[test]
    fn a_name_that_leads_elsewhere_makes_no_copy() {
        let temp = temp();
        for name in ["../a.md", "/etc/a.md", "a/b.md", "a.md/", "..", ".", ""] {
            assert!(make(temp.path(), name, "x").is_err(), "{name}");
        }
        let left = std::fs::read_dir(temp.path()).expect("the folder").count();
        assert_eq!(left, 0);
    }

    #[test]
    fn old_copies_go_and_nothing_else_does() {
        let temp = temp();
        let inside = |path: &str| temp.path().join(path);
        let old = make(temp.path(), "plan.md", "Old.").expect("a copy");

        // You kept something beside a copy.
        let beside = make(temp.path(), "sites.md", "Old.").expect("a copy");
        let yours = beside.with_file_name("notes.md");
        std::fs::write(&yours, "Mine.").expect("written");

        // Others' files, one as a copy is but for its folder's name.
        std::fs::create_dir(inside("other")).expect("made");
        std::fs::write(inside("other/a.md"), "x").expect("written");
        for path in ["other", "other/a.md"] {
            let mode = if path == "other" { 0o700 } else { 0o400 };
            std::fs::set_permissions(inside(path), Permissions::from_mode(mode)).expect("set");
        }
        std::fs::write(inside("forge-copy-file"), "x").expect("written");
        // A folder of that name with other rights, and a link to a real one.
        std::fs::create_dir(inside("forge-copy-open")).expect("made");
        std::fs::set_permissions(inside("forge-copy-open"), Permissions::from_mode(0o755))
            .expect("set");
        symlink(inside("other"), inside("forge-copy-link")).expect("a link");

        remove_old(temp.path());
        assert!(!old.parent().expect("its folder").exists());
        assert!(!beside.exists() && yours.exists());
        for path in [
            "other/a.md",
            "forge-copy-file",
            "forge-copy-open",
            "forge-copy-link",
        ] {
            assert!(inside(path).symlink_metadata().is_ok(), "{path}");
        }
        remove_old(&inside("not-there"));
    }
}
