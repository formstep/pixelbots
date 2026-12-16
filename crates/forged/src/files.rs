//! Files (spec §10.2): the factory's knowledge files as they are in its
//! folder, and what a file shows. A file is read only if it's a regular
//! file inside the factory root (no link leads out), small enough and text.

use forge_core::files::{KNOWLEDGE, MAX_KNOWLEDGE, MAX_SHOWN, knowledge_kind, title};
use forge_store::artifacts::Found;
use std::io::Read as _;
use std::path::Path;

/// How much of a file its title is looked for in.
const HEAD: u64 = 4096;

/// The knowledge files in the factory at `root`, sorted by path: the
/// glossary, the decisions and the specs, each a regular file inside the
/// factory (a link, or a folder that leads out, is left out), at most
/// [`MAX_KNOWLEDGE`].
pub fn scan(root: &Path) -> Vec<Found> {
    let Ok(real_root) = root.canonicalize() else {
        return Vec::new();
    };
    let base = root.join(KNOWLEDGE);
    let mut paths = Vec::new();
    paths.push(format!("{KNOWLEDGE}/GLOSSARY.md"));
    for folder in ["adr", "briefs"] {
        let Ok(entries) = std::fs::read_dir(base.join(folder)) else {
            continue;
        };
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                paths.push(format!("{KNOWLEDGE}/{folder}/{name}"));
            }
        }
    }
    paths.sort();
    let mut found = Vec::new();
    for path in paths {
        if found.len() >= MAX_KNOWLEDGE {
            break;
        }
        let Some(kind) = knowledge_kind(&path) else {
            continue;
        };
        let full = root.join(&path);
        let regular = std::fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_file());
        let inside = full
            .canonicalize()
            .is_ok_and(|real| real.starts_with(&real_root));
        if !regular || !inside {
            continue;
        }
        let head = head(&full);
        found.push(Found {
            title: title(&path, &head),
            path,
            kind,
        });
    }
    found
}

/// The start of a file, as text as far as it reads.
fn head(path: &Path) -> String {
    let mut bytes = Vec::new();
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.take(HEAD).read_to_end(&mut bytes);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Why a file can't be shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unreadable {
    /// It isn't there anymore.
    Gone,
    /// A link, or a folder on its way that leads out of the factory.
    Outside,
    TooLarge(u64),
    NotText,
}

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gone => write!(f, "it isn't in the factory anymore"),
            Self::Outside => write!(f, "it's a link, or leads out of the factory"),
            Self::TooLarge(size) => write!(f, "it's {size} bytes; Forge shows at most {MAX_SHOWN}"),
            Self::NotText => write!(f, "it isn't text"),
        }
    }
}

/// The text of the factory file at `path`, relative to `root`.
pub fn read(root: &Path, path: &str) -> Result<String, Unreadable> {
    let full = root.join(path);
    let meta = std::fs::symlink_metadata(&full).map_err(|_gone| Unreadable::Gone)?;
    if !meta.file_type().is_file() {
        return Err(Unreadable::Outside);
    }
    let real_root = root.canonicalize().map_err(|_gone| Unreadable::Gone)?;
    let real = full.canonicalize().map_err(|_gone| Unreadable::Gone)?;
    if !real.starts_with(&real_root) {
        return Err(Unreadable::Outside);
    }
    if meta.len() > MAX_SHOWN {
        return Err(Unreadable::TooLarge(meta.len()));
    }
    let bytes = std::fs::read(&real).map_err(|_gone| Unreadable::Gone)?;
    String::from_utf8(bytes).map_err(|_binary| Unreadable::NotText)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::files::ArtifactKind;
    use std::os::unix::fs::symlink;

    #[test]
    fn knowledge_is_listed_from_its_folders_and_links_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("factory");
        forge_testkit::write(&root, "knowledge/GLOSSARY.md", "# Glossary\n");
        forge_testkit::write(&root, "knowledge/adr/0001-a.md", "# Use A\n");
        forge_testkit::write(&root, "knowledge/adr/notes.txt", "not a decision\n");
        forge_testkit::write(&root, "knowledge/briefs/export.md", "Export.\n");
        forge_testkit::write(&root, "knowledge/other/x.md", "elsewhere\n");
        forge_testkit::write(dir.path(), "secret.md", "# Outside\n");
        symlink(
            dir.path().join("secret.md"),
            root.join("knowledge/adr/0002-b.md"),
        )
        .unwrap();
        symlink("0001-a.md", root.join("knowledge/adr/0009-link.md")).unwrap();
        forge_testkit::write(dir.path(), "elsewhere/plan.md", "# Outside\n");
        symlink(dir.path().join("elsewhere"), root.join("knowledge/briefs2")).unwrap();
        std::fs::rename(
            root.join("knowledge/briefs"),
            root.join("knowledge/briefs-old"),
        )
        .unwrap();
        std::fs::rename(
            root.join("knowledge/briefs2"),
            root.join("knowledge/briefs"),
        )
        .unwrap();
        let found = scan(&root);
        let listed: Vec<(&str, ArtifactKind, &str)> = found
            .iter()
            .map(|f| (f.path.as_str(), f.kind, f.title.as_str()))
            .collect();
        assert_eq!(
            listed,
            [
                ("knowledge/GLOSSARY.md", ArtifactKind::Glossary, "Glossary"),
                ("knowledge/adr/0001-a.md", ArtifactKind::Decision, "Use A"),
            ]
        );
        std::fs::remove_file(root.join("knowledge/briefs")).unwrap();
        std::fs::rename(
            root.join("knowledge/briefs-old"),
            root.join("knowledge/briefs"),
        )
        .unwrap();
        assert_eq!(scan(&root).len(), 3, "the specs, in their own folder");
    }

    #[test]
    fn only_a_small_text_file_inside_the_factory_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("factory");
        forge_testkit::write(&root, "knowledge/adr/0001-a.md", "# Use A\n");
        assert_eq!(read(&root, "knowledge/adr/0001-a.md").unwrap(), "# Use A\n");
        assert_eq!(read(&root, "knowledge/adr/9.md"), Err(Unreadable::Gone));

        forge_testkit::write(dir.path(), "secret.md", "outside\n");
        symlink(
            dir.path().join("secret.md"),
            root.join("knowledge/adr/0002-b.md"),
        )
        .unwrap();
        assert_eq!(
            read(&root, "knowledge/adr/0002-b.md"),
            Err(Unreadable::Outside)
        );
        // A link is refused even when it leads to a file inside.
        symlink("0001-a.md", root.join("knowledge/adr/0006-f.md")).unwrap();
        assert_eq!(
            read(&root, "knowledge/adr/0006-f.md"),
            Err(Unreadable::Outside)
        );
        // A folder on the way that leads out.
        forge_testkit::write(dir.path(), "elsewhere/0003-c.md", "outside\n");
        symlink(dir.path().join("elsewhere"), root.join("knowledge/briefs")).unwrap();
        assert_eq!(
            read(&root, "knowledge/briefs/0003-c.md"),
            Err(Unreadable::Outside)
        );

        let big = "x".repeat(usize::try_from(MAX_SHOWN).unwrap() + 1);
        forge_testkit::write(&root, "knowledge/adr/0004-d.md", &big);
        assert_eq!(
            read(&root, "knowledge/adr/0004-d.md"),
            Err(Unreadable::TooLarge(MAX_SHOWN + 1))
        );
        std::fs::write(root.join("knowledge/adr/0005-e.md"), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(
            read(&root, "knowledge/adr/0005-e.md"),
            Err(Unreadable::NotText)
        );
    }
}
