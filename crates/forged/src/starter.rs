//! The new factory that `factory.init` writes (spec §13.1): with the built-in
//! `starter` template's lead, as every factory has one (ADR 50), which then
//! proposes the others (ADR 51). A script may have more of the starter's bots
//! made with it.

use anyhow::{Context, bail, ensure};
use forge_core::Slug;
use forge_core::config::LEAD;
use forge_core::starter;
use forge_core::text::shown;
use std::fmt::Write as _;
use std::path::Path;

/// What names every bot of the starter.
const ALL: &str = "all";

/// A factory to make.
#[derive(Debug, Clone)]
pub struct New {
    pub id: String,
    pub name: String,
    /// What its bots run on in Claude Code; its default without one.
    pub model: Option<String>,
    /// Its bots, from [`bots`].
    pub bots: Vec<&'static str>,
}

/// The starter's bots a new factory has, if you `named` these: the lead
/// first, and every one for `all`. The error names those there aren't.
pub fn bots(named: &[String]) -> Result<Vec<&'static str>, String> {
    let is_known = |name: &&String| *name == ALL || starter::BOTS.contains(&name.as_str());
    let unknown: Vec<String> = named
        .iter()
        .filter(|name| !is_known(name))
        .map(|name| format!("`{}`", shown(name)))
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "the starter has no bot {}; it has {}",
            unknown.join(", "),
            starter::BOTS.join(", ")
        ));
    }
    let is_named = |bot: &str| bot == LEAD || named.iter().any(|name| name == ALL || name == bot);
    let bots = starter::BOTS.iter().copied();
    Ok(bots.filter(|bot| is_named(bot)).collect())
}

/// Refuse to make the factory `new` in `dir` if its id or name can't be one,
/// or if `dir` holds a factory, or anything else but a new repository's files.
pub fn check(dir: &Path, new: &New) -> anyhow::Result<()> {
    Slug::new(&new.id)?;
    ensure!(!new.name.trim().is_empty(), "the factory needs a name");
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
    Ok(())
}

/// Write the factory `new` into `dir`, unless [`check`] refuses it.
pub fn write(dir: &Path, new: &New) -> anyhow::Result<()> {
    check(dir, new)?;
    let New {
        id,
        name,
        model,
        bots,
    } = new;
    let model = model.as_deref().map(str::trim).filter(|m| !m.is_empty());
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
    if bots.contains(&"process-coach") {
        for (file, text) in starter::IMPROVEMENT {
            put(dir, &format!("templates/improvement/{file}"), text)?;
        }
    }
    for bot in bots {
        let (toml, system) = starter::bot(bot).context("the starter has no such bot")?;
        let mut config = toml.to_string();
        let skills = starter::skills(bot);
        if !skills.is_empty() {
            write!(
                config,
                "\n[context]\nskills = {}\n",
                toml::Value::try_from(skills)?
            )?;
        }
        put(dir, &format!("bots/{bot}/bot.toml"), &config)?;
        put(dir, &format!("bots/{bot}/system.md"), system)?;
    }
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

    /// ACME, with its lead alone.
    fn acme() -> New {
        New {
            id: "acme".into(),
            name: "ACME".into(),
            model: None,
            bots: vec![LEAD],
        }
    }

    #[test]
    fn writes_a_factory_that_validates() {
        let dir = tempfile::tempdir().unwrap();
        let named = New {
            name: "ACME \"Software\"".into(),
            ..acme()
        };
        write(dir.path(), &named).unwrap();
        let f = forge_core::config::load_factory(dir.path()).unwrap();
        assert_eq!(f.forge.factory.name, "ACME \"Software\"");
        assert_eq!(f.forge.defaults.model, None);
        assert_eq!(f.bots.len(), 1, "the lead proposes the others");
        assert_eq!(f.team().lead.as_str(), "lead");
        assert_eq!(f.bots["lead"].config.bot.name, "Lead");
    }

    #[test]
    fn refuses_to_overwrite_or_take_bad_input() {
        let dir = tempfile::tempdir().unwrap();
        let on_sonnet = New {
            model: Some("sonnet".into()),
            ..acme()
        };
        write(dir.path(), &on_sonnet).unwrap();
        let f = forge_core::config::load_factory(dir.path()).unwrap();
        assert_eq!(f.forge.defaults.model.as_deref(), Some("sonnet"));
        write(dir.path(), &acme()).expect_err("a factory is there");
        let other = tempfile::tempdir().unwrap();
        let not_a_slug = New {
            id: "Acme".into(),
            ..acme()
        };
        write(other.path(), &not_a_slug).expect_err("not a slug");
        let nameless = New {
            name: " ".into(),
            ..acme()
        };
        write(other.path(), &nameless).expect_err("no name");
        assert!(!other.path().join("forge.toml").exists());
    }

    #[test]
    fn a_script_names_the_starters_bots_and_the_lead_is_always_one() {
        let named = |names: &[&str]| {
            let names: Vec<String> = names.iter().map(ToString::to_string).collect();
            bots(&names)
        };
        assert_eq!(named(&[]), Ok(vec![LEAD]));
        let two = Ok(vec![LEAD, "backend-developer", "tester"]);
        assert_eq!(named(&["tester", "backend-developer"]), two);
        assert_eq!(
            named(&["tester", "lead", "backend-developer", "tester"]),
            two
        );
        assert_eq!(named(&["all"]), Ok(starter::BOTS.to_vec()));
        let refused = named(&["tester", "ghost", "../qa", "all"]).expect_err("two aren't there");
        assert!(
            refused.contains("no bot `ghost`, `../qa`; it has lead,"),
            "{refused}"
        );

        let dir = tempfile::tempdir().unwrap();
        let all = New {
            bots: named(&["all"]).unwrap(),
            ..acme()
        };
        write(dir.path(), &all).unwrap();
        let f = forge_core::config::load_factory(dir.path()).unwrap();
        assert_eq!(f.bots.len(), starter::BOTS.len());
        for name in ["card-retro", "weekly-audit"] {
            assert_eq!(
                f.routines[name].first_switch(),
                forge_core::routine::Switch::Off
            );
        }
        let coach = &f.bots["process-coach"];
        let assigned: Vec<_> = coach.skills.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            assigned,
            [
                "retrospective",
                "skill-creator",
                "factory-auditor",
                "automation-advisor"
            ]
        );
        for (role, name) in [
            ("tester", "skill-evaluator"),
            ("glossary-keeper", "knowledge-maintainer"),
        ] {
            assert!(f.bots[role].skills.iter().any(|s| s.id.as_str() == name));
        }
        for bot in f.bots.values() {
            for skill in &bot.skills {
                let text = crate::tools::skills::whole(dir.path(), skill).unwrap();
                crate::tools::skills::check_text(
                    &skill.id,
                    &text,
                    &forge_core::redact::Redactor::default(),
                )
                .unwrap();
            }
        }
    }

    /// Bots never change files in a factory: one made among code would
    /// lock them out of it. A new repository's files are fine.
    #[test]
    fn refuses_a_folder_that_already_has_other_files() {
        let code = tempfile::tempdir().unwrap();
        std::fs::write(code.path().join("index.html"), "<h1>hi</h1>").unwrap();
        let refused = write(code.path(), &acme()).expect_err("code is there");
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
        write(repo.path(), &acme()).expect("a new repository's files are fine");
        write(&code.path().join("forge"), &acme()).expect("a new folder in it");
    }
}
