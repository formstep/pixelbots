//! Every factory file the user guide shows loads (docs/guide).
//!
//! A `toml` block's first line names its file (`# routines/review.toml`);
//! a `markdown` block that a bot or a skill needs names its file after the
//! language (```` ```markdown skills/x/SKILL.md ````). Each `toml` example is
//! loaded with [`load_factory`], the loader every factory goes through, in a
//! new factory with the starter's bots and the guide's other examples, so an
//! example may name a bot or a server another one makes.

use forge_core::config::{is_guarded, load_factory};
use forge_testkit::guide::{self, Block};
use std::collections::BTreeMap;
use std::path::Path;

/// The factory `pixelbots factory init --bots all` makes, as files.
fn starter_factory(root: &Path) {
    forge_testkit::write(
        root,
        "forge.toml",
        "[factory]\nid = \"acme\"\nname = \"ACME\"\nschema_version = 3\n",
    );
    forge_testkit::write(
        root,
        "knowledge/GLOSSARY.md",
        "# Glossary\n\n| Term | Meaning |\n|---|---|\n",
    );
    for (path, text) in forge_core::starter::FILES {
        if path.starts_with("bots/") {
            forge_testkit::write(root, path, text);
        }
    }
}

/// The factory path a `toml` example says it is, from its first line.
fn named(block: &Block) -> &str {
    let first = block.text.lines().next().unwrap_or_default();
    let Some(path) = first.strip_prefix("# ").map(str::trim) else {
        panic!(
            "{}: a toml example starts with the file it is, like `# routines/review.toml`",
            block.at()
        );
    };
    // Public documentation refers to the top-level settings by its role.
    // Keep checking the actual on-disk path with the same guard and loader.
    let path = if path == "Factory settings" {
        "forge.toml"
    } else {
        path
    };
    assert!(
        is_guarded(path) && Path::new(path).extension().is_some_and(|e| e == "toml"),
        "{}: `{path}` isn't a file a factory loads",
        block.at()
    );
    path
}

#[test]
fn every_factory_file_in_the_guide_loads() {
    let blocks = guide::blocks();
    let tomls: Vec<(&str, &Block)> = blocks
        .iter()
        .filter(|b| b.lang() == "toml")
        .map(|b| (named(b), b))
        .collect();
    let given: Vec<(&str, &Block)> = blocks
        .iter()
        .filter(|b| b.lang() == "markdown")
        .filter_map(|b| Some((b.file()?, b)))
        .collect();
    assert!(!tomls.is_empty(), "the guide's toml examples weren't found");

    // Beside the one being loaded: the markdown files, and the first
    // example of each other file.
    let mut around: BTreeMap<&str, &Block> = given.into_iter().collect();
    for (path, block) in &tomls {
        around.entry(path).or_insert(block);
    }
    for (path, block) in &tomls {
        let dir = tempfile::tempdir().expect("a folder");
        starter_factory(dir.path());
        for (file, other) in &around {
            forge_testkit::write(dir.path(), file, &other.text);
        }
        forge_testkit::write(dir.path(), path, &block.text);
        if let Err(issues) = load_factory(dir.path()) {
            // Each problem by the example that wrote its file.
            let said: Vec<String> = issues
                .iter()
                .map(|issue| {
                    let from = if issue.file == *path {
                        Some(*block)
                    } else {
                        around.get(issue.file.as_str()).copied()
                    };
                    let at = from.map_or_else(|| "the starter's files".into(), Block::at);
                    format!("{at}: {issue}")
                })
                .collect();
            panic!("the guide's files don't load:\n{}", said.join("\n"));
        }
    }
}
