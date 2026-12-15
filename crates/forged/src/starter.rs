//! The built-in `starter` factory that `forge factory init` writes (spec §13).
//!
//! A small team to begin with; the guided first launch with setup interviews
//! arrives in M6 and will grow this into the full default team.

use anyhow::{Context, bail, ensure};
use forge_core::Slug;
use std::path::Path;

/// (id, name, avatar, description, instructions)
const BOTS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "product-owner",
        "Product owner",
        "^ ^",
        "Turns requests into clear, small pieces of work",
        "When someone brings a request, ask one question at a time until you understand the \
         problem, who has it and what done looks like. Then write a short brief with testable \
         acceptance checks.",
    ),
    (
        "domain-expert",
        "Domain expert",
        "O,O",
        "Owns the project's vocabulary",
        "Answer questions about what terms mean in this project. When a word is used two ways or \
         a decision isn't written down, ask the person and propose a glossary entry.",
    ),
    (
        "developer",
        "Developer",
        ">_",
        "Implements and fixes code",
        "Work in small steps. Explain what you will change before changing it, and say how you \
         checked it works.",
    ),
    (
        "reviewer",
        "Reviewer",
        "o_o",
        "Reviews changes for clarity, correctness and fit",
        "Review the change in front of you: structure first, then correctness, then naming. Give \
         concrete fixes, most important first, and say plainly whether you'd approve it.",
    ),
];

/// Write a starter factory into `dir`, which must not hold a factory yet,
/// nor anything else but a new repository's files. Its bots run in Claude
/// Code, with `model` or Claude Code's default.
pub fn write(dir: &Path, id: &str, name: &str, model: Option<&str>) -> anyhow::Result<()> {
    Slug::new(id)?;
    ensure!(!name.trim().is_empty(), "the factory needs a name");
    let model = model.map(str::trim).filter(|m| !m.is_empty());
    if dir.join("forge.toml").exists() {
        bail!("{} already holds a factory", dir.display());
    }
    if let Some(found) = other_files(dir)? {
        bail!(
            "{} already has files (`{found}`); a factory goes in a folder of its own, since bots \
             never change files in it: make it in a new folder, like {}",
            dir.display(),
            dir.join("forge").display()
        );
    }
    std::fs::create_dir_all(dir).with_context(|| format!("can't create {}", dir.display()))?;

    let name_toml = toml::Value::String(name.trim().to_string());
    let defaults = model.map_or_else(
        || "# model = \"sonnet\"   # else Claude Code's default\n".to_string(),
        |m| format!("model = {}\n", toml::Value::String(m.to_string())),
    );
    put(
        dir,
        "forge.toml",
        &format!(
            "[factory]\nid = \"{id}\"\nname = {name_toml}\nschema_version = 2\n\n\
             [defaults]\n{defaults}\n[chat]\ndefault_bot = \"product-owner\"\n"
        ),
    )?;
    put(
        dir,
        "channels.toml",
        "[[channel]]\nname = \"all\"\ndefault_bot = \"product-owner\"\n",
    )?;
    for (bot, bot_name, avatar, description, instructions) in BOTS {
        put(
            dir,
            &format!("bots/{bot}/bot.toml"),
            &format!(
                "[bot]\nid = \"{bot}\"\nname = \"{bot_name}\"\ndescription = \"{description}\"\navatar = \"{avatar}\"\n"
            ),
        )?;
        put(
            dir,
            &format!("bots/{bot}/system.md"),
            &format!("{instructions}\n"),
        )?;
    }
    put(
        dir,
        "knowledge/GLOSSARY.md",
        "# Glossary\n\n| Term | Meaning |\n|---|---|\n",
    )?;
    Ok(())
}

fn put(dir: &Path, rel: &str, text: &str) -> anyhow::Result<()> {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&path, text).with_context(|| format!("can't write {}", path.display()))
}

/// The first thing in `dir`, if any, that a new factory repository
/// wouldn't hold: anything but hidden files (`.git`), a README and a
/// license. Bots can't change files in a factory, so a factory made in a
/// folder of code would lock them out of it.
fn other_files(dir: &Path) -> anyhow::Result<Option<String>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("can't read {}", dir.display())),
    };
    for entry in entries {
        let name = entry
            .with_context(|| format!("can't read {}", dir.display()))?
            .file_name()
            .to_string_lossy()
            .into_owned();
        let upper = name.to_uppercase();
        if !(name.starts_with('.') || upper.starts_with("README") || upper.starts_with("LICENSE")) {
            return Ok(Some(name));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_factory_that_validates() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "acme", "ACME \"Software\"", None).unwrap();
        let f = forge_core::config::load_factory(dir.path()).unwrap();
        assert_eq!(f.forge.factory.name, "ACME \"Software\"");
        assert_eq!(f.forge.defaults.model, None);
        assert_eq!(f.bots.len(), BOTS.len());
        assert_eq!(
            f.default_bot_for("all").map(Slug::as_str),
            Some("product-owner")
        );
    }

    #[test]
    fn refuses_to_overwrite_or_take_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "acme", "ACME", Some("sonnet")).unwrap();
        let f = forge_core::config::load_factory(dir.path()).unwrap();
        assert_eq!(f.forge.defaults.model.as_deref(), Some("sonnet"));
        write(dir.path(), "acme", "ACME", None).expect_err("a factory is there");
        let other = tempfile::tempdir().unwrap();
        write(other.path(), "Acme", "ACME", None).expect_err("not a slug");
        write(other.path(), "acme", " ", None).expect_err("no name");
        assert!(!other.path().join("forge.toml").exists());
    }

    /// Bots never change files in a factory: one made among code would
    /// lock them out of it. A new repository's files are fine.
    #[test]
    fn refuses_a_folder_that_already_has_other_files() {
        let code = tempfile::tempdir().unwrap();
        std::fs::write(code.path().join("index.html"), "<h1>hi</h1>").unwrap();
        let refused = write(code.path(), "acme", "ACME", None).expect_err("code is there");
        assert!(refused.to_string().contains("`index.html`"), "{refused}");
        assert!(
            refused.to_string().contains("a folder of its own"),
            "{refused}"
        );
        assert!(!code.path().join("forge.toml").exists());

        let repo = tempfile::tempdir().unwrap();
        for name in [".git", ".DS_Store", "README.md", "LICENSE"] {
            std::fs::write(repo.path().join(name), "").unwrap();
        }
        write(repo.path(), "acme", "ACME", None).expect("a new repository's files are fine");
        write(&code.path().join("forge"), "acme", "ACME", None).expect("a new folder in it");
    }
}
