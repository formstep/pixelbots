//! The new factory that `forge factory init` writes (spec §13.1): with the
//! built-in `starter` template's lead, as every factory has one (ADR 50), and
//! no other bot yet. First launch suggests the others (`forge_core::starter`),
//! and `starter.add` writes the ones you pick (ADR 22).

use anyhow::{Context, bail, ensure};
use forge_core::Slug;
use forge_core::config::LEAD;
use forge_core::starter;
use std::path::Path;

/// Write a new factory with its lead into `dir`, which must not hold a
/// factory yet, nor anything else but a new repository's files. Its bots will
/// run in Claude Code, with `model` or Claude Code's default.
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
            "[factory]\nid = \"{id}\"\nname = {name_toml}\nschema_version = 3\n\n\
             [defaults]\n{defaults}"
        ),
    )?;
    put(
        dir,
        "knowledge/GLOSSARY.md",
        "# Glossary\n\n| Term | Meaning |\n|---|---|\n",
    )?;
    let (toml, system) = starter::bot(LEAD).context("the starter has no lead")?;
    put(dir, &format!("bots/{LEAD}/bot.toml"), toml)?;
    put(dir, &format!("bots/{LEAD}/system.md"), system)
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
        assert_eq!(f.bots.len(), 1, "first launch suggests the others");
        assert_eq!(f.team().lead.as_str(), "lead");
        assert_eq!(f.bots["lead"].config.bot.name, "Travis");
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
