//! Folders on this Mac as you write them, and the ids their names give.
//!
//! A folder is written with `~`, or from where you are; a factory or a
//! project gets its id from its folder's name. Whether a folder may be
//! used, and an id taken, is forged's to say.

use std::path::{Component, Path, PathBuf};

/// The longest id forged takes.
const LONGEST: usize = 63;

/// Where you are, which a folder you write is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Here {
    folder: PathBuf,
    home: Option<PathBuf>,
}

impl Here {
    /// The folder this program was started in.
    pub fn now() -> Self {
        let folder = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let home = std::env::var_os("HOME").filter(|home| !home.is_empty());
        Self {
            folder,
            home: home.map(PathBuf::from),
        }
    }

    /// The whole path of a folder you wrote: `~`, or a path from here,
    /// without its `.` and `..`.
    pub fn whole(&self, written: &str) -> PathBuf {
        let written = written.trim();
        let in_home = match (&self.home, written.strip_prefix('~')) {
            (Some(home), Some("")) => Some(home.clone()),
            (Some(home), Some(rest)) => rest.strip_prefix('/').map(|rest| home.join(rest)),
            _ => None,
        };
        let mut whole = PathBuf::new();
        for part in in_home
            .unwrap_or_else(|| self.folder.join(written))
            .components()
        {
            match part {
                Component::CurDir => {}
                Component::ParentDir => {
                    whole.pop();
                }
                part => whole.push(part),
            }
        }
        whole
    }
}

/// The id a folder's name gives: lowercase letters and digits, from the
/// first letter on, with `-` for anything else. None if it has no letter.
pub fn id_of(folder: &Path) -> Option<String> {
    let name = folder.file_name()?.to_string_lossy().to_lowercase();
    let mut id = String::new();
    for c in name.chars().skip_while(|c| !c.is_ascii_lowercase()) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            id.push(c);
        } else if !id.ends_with('-') {
            id.push('-');
        }
    }
    id.truncate(LONGEST);
    let id = id.trim_end_matches('-');
    (!id.is_empty()).then(|| id.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_read_from_home_from_here_or_as_it_is() {
        let here = Here {
            folder: "/Users/erik/code/shop".into(),
            home: Some("/Users/erik".into()),
        };
        for (written, whole) in [
            ("~/factories/shop", "/Users/erik/factories/shop"),
            (" ~/a/ ", "/Users/erik/a"),
            ("~", "/Users/erik"),
            (".", "/Users/erik/code/shop"),
            ("../docs", "/Users/erik/code/docs"),
            ("web app", "/Users/erik/code/shop/web app"),
            ("/tmp/x", "/tmp/x"),
            // Another person's home is a folder's name here, not theirs.
            ("~anna/x", "/Users/erik/code/shop/~anna/x"),
        ] {
            assert_eq!(here.whole(written), Path::new(whole), "{written:?}");
        }
    }

    #[test]
    fn an_id_is_what_forged_takes() {
        for (name, id) in [
            ("shop", Some("shop")),
            ("Web App_2", Some("web-app-2")),
            ("next.js", Some("next-js")),
            ("2048-game", Some("game")),
            ("a--b--", Some("a-b")),
            ("2048", None),
            ("..", None),
        ] {
            assert_eq!(id_of(&Path::new("/code").join(name)).as_deref(), id);
        }
        let long = "a".repeat(90);
        assert_eq!(id_of(Path::new(&long)).expect("an id").len(), LONGEST);
    }
}
