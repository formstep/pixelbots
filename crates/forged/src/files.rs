//! Knowledge (spec §10.2): the documents all projects share as they are in
//! their folders, and what one shows. A file is read only as `inside` reads:
//! a plain file inside its folder (no link), small enough, and text.

use crate::host::FactoryHost;
use crate::inside::{self, ReadError};
use crate::local::Folder;
use forge_core::files::{
    KNOWLEDGE, MAX_KNOWLEDGE, MAX_SHOWN, OF_THE_PROJECT, Origin, knowledge_kind, title,
};
use forge_core::redact::Redactor;
use forge_store::artifacts::Found;
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// How much of a file its title is looked for in.
const HEAD: u64 = 4096;

/// The folders on this Mac that the documents are in.
#[derive(Debug, Clone)]
pub struct Homes {
    pub factory: PathBuf,
    /// Ownership of PRODUCT.md and DESIGN.md, not a different read root.
    pub main: String,
    /// The main project's, if it has one that's linked here.
    pub project: Option<Folder>,
}

impl Homes {
    pub fn of(host: &FactoryHost) -> Self {
        let places = host.workplaces();
        let main = places.find(places.projects().main().name.as_str());
        Self {
            factory: host.path.clone(),
            main: places.projects().main().name.to_string(),
            // One that isn't linked on this Mac has nothing to show here.
            project: main.ok().and_then(|main| main.folder),
        }
    }

    pub fn root(&self, origin: Origin) -> Option<&Path> {
        match origin {
            Origin::Factory => Some(&self.factory),
            Origin::Project => self.project.as_ref().map(|folder| folder.path.as_path()),
        }
    }
}

/// The documents there are: the factory's knowledge, then what stands at the
/// top of the main project's folder by the names in [`OF_THE_PROJECT`]. Each is a
/// plain file inside its folder: a link is left out. Their titles are without
/// `secrets`.
pub fn scan(homes: &Homes, secrets: &Redactor) -> Vec<Found> {
    let mut found = knowledge(&homes.factory, secrets);
    if let Some(root) = homes.root(Origin::Project) {
        let there = OF_THE_PROJECT.into_iter();
        let there = there.filter(|(path, ..)| inside::open(root, path).is_ok());
        found.extend(there.map(|(path, kind, title)| Found {
            path: path.into(),
            kind,
            title: title.into(),
        }));
    }
    found
}

/// The knowledge files in the factory at `root`, sorted by path: the
/// glossary, the decisions and the specs, each a plain file inside the
/// factory (one reached through a link is left out), at most
/// [`MAX_KNOWLEDGE`]. Their titles are without `secrets`, which are looked
/// for before a title is cut, so that no part of one is left at its end.
pub fn knowledge(root: &Path, secrets: &Redactor) -> Vec<Found> {
    let base = root.join(KNOWLEDGE);
    let mut paths = vec![forge_core::files::GLOSSARY.to_string()];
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
        let Ok(file) = inside::open_unlinked(root, &path) else {
            continue;
        };
        found.push(Found {
            title: title(&path, &secrets.redact(&head(file))),
            path,
            kind,
        });
    }
    found
}

/// The whole lines in the first [`HEAD`] bytes of a file, as text as far as
/// it reads; what can't be read is no title, so an error reads as nothing.
fn head(file: std::fs::File) -> String {
    let mut bytes = Vec::new();
    if file.take(HEAD + 1).read_to_end(&mut bytes).is_err() {
        bytes.clear();
    }
    if bytes.len() as u64 > HEAD {
        // A line that goes on may have the start of a secret at its end.
        let whole = bytes.iter().rposition(|byte| *byte == b'\n');
        bytes.truncate(whole.unwrap_or_default());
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
    TooLarge,
    NotText,
    /// Reading it failed: why.
    Failed(String),
}

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Gone => write!(f, "it isn't there anymore"),
            Self::Outside => write!(f, "it's a link, or leads out of its folder"),
            Self::TooLarge => write!(
                f,
                "it's larger than {} KB, more than Forge shows",
                MAX_SHOWN / 1024
            ),
            Self::NotText => write!(f, "it isn't text"),
            Self::Failed(why) => write!(f, "it can't be read: {why}"),
        }
    }
}

/// The text of the document at `path`, relative to `root`, the folder it's in
/// and reached through no link ([`inside::read_unlinked`]): the list leaves
/// one that is out.
pub fn read(root: &Path, path: &str) -> Result<String, Unreadable> {
    inside::read_unlinked(root, path, MAX_SHOWN).map_err(|e| match e {
        ReadError::NotFound => Unreadable::Gone,
        ReadError::NotPlain => Unreadable::Outside,
        ReadError::TooBig(_) => Unreadable::TooLarge,
        ReadError::Io(e) if e.kind() == std::io::ErrorKind::InvalidData => Unreadable::NotText,
        ReadError::Io(e) => Unreadable::Failed(e.to_string()),
    })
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
        let knowledge = |root: &Path| super::knowledge(root, &Redactor::default());
        let found = knowledge(&root);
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
        assert_eq!(knowledge(&root).len(), 3, "the specs, in their own folder");

        // One listed before its folder became a link isn't opened either.
        symlink("adr", root.join("knowledge/specs")).unwrap();
        assert_eq!(read(&root, "knowledge/adr/0001-a.md").unwrap(), "# Use A\n");
        let linked = read(&root, "knowledge/specs/0001-a.md");
        assert!(matches!(linked, Err(Unreadable::Outside)), "{linked:?}");
    }

    /// Neither where a title is cut nor where the file is.
    #[test]
    fn no_title_ends_in_a_part_of_a_secret() {
        const VALUE: &str = "tok-4f9a2c7e1b";
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let titled = |text: &str| {
            forge_testkit::write(root, "knowledge/adr/0001-a.md", text);
            let found = knowledge(root, &Redactor::new([VALUE.to_string()]));
            found[0].title.clone()
        };
        let long = "x".repeat(110);
        assert_eq!(
            titled(&format!("# {long}{VALUE}\n")),
            format!("{long}[redacted]")
        );

        // The heading is where the start of the file ends, all but `over`.
        let head = usize::try_from(HEAD).unwrap();
        let ends = |over: usize| {
            let heading = format!("# Use {VALUE}");
            let before = "x".repeat(head + over - heading.len() - 1);
            titled(&format!("{before}\n{heading}\nWhy.\n"))
        };
        assert_eq!(ends(0), "Use [redacted]", "whole");
        assert_eq!(ends(5), "0001-a", "a heading that's cut is none");
    }

    #[test]
    fn of_the_projects_folder_only_two_plain_files_by_name_are_listed() {
        let dir = tempfile::tempdir().unwrap();
        let shop = dir.path().join("shop");
        for path in ["README.md", "docs/PRODUCT.md", ".env"] {
            forge_testkit::write(&shop, path, "# Not listed\n");
        }
        let listed = |project: Option<&Path>| {
            let homes = Homes {
                factory: dir.path().join("factory"),
                main: "shop".into(),
                project: project.map(|path| Folder {
                    name: forge_core::Slug::new("shop").unwrap(),
                    path: path.into(),
                }),
            };
            let found = scan(&homes, &Redactor::default()).into_iter();
            let found = found.map(|f| (f.path, f.title));
            found.collect::<Vec<_>>()
        };
        assert_eq!(listed(Some(&shop)), []);
        // It's called the same whatever its text says.
        forge_testkit::write(&shop, "PRODUCT.md", "# The shop's till\n");
        forge_testkit::write(dir.path(), "secret.md", "# Outside\n");
        symlink(dir.path().join("secret.md"), shop.join("DESIGN.md")).unwrap();
        let product = ("PRODUCT.md".to_string(), "Product".to_string());
        assert_eq!(listed(Some(&shop)), [product]);
        assert_eq!(read(&shop, "DESIGN.md"), Err(Unreadable::Outside));
        assert_eq!(listed(None), [], "no folder on this Mac");
        assert_eq!(listed(Some(&dir.path().join("gone"))), []);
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
            Err(Unreadable::TooLarge)
        );
        std::fs::write(root.join("knowledge/adr/0005-e.md"), [0xff, 0xfe, 0x00]).unwrap();
        assert_eq!(
            read(&root, "knowledge/adr/0005-e.md"),
            Err(Unreadable::NotText)
        );
    }
}
