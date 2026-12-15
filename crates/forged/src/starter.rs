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

/// Write a starter factory into `dir`, which must not hold a factory yet.
pub fn write(
    dir: &Path,
    id: &str,
    name: &str,
    provider: &str,
    model: Option<&str>,
) -> anyhow::Result<()> {
    Slug::new(id)?;
    ensure!(!name.trim().is_empty(), "the factory needs a name");
    let known = crate::providers::known();
    ensure!(
        known.contains(&provider),
        "provider must be one of: {}",
        known.join(", ")
    );
    let model = match (provider, model.map(str::trim)) {
        ("fake", _) => "fake",
        (_, Some(model)) if !model.is_empty() => model,
        (provider, _) => bail!("name the model {provider} should run with --model"),
    };
    if dir.join("forge.toml").exists() {
        bail!("{} already holds a factory", dir.display());
    }
    std::fs::create_dir_all(dir).with_context(|| format!("can't create {}", dir.display()))?;

    let name_toml = toml::Value::String(name.trim().to_string());
    let model = toml::Value::String(model.to_string());
    put(
        dir,
        "forge.toml",
        &format!(
            "[factory]\nid = \"{id}\"\nname = {name_toml}\nschema_version = 2\n\n\
             [defaults]\nprovider = \"{provider}\"\nmodel = {model}\ntemperature = 0.2\n\n\
             [chat]\ndefault_bot = \"product-owner\"\n"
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_a_factory_that_validates() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "acme", "ACME \"Software\"", "fake", None).unwrap();
        let f = forge_core::config::load_factory(dir.path()).unwrap();
        assert_eq!(f.forge.factory.name, "ACME \"Software\"");
        assert_eq!(f.bots.len(), BOTS.len());
        assert_eq!(
            f.default_bot_for("all").map(Slug::as_str),
            Some("product-owner")
        );
    }

    #[test]
    fn refuses_to_overwrite_or_take_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let model = Some("deepseek/deepseek-chat");
        write(dir.path(), "acme", "ACME", "openrouter", model).unwrap();
        let f = forge_core::config::load_factory(dir.path()).unwrap();
        assert_eq!(
            (
                f.forge.defaults.provider.as_str(),
                f.forge.defaults.model.as_str()
            ),
            ("openrouter", "deepseek/deepseek-chat")
        );
        write(dir.path(), "acme", "ACME", "openrouter", model).expect_err("a factory is there");
        let other = tempfile::tempdir().unwrap();
        write(other.path(), "Acme", "ACME", "openrouter", model).expect_err("not a slug");
        write(other.path(), "acme", " ", "openrouter", model).expect_err("no name");
        write(other.path(), "acme", "ACME", "grok", model).expect_err("no such provider");
        write(other.path(), "acme", "ACME", "openrouter", None).expect_err("no model");
        write(other.path(), "acme", "ACME", "ollama", Some(" ")).expect_err("no model");
        assert!(!other.path().join("forge.toml").exists());
    }
}
