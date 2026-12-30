//! The copies you opened: of a project's file, which is a row in the
//! factory's database and has no path, and of a document that your editor
//! could take for more than text. Each is read-only, in a folder of its own.
//!
//! Those folders are in Forge's data folder, where a bot's sandboxed commands
//! can neither read nor write. In a temporary folder they could do both, and
//! swap a folder for a link while Forge works in it.
//!
//! An editor may read its file again at any time, and another terminal may
//! have just made one, so a copy stays for a day.

use anyhow::{Context, ensure};
use forge_proto::paths::OPENED_FOLDER;
use std::fs::{DirBuilder, DirEntry, OpenOptions, Permissions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Only yours.
const FOLDERS_MODE: u32 = 0o700;
/// Only yours, and only to read.
const COPYS_MODE: u32 = 0o400;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A copy with this `text` of the file called `name`, in a new folder in
/// Forge's `data`; its whole path.
pub fn make(data: &Path, name: &str, text: &str) -> anyhow::Result<PathBuf> {
    let mut parts = Path::new(name).components();
    let is_a_name = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(only)), None) if only == name
    );
    ensure!(is_a_name, "its name is a path");
    let folder = tempfile::Builder::new()
        .prefix("copy-")
        .permissions(Permissions::from_mode(FOLDERS_MODE))
        .tempdir_in(made_folder(data)?)?;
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

/// What the copy of the file `name` is called: the Mac reads a file as plain
/// text, whatever is in it, only if its name ends in `.txt`. By any other
/// name, or none, a text that begins as a web page is drawn as one, and the
/// pictures it names are loaded.
fn shown_as(name: &str) -> String {
    match Path::new(name).extension() {
        Some(ending) if ending == "txt" => name.into(),
        _ => format!("{name}.txt"),
    }
}

/// The folder all copies are in, made if it isn't there.
fn made_folder(data: &Path) -> anyhow::Result<PathBuf> {
    let made = DirBuilder::new()
        .mode(FOLDERS_MODE)
        .create(data.join(OPENED_FOLDER));
    match made {
        Err(e) if e.kind() != ErrorKind::AlreadyExists => {
            return Err(e).context("Forge's folder for copies can't be made");
        }
        _ => {}
    }
    let folder = folder(data)?;
    std::fs::set_permissions(&folder, Permissions::from_mode(FOLDERS_MODE))?;
    Ok(folder)
}

/// The folder all copies are in, if that's what it is: never a link to
/// another.
fn folder(data: &Path) -> anyhow::Result<PathBuf> {
    let at = data.canonicalize()?.join(OPENED_FOLDER);
    let is_one = at.symlink_metadata()?.is_dir();
    ensure!(is_one, "Forge's folder for copies is a link or a file");
    Ok(at)
}

/// Remove the copies in Forge's `data` that are older than a day `now`. What
/// can't be read or removed stays for the next time, and so does whatever
/// isn't a copy.
pub fn remove_old(data: &Path, now: SystemTime) {
    let Ok(all) = folder(data).and_then(|at| Ok(std::fs::read_dir(at)?)) else {
        return;
    };
    for one in all.flatten().filter(|one| is_old_folder(one, now)) {
        let Ok(files) = std::fs::read_dir(one.path()) else {
            continue;
        };
        for copy in files.flatten().filter(is_copy) {
            let _ = std::fs::remove_file(copy.path());
        }
        // With something of yours in it, it isn't empty and stays.
        let _ = std::fs::remove_dir(one.path());
    }
}

/// Whether `entry` is a folder, not a link to one, in which nothing came or
/// went for a day.
fn is_old_folder(entry: &DirEntry, now: SystemTime) -> bool {
    let Ok(is) = entry.metadata() else {
        return false;
    };
    let age = is
        .modified()
        .ok()
        .and_then(|at| now.duration_since(at).ok());
    is.is_dir() && age.is_some_and(|age| age > DAY)
}

/// Whether `entry` is a file with a copy's rights, not a link to one: what
/// you saved beside a copy has others.
fn is_copy(entry: &DirEntry) -> bool {
    entry
        .metadata()
        .is_ok_and(|is| is.is_file() && is.permissions().mode() & 0o777 == COPYS_MODE)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn mode(at: &Path) -> u32 {
        at.metadata().expect("it's there").permissions().mode() & 0o777
    }

    fn data() -> tempfile::TempDir {
        tempfile::tempdir().expect("a folder")
    }

    const HOUR: Duration = Duration::from_secs(60 * 60);

    /// A day and an hour from now.
    fn tomorrow() -> SystemTime {
        SystemTime::now() + DAY + HOUR
    }

    #[test]
    fn a_copy_has_the_files_text_and_only_you_can_read_it() {
        let data = data();
        let at = make(data.path(), "plan.md", "Ask three first.\n").expect("a copy");
        let text = std::fs::read_to_string(&at).expect("its text");
        assert_eq!(text, "Ask three first.\n");
        assert_eq!(mode(&at), 0o400);
        let own = at.parent().expect("a folder of its own");
        let all = own.parent().expect("the copies' folder");
        let real = data.path().canonicalize().expect("its real path");
        assert_eq!(all, real.join(OPENED_FOLDER));
        assert_eq!((mode(own), mode(all)), (0o700, 0o700));
        // One that others could read is only yours again.
        std::fs::set_permissions(all, Permissions::from_mode(0o755)).expect("set");
        let again = make(data.path(), "plan.md", "Newer.").expect("another");
        assert_ne!(again, at, "one you read stays as it is");
        assert_eq!(mode(all), 0o700);
    }

    #[test]
    fn every_copy_is_called_text() {
        let data = data();
        for (name, called) in [
            ("page.html", "page.html.txt"),
            ("page.HTML", "page.HTML.txt"),
            ("notes.md", "notes.md.txt"),
            ("list.csv", "list.csv.txt"),
            ("a.json", "a.json.txt"),
            ("a.rtf", "a.rtf.txt"),
            ("a.svg", "a.svg.txt"),
            ("a.txt.html", "a.txt.html.txt"),
            ("a.TXT", "a.TXT.txt"),
            ("LICENSE", "LICENSE.txt"),
            (".txt", ".txt.txt"),
            ("-a.md", "-a.md.txt"),
            ("plan.txt", "plan.txt"),
        ] {
            let at = make(data.path(), name, "x").expect("a copy");
            assert!(at.is_absolute() && at.ends_with(called), "{at:?}");
        }
    }

    #[test]
    fn a_name_that_leads_elsewhere_makes_no_copy() {
        let data = data();
        for name in ["../a.md", "/etc/a.md", "a/b.md", "a.md/", "..", ".", ""] {
            assert!(make(data.path(), name, "x").is_err(), "{name}");
        }
        let left = std::fs::read_dir(data.path()).expect("the folder").count();
        assert_eq!(left, 0);
    }

    /// Neither to make a copy nor to remove one.
    #[test]
    fn a_link_in_place_of_the_copies_folder_isnt_followed() {
        let (data, elsewhere) = (data(), data());
        let made = make(elsewhere.path(), "plan.md", "Yours.").expect("a copy");
        let there = elsewhere.path().join(OPENED_FOLDER);
        symlink(&there, data.path().join(OPENED_FOLDER)).expect("a link");
        let refused = make(data.path(), "plan.md", "x").expect_err("a link");
        let why = "Forge's folder for copies is a link or a file";
        assert_eq!(refused.to_string(), why);
        assert_eq!(std::fs::read_dir(&there).expect("it").count(), 1);
        remove_old(data.path(), tomorrow());
        assert!(made.exists());
    }

    #[test]
    fn a_link_in_place_of_a_copys_own_folder_isnt_followed() {
        let (data, elsewhere) = (data(), data());
        let made = make(elsewhere.path(), "server.pem", "Yours.").expect("a copy");
        make(data.path(), "plan.md", "Old.").expect("a copy");
        let link = data.path().join(OPENED_FOLDER).join("copy-link");
        symlink(made.parent().expect("its folder"), &link).expect("a link");
        remove_old(data.path(), tomorrow());
        assert!(made.exists() && link.symlink_metadata().is_ok());
    }

    /// Another terminal may have just made one, which no editor read yet.
    #[test]
    fn only_a_copy_older_than_a_day_goes() {
        let data = data();
        let now = SystemTime::now();
        let old = make(data.path(), "old.md", "Old.").expect("a copy");
        let old = old.parent().expect("its folder");
        let folder = std::fs::File::open(old).expect("the folder");
        folder.set_modified(now - DAY * 2).expect("set");
        let new = make(data.path(), "new.md", "New.").expect("a copy");
        remove_old(data.path(), now);
        assert!(!old.exists() && new.exists());
        remove_old(data.path(), now + DAY - HOUR);
        assert!(new.exists(), "not a day old yet");
        remove_old(data.path(), tomorrow());
        assert!(!new.exists());
    }

    #[test]
    fn nothing_but_copies_goes() {
        let data = data();
        // You kept something beside a copy, and a link to something.
        let copy = make(data.path(), "sites.md", "Old.").expect("a copy");
        let yours = copy.with_file_name("notes.md");
        std::fs::write(&yours, "Mine.").expect("written");
        let kept = data.path().join("forge.db");
        std::fs::write(&kept, "x").expect("written");
        std::fs::set_permissions(&kept, Permissions::from_mode(0o400)).expect("set");
        symlink(&kept, copy.with_file_name("link.txt")).expect("a link");
        let file = data.path().join(OPENED_FOLDER).join("copy-file");
        std::fs::write(&file, "x").expect("written");

        remove_old(data.path(), tomorrow());
        assert!(!copy.exists());
        for stays in [&yours, &kept, &file, &copy.with_file_name("link.txt")] {
            assert!(stays.exists(), "{stays:?}");
        }
        remove_old(&data.path().join("not-there"), tomorrow());
    }
}
