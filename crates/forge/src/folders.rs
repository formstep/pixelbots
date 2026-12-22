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
    pub folder: PathBuf,
    pub home: Option<PathBuf>,
    /// The Git checkout it's in, if it's in one: its top folder.
    pub checkout: Option<PathBuf>,
}

impl Here {
    /// The folder this program was started in.
    pub fn now() -> Self {
        let folder = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
        let home = std::env::var_os("HOME").filter(|home| !home.is_empty());
        Self::at(folder, home.map(PathBuf::from))
    }

    /// In `folder`. Your home folder isn't taken for a project, even if
    /// it's in Git.
    fn at(folder: PathBuf, home: Option<PathBuf>) -> Self {
        let top = folder.ancestors().find(|f| f.join(".git").exists());
        let checkout = top.filter(|top| Some(*top) != home.as_deref());
        Self {
            checkout: checkout.map(Path::to_path_buf),
            folder,
            home,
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

    /// `path` as you'd write it, your home folder as `~`.
    pub fn written(&self, path: &Path) -> String {
        let home = self.home.as_deref();
        match home.and_then(|home| path.strip_prefix(home).ok()) {
            Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
            Some(rest) => format!("~/{}", rest.display()),
            None => path.display().to_string(),
        }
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

    fn here(folder: &str) -> Here {
        Here {
            folder: folder.into(),
            home: Some("/Users/erik".into()),
            checkout: None,
        }
    }

    #[test]
    fn a_folder_is_read_from_home_from_here_or_as_it_is() {
        let here = here("/Users/erik/code/shop");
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
        assert_eq!(
            here.written(Path::new("/Users/erik/factories/shop")),
            "~/factories/shop"
        );
        assert_eq!(here.written(Path::new("/Users/erik")), "~");
        assert_eq!(here.written(Path::new("/Users/erika/x")), "/Users/erika/x");
    }

    #[test]
    fn the_checkout_youre_in_is_found_from_a_folder_inside_it() {
        let dir = tempfile::tempdir().expect("a folder");
        let home = dir.path().join("home");
        let shop = home.join("code/shop");
        std::fs::create_dir_all(shop.join("src")).expect("folders");
        let checkout = |folder: PathBuf| Here::at(folder, Some(home.clone())).checkout;
        assert_eq!(checkout(shop.join("src")), None);
        std::fs::create_dir(shop.join(".git")).expect("a repo");
        assert_eq!(checkout(shop.join("src")), Some(shop));
        std::fs::create_dir(home.join(".git")).expect("dotfiles in Git");
        assert_eq!(checkout(home.join("code")), None, "not all of home");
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
