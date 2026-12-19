//! Loading the bots of a factory: each folder under `bots/`, and under each
//! installed template's `bots/`, its `bot.toml` checked, its skills and
//! system prompt read. Not the rest of the factory (`load.rs`).

use super::{Files, Issues, check_model, is_contained_relative, read_toml, resolves_inside};
use crate::config::guarded::MAX_GUARDED;
use crate::config::read::read_text;
use crate::config::schema::{BotBudgets, BotToml, PermissionsSection};
use crate::config::skills::{MAX_SKILL, Skill, read_skill};
use crate::config::{Bot, KNOWLEDGE_KINDS, is_credential_name, parse_duration};
use crate::ids::Slug;
use crate::permissions::{CommandRule, Mode, RuleSource};
use std::collections::BTreeMap;
use std::path::Path;

/// Every bot folder under `bots/` and under each of `templates`' `bots/`,
/// by id; a bot with any issue isn't one (its issues are recorded), nor is
/// one whose id another has (ADR 21: a template's names are refused where
/// they clash).
pub(super) fn load(
    root: &Path,
    files: Files<'_>,
    templates: &[Slug],
    issues: &mut Issues,
) -> BTreeMap<Slug, Bot> {
    let mut bots = BTreeMap::<Slug, Bot>::new();
    for template in std::iter::once(None).chain(templates.iter().map(Some)) {
        let top = crate::template::top(template);
        for folder in super::folders(&root.join(format!("{top}bots"))) {
            let Some(bot) = one(root, files, template, &folder, issues) else {
                continue;
            };
            let id = bot.config.bot.id.clone();
            if let Some(first) = bots.get(&id) {
                let suggest = template.map_or_else(String::new, |t| format!(" (`{t}-{id}`)"));
                issues.push(
                    bot.toml_path(),
                    format!(
                        "bot `{id}` is also {}: rename this one{suggest}",
                        first.dir()
                    ),
                );
                continue;
            }
            bots.insert(id, bot);
        }
    }
    bots
}

/// Load one bot folder, of the installed template `template` or the
/// factory's own; `None` if it has any issue (all of them recorded).
fn one(
    root: &Path,
    files: Files<'_>,
    template: Option<&Slug>,
    folder: &str,
    issues: &mut Issues,
) -> Option<Bot> {
    let top = crate::template::top(template);
    let rel_dir = format!("{top}bots/{folder}");
    let bot_dir = root.join(&rel_dir);
    if !resolves_inside(root, &bot_dir) {
        issues.push(&rel_dir, "points outside the factory folder");
        return None;
    }
    let rel = format!("{rel_dir}/bot.toml");
    if !files.has(root, &rel) {
        // On disk but not trusted: not a bot until you trust it.
        if !root.join(&rel).exists() {
            issues.push(&rel, "is missing");
        }
        return None;
    }
    let config: BotToml = read_toml(root, files, &rel, issues)?;

    let before = issues.0.len();
    check_bot(folder, &rel, &config, issues);
    let system_prompt = read_system_prompt(root, &rel_dir, &rel, &config, issues);
    let skills = read_skills(root, template, &rel, &config, issues);
    (issues.0.len() == before).then_some(Bot {
        config,
        system_prompt,
        skills,
        template: template.cloned(),
    })
}

fn check_bot(folder: &str, rel: &str, config: &BotToml, issues: &mut Issues) {
    if config.bot.id.as_str() != folder {
        issues.push(
            rel,
            format!(
                "bot.id `{}` must match its folder name `{folder}`",
                config.bot.id
            ),
        );
    }
    if config.bot.id.as_str() == crate::chat::YOU {
        issues.push(
            rel,
            "bot.id `you` is kept for you, the person: a bot's @you mentions you",
        );
    }
    if config.bot.id.as_str() == crate::chat::EVERYONE {
        issues.push(
            rel,
            "bot.id `all` is kept for @all, which asks every bot in a channel",
        );
    }
    if config.bot.name.trim().is_empty() {
        issues.push(rel, "bot.name can't be empty");
    }
    // Its setup run reads the skill as it reads any of its skills (ADR 23).
    if let Some(setup) = &config.setup
        && !config.context.skills.contains(&setup.skill)
    {
        issues.push(
            rel,
            format!(
                "setup.skill `{}` must be one of its context.skills",
                setup.skill
            ),
        );
    }
    for (n, r) in config.permissions.commands.iter().enumerate() {
        if let Err(e) = CommandRule::parse(&r.rule, r.mode, RuleSource::Bot) {
            issues.push(rel, format!("permissions.commands[{n}]: {e}"));
        }
    }
    check_secrets(rel, &config.permissions, issues);
    for name in &config.permissions.env {
        if is_credential_name(name) {
            issues.push(
                rel,
                format!(
                    "permissions.env: `{name}` looks like a credential; bots' commands never \
                     get tokens from your shell (Forge holds them)"
                ),
            );
        }
    }
    for k in &config.context.knowledge {
        if !KNOWLEDGE_KINDS.contains(&k.as_str()) {
            issues.push(
                rel,
                format!(
                    "context.knowledge: `{k}` isn't one of {}",
                    KNOWLEDGE_KINDS.join(", ")
                ),
            );
        }
    }
    if let Some(model) = &config.model.model {
        check_model(rel, "model.model", model, issues);
    }
    check_budgets(rel, &config.budgets, issues);
}

/// Each secret granted once, to commands written as rules, never to Forge's
/// own (`forge browser` runs inside forged, which takes no secret), and
/// never also taken from your shell.
fn check_secrets(rel: &str, perms: &PermissionsSection, issues: &mut Issues) {
    let mut seen = std::collections::BTreeSet::new();
    for (n, grant) in perms.secrets.iter().enumerate() {
        let name = &grant.name;
        if !seen.insert(name) {
            issues.push(
                rel,
                format!("permissions.secrets: `{name}` is granted twice; list its commands once"),
            );
        }
        if grant.commands.is_empty() {
            issues.push(
                rel,
                format!("permissions.secrets[{n}]: `{name}` is granted to no command"),
            );
        }
        for rule in &grant.commands {
            match CommandRule::parse(rule, Mode::Always, RuleSource::Bot) {
                Err(e) => issues.push(rel, format!("permissions.secrets[{n}]: {e}")),
                Ok(r) if crate::browser::is_forge(&r.words) => issues.push(
                    rel,
                    format!(
                        "permissions.secrets[{n}]: `{rule}` is Forge's own command, which is \
                         given no secret"
                    ),
                ),
                Ok(_) => {}
            }
        }
        if perms.env.iter().any(|v| v == name.as_str()) {
            issues.push(
                rel,
                format!(
                    "permissions.secrets: `{name}` is also in permissions.env; a secret's value \
                     comes from Forge, never from your shell"
                ),
            );
        }
    }
}

fn check_budgets(rel: &str, b: &BotBudgets, issues: &mut Issues) {
    for (key, value) in [
        ("wall_time", &b.wall_time),
        ("tool_timeout", &b.tool_timeout),
    ] {
        if let Some(v) = value
            && parse_duration(v).is_none_or(|s| s == 0)
        {
            issues.push(
                rel,
                format!("budgets.{key} must look like \"45m\", \"90s\" or \"2h\""),
            );
        }
    }
    if b.tokens == Some(0) || b.tool_calls == Some(0) {
        issues.push(
            rel,
            "budgets.tokens and budgets.tool_calls must be at least 1",
        );
    }
}

/// The skills a bot lists, each from its `skills/<id>/SKILL.md`, in its
/// template's folder if it's a template's: a plain file inside the factory
/// folder, no larger than [`MAX_SKILL`], whose front matter names it.
fn read_skills(
    root: &Path,
    template: Option<&Slug>,
    rel: &str,
    config: &BotToml,
    issues: &mut Issues,
) -> Vec<Skill> {
    let top = crate::template::top(template);
    let mut skills = Vec::new();
    for skill in &config.context.skills {
        let dir = format!("{top}skills/{skill}");
        let file_rel = format!("{dir}/SKILL.md");
        let file = root.join(&file_rel);
        let builtin = crate::browser::builtin_skill(skill.as_str());
        if let (false, Some(text)) = (root.join(&dir).exists(), builtin) {
            match read_skill(skill, text) {
                Ok(read) => skills.push(read),
                Err(e) => issues.push(rel, format!("Forge's own `{skill}` skill {e}")),
            }
            continue;
        }
        if !file.exists() {
            issues.push(rel, format!("context.skills: `{skill}` has no {file_rel}"));
            continue;
        }
        if !resolves_inside(root, &file) {
            issues.push(
                rel,
                format!("context.skills: {dir} points outside the factory folder"),
            );
            continue;
        }
        let text = match read_text(&file, MAX_SKILL) {
            Ok(text) => text,
            Err(e) => {
                issues.push(&file_rel, e.to_string());
                continue;
            }
        };
        match read_skill(skill, &text) {
            Ok(read) => skills.push(Skill {
                template: template.cloned(),
                ..read
            }),
            Err(e) => issues.push(&file_rel, e.to_string()),
        }
    }
    skills
}

fn read_system_prompt(
    root: &Path,
    rel_dir: &str,
    rel: &str,
    config: &BotToml,
    issues: &mut Issues,
) -> String {
    let file = &config.context.system_prompt;
    if !is_contained_relative(file) {
        issues.push(
            rel,
            "context.system_prompt must be a path inside the bot's folder",
        );
        return String::new();
    }
    let prompt_rel = format!("{rel_dir}/{file}");
    let path = root.join(&prompt_rel);
    if !path.exists() {
        issues.push(&prompt_rel, "is missing");
        return String::new();
    }
    if !resolves_inside(&root.join(rel_dir), &path) {
        issues.push(&prompt_rel, "points outside the bot's folder");
        return String::new();
    }
    read_text(&path, MAX_GUARDED).unwrap_or_else(|e| {
        issues.push(&prompt_rel, e.to_string());
        String::new()
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{FORGE, PO, factory, messages};
    use super::*;
    use crate::config::load_factory;
    use std::fs;

    #[test]
    fn a_bots_skills_are_read_from_their_front_matter_and_refused_when_unusable() {
        let po = Slug::new("product-owner").unwrap();
        let ok = factory(&[
            ("forge.toml", FORGE),
            ("bots/product-owner/bot.toml", PO),
            (
                "bots/product-owner/system.md",
                "You turn requests into cards.",
            ),
            (
                "skills/grill-me/SKILL.md",
                "---\nname: grill-me\ndescription: >\n  Ask hard questions\n  about a plan.\n---\n# Grill me\n",
            ),
        ]);
        let f = load_factory(ok.path()).unwrap();
        assert_eq!(
            f.bots[&po].skills,
            [Skill {
                id: Slug::new("grill-me").unwrap(),
                description: "Ask hard questions about a plan.".into(),
                template: None,
            }]
        );

        let big = format!(
            "---\nname: grill-me\ndescription: d\n---\n{}",
            "x".repeat(usize::try_from(MAX_SKILL).unwrap())
        );
        for (text, why) in [
            (
                "# Grill me\n",
                "skills/grill-me/SKILL.md: has no front matter",
            ),
            (
                "---\nname: grill-me\n---\n",
                "skills/grill-me/SKILL.md: its front matter has no `description`",
            ),
            (
                "---\nname: grill-you\ndescription: d\n---\n",
                "skills/grill-me/SKILL.md: its front matter's name `grill-you` isn't the skill's folder `grill-me`",
            ),
            (
                big.as_str(),
                "skills/grill-me/SKILL.md: is larger than 64 KB",
            ),
        ] {
            let dir = factory(&[
                ("forge.toml", FORGE),
                ("bots/product-owner/bot.toml", PO),
                (
                    "bots/product-owner/system.md",
                    "You turn requests into cards.",
                ),
                ("skills/grill-me/SKILL.md", text),
            ]);
            let msgs = messages(&dir).join("\n");
            assert!(msgs.contains(why), "missing {why:?} in:\n{msgs}");
        }

        // A SKILL.md that isn't a plain file is never read: a folder, or a
        // FIFO, which would hold the load until something wrote to it.
        for fifo in [false, true] {
            let dir = factory(&[
                ("forge.toml", FORGE),
                ("bots/product-owner/bot.toml", PO),
                (
                    "bots/product-owner/system.md",
                    "You turn requests into cards.",
                ),
            ]);
            let skill = dir.path().join("skills/grill-me/SKILL.md");
            if fifo {
                fs::create_dir_all(skill.parent().unwrap()).unwrap();
                let made = std::process::Command::new("mkfifo").arg(&skill).status();
                assert!(made.unwrap().success());
            } else {
                fs::create_dir_all(&skill).unwrap();
            }
            let msgs = messages(&dir).join("\n");
            let why = "skills/grill-me/SKILL.md: isn't a plain file";
            assert!(msgs.contains(why), "missing {why:?} in:\n{msgs}");
        }

        // A link to a skill outside the factory folder is never read.
        let outside = tempfile::tempdir().unwrap();
        fs::write(
            outside.path().join("SKILL.md"),
            "---\nname: grill-me\ndescription: d\n---\n",
        )
        .unwrap();
        let dir = factory(&[
            ("forge.toml", FORGE),
            ("bots/product-owner/bot.toml", PO),
            (
                "bots/product-owner/system.md",
                "You turn requests into cards.",
            ),
        ]);
        fs::create_dir_all(dir.path().join("skills")).unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("skills/grill-me")).unwrap();
        let msgs = messages(&dir).join("\n");
        assert!(
            msgs.contains("context.skills: skills/grill-me points outside the factory folder"),
            "{msgs}"
        );
    }

    /// The factory whose bots develop Forge (spec §22) loads, its skills
    /// with their descriptions.
    /// A setup's skill is one of the bot's own skills, read as they are.
    #[test]
    fn a_setup_skill_is_one_of_the_bots_skills() {
        let skill = "---\nname: qa-setup\ndescription: Interview them.\n---\n# Setup\n";
        let without = || {
            let toml =
                "[bot]\nid = \"product-owner\"\nname = \"PO\"\n[setup]\nskill = \"qa-setup\"\n";
            let dir = factory(&[
                ("forge.toml", FORGE),
                ("bots/product-owner/bot.toml", toml),
                (
                    "bots/product-owner/system.md",
                    "You turn requests into cards.",
                ),
                ("skills/qa-setup/SKILL.md", skill),
            ]);
            messages(&dir).join("\n")
        };
        let msgs = without();
        assert!(
            msgs.contains("setup.skill `qa-setup` must be one of its context.skills"),
            "{msgs}"
        );
        let toml = "[bot]\nid = \"product-owner\"\nname = \"PO\"\n[context]\n\
                    skills = [\"qa-setup\"]\n[setup]\nskill = \"qa-setup\"\n";
        let ok = factory(&[
            ("forge.toml", FORGE),
            ("bots/product-owner/bot.toml", toml),
            (
                "bots/product-owner/system.md",
                "You turn requests into cards.",
            ),
            ("skills/qa-setup/SKILL.md", skill),
        ]);
        load_factory(ok.path()).expect("it loads");
    }

    #[test]
    fn budgets_must_be_usable() {
        let dir = factory(&[
            (
                "forge.toml",
                &format!("{FORGE}\n[budgets]\ntool_timeout = \"soon\"\nrun_tool_calls = 0\n"),
            ),
            (
                "bots/product-owner/bot.toml",
                &format!("{PO}\n[budgets]\nwall_time = \"0s\"\ntokens = 0\n"),
            ),
            ("bots/product-owner/system.md", "x"),
            (
                "skills/grill-me/SKILL.md",
                "---\nname: grill-me\ndescription: Ask hard questions about a plan.\n---\n",
            ),
        ]);
        assert_eq!(
            messages(&dir),
            [
                "forge.toml: budgets.tool_timeout must look like \"45m\", \"90s\" or \"2h\"",
                "forge.toml: budgets.run_tokens and budgets.run_tool_calls must be at least 1",
                "bots/product-owner/bot.toml: budgets.wall_time must look like \"45m\", \"90s\" or \"2h\"",
                "bots/product-owner/bot.toml: budgets.tokens and budgets.tool_calls must be at least 1",
                // A bot with problems isn't loaded.
                "forge.toml: chat.default_bot `product-owner` isn't a bot in bots/",
            ]
        );
    }
}
