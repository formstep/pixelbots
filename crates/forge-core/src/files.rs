//! Knowledge (spec §10.2, ADR 55): the documents all projects share.
//!
//! The glossary, the decisions and the specs are the factory's own
//! (`knowledge/GLOSSARY.md`, `knowledge/adr/`, `knowledge/briefs/`); what the
//! product is and how it looks stand at the top of the main project's folder.
//! The files a project's bots write are `project_files`'.

str_enum!(
    /// What a document is (Appendix A's `artifacts.kind`).
    ArtifactKind {
        Glossary => "glossary",
        Decision => "decision",
        Brief => "brief",
        /// What the product is and who it's for.
        Product => "product",
        /// How the product looks.
        Design => "design",
    }
);

str_enum!(
    /// Which folder a document is in.
    Origin {
        /// The factory's.
        Factory => "factory",
        /// The main project's, with its code.
        Project => "project",
    }
);

impl ArtifactKind {
    pub fn origin(self) -> Origin {
        match self {
            Self::Glossary | Self::Decision | Self::Brief => Origin::Factory,
            Self::Product | Self::Design => Origin::Project,
        }
    }
}

/// The documents at the top of the main project's folder, by the one name
/// each is looked for, with what it's called whatever its text says.
pub const OF_THE_PROJECT: [(&str, ArtifactKind, &str); 2] = [
    ("PRODUCT.md", ArtifactKind::Product, "Product"),
    ("DESIGN.md", ArtifactKind::Design, "Design"),
];

/// The most of a file Forge shows, in bytes.
pub const MAX_SHOWN: u64 = 256 * 1024;

/// The most knowledge files Forge lists.
pub const MAX_KNOWLEDGE: usize = 500;

/// The factory's knowledge folder, relative to its root.
pub const KNOWLEDGE: &str = "knowledge";

/// The factory's glossary, relative to its root.
pub const GLOSSARY: &str = "knowledge/GLOSSARY.md";

/// What the knowledge file at `path` (relative to the factory root, with
/// `/`) is, if it's one: the glossary, a decision in `adr/` or a spec in
/// `briefs/`, each a file directly in its folder.
pub fn knowledge_kind(path: &str) -> Option<ArtifactKind> {
    let rest = path.strip_prefix("knowledge/")?;
    if rest == "GLOSSARY.md" {
        return Some(ArtifactKind::Glossary);
    }
    let (folder, name) = rest.split_once('/')?;
    if name.is_empty() || name.contains('/') || name.starts_with('.') {
        return None;
    }
    match folder {
        "adr" if is_markdown(name) => Some(ArtifactKind::Decision),
        "briefs" => Some(ArtifactKind::Brief),
        _ => None,
    }
}

fn is_markdown(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md"))
}

/// A file's title: its first `# ` heading near the top, else its name
/// without the extension.
pub fn title(path: &str, head: &str) -> String {
    let heading = head
        .lines()
        .take(40)
        .find_map(|l| l.strip_prefix("# "))
        .map(str::trim)
        .filter(|h| !h.is_empty());
    if let Some(heading) = heading {
        return heading.chars().take(120).collect();
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.')
        .map_or(name, |(stem, _)| stem)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knowledge_is_the_glossary_decisions_and_specs_in_their_folders() {
        let kind = knowledge_kind;
        assert_eq!(kind("knowledge/GLOSSARY.md"), Some(ArtifactKind::Glossary));
        assert_eq!(
            kind("knowledge/adr/0001-sqlite.md"),
            Some(ArtifactKind::Decision)
        );
        assert_eq!(
            kind("knowledge/briefs/export.html"),
            Some(ArtifactKind::Brief)
        );
        for not in [
            "knowledge/adr/0001.txt",
            "knowledge/adr/old/0001.md",
            "knowledge/adr/.hidden.md",
            "knowledge/notes/a.md",
            "knowledge/glossary.md",
            "bots/qa/system.md",
            "GLOSSARY.md",
        ] {
            assert_eq!(kind(not), None, "{not}");
        }
    }

    #[test]
    fn a_title_is_the_first_heading_else_the_name() {
        assert_eq!(
            title("knowledge/adr/0001-sqlite.md", "---\n# Use SQLite\n\nWhy."),
            "Use SQLite"
        );
        assert_eq!(
            title("knowledge/adr/0001-sqlite.md", "No heading."),
            "0001-sqlite"
        );
        assert_eq!(title("knowledge/briefs/README", ""), "README");
        assert_eq!(title("knowledge/GLOSSARY.md", "#   \n"), "GLOSSARY");
    }
}
