//! Reading a factory folder and checking it, collecting every problem.
//!
//! Every path must stay inside the factory root after symlinks are resolved;
//! a file that points elsewhere is an issue, never followed.

use super::guarded::is_guarded;
use super::schema::{BotToml, ChannelToml, ChannelsToml, ForgeToml, PolicyToml};
use super::skills::{MAX_SKILL, Skill, read_skill};
use super::{Bot, Factory, Issue, KNOWLEDGE_KINDS, SCHEMA_VERSION, parse_duration};
use crate::ids::Slug;
use crate::permissions::{CommandRule, Mode, RuleSource};
use serde::de::DeserializeOwned;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

/// The guarded files (see [`super::is_guarded`]) in the versions in force,
/// by factory path (`bots/developer/bot.toml`). forged builds it from the
/// versions you trust (spec §8.6).
pub type Verified = BTreeMap<String, Vec<u8>>;

/// Load and validate the factory at `root`, every file as it is on disk.
/// For checking a folder; forged runs on [`load_factory_with`].
pub fn load_factory(root: &Path) -> Result<Factory, Vec<Issue>> {
    load(root, Files::Disk)
}

/// Load and validate the factory at `root`, reading every guarded file from
/// `verified` and never from disk: a guarded file not in it is absent.
pub fn load_factory_with(root: &Path, verified: &Verified) -> Result<Factory, Vec<Issue>> {
    load(root, Files::Trusted(verified))
}

/// Where the loader reads the factory's files from.
#[derive(Debug, Clone, Copy)]
enum Files<'a> {
    /// Every file as it is on disk.
    Disk,
    /// Guarded files only in the versions in force, never from disk; the
    /// rest from disk.
    Trusted(&'a Verified),
}

impl Files<'_> {
    /// Is `rel` there to load? A guarded file is there only if trusted.
    fn has(self, root: &Path, rel: &str) -> bool {
        match self {
            Self::Trusted(verified) if is_guarded(rel) => verified.contains_key(rel),
            _ => root.join(rel).exists(),
        }
    }

    /// The names of the policy files to load (`caps.toml`), unsorted.
    fn policies(self, root: &Path) -> Vec<String> {
        match self {
            // Every policy is guarded: the ones in force are the verified
            // ones, even if deleted from disk since.
            Self::Trusted(verified) => verified
                .keys()
                .filter_map(|path| path.strip_prefix("policies/"))
                .map(String::from)
                .collect(),
            Self::Disk => std::fs::read_dir(root.join("policies"))
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    /// The text of `rel`; `None` if it isn't there or can't be read (an
    /// issue, recorded).
    fn text(self, root: &Path, rel: &str, issues: &mut Issues) -> Option<String> {
        if let Self::Trusted(verified) = self
            && is_guarded(rel)
        {
            return match String::from_utf8(verified.get(rel)?.clone()) {
                Ok(text) => Some(text),
                Err(e) => {
                    issues.push(rel, format!("can't be read: {}", e.utf8_error()));
                    None
                }
            };
        }
        let path = root.join(rel);
        if !path.exists() {
            return None;
        }
        if !resolves_inside(root, &path) {
            issues.push(rel, "points outside the factory folder");
            return None;
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(e) => {
                issues.push(rel, format!("can't be read: {e}"));
                None
            }
        }
    }
}

fn load(root: &Path, files: Files<'_>) -> Result<Factory, Vec<Issue>> {
    let mut issues = Issues::default();

    if !files.has(root, "forge.toml") {
        issues.push("forge.toml", "is missing; is this a factory folder?");
        return Err(issues.0);
    }
    let forge: Option<ForgeToml> = read_toml(root, files, "forge.toml", &mut issues);
    if let Some(f) = &forge {
        check_forge_toml(f, &mut issues);
    }

    let bots = load_bots(root, files, &mut issues);
    let channels_file: ChannelsToml =
        read_toml(root, files, "channels.toml", &mut issues).unwrap_or_default();
    let channels = check_channels(channels_file, &bots, &mut issues);
    let policies = load_policies(root, files, &bots, &mut issues);

    if let Some(f) = &forge
        && let Some(bot) = &f.chat.default_bot
        && !bots.contains_key(bot)
    {
        issues.push(
            "forge.toml",
            format!("chat.default_bot `{bot}` isn't a bot in bots/"),
        );
    }

    match forge {
        Some(forge) if issues.0.is_empty() => Ok(Factory {
            root: root.to_path_buf(),
            forge,
            bots,
            channels,
            policies,
        }),
        _ => Err(issues.0),
    }
}

#[derive(Default)]
struct Issues(Vec<Issue>);

impl Issues {
    fn push(&mut self, file: impl Into<String>, message: impl Into<String>) {
        self.0.push(Issue {
            file: file.into(),
            message: message.into(),
        });
    }
}

fn check_forge_toml(f: &ForgeToml, issues: &mut Issues) {
    let version = f.factory.schema_version;
    if version > SCHEMA_VERSION {
        issues.push(
            "forge.toml",
            format!(
                "schema_version {version} is newer than this Forge understands ({SCHEMA_VERSION}); upgrade Forge"
            ),
        );
    } else if version < SCHEMA_VERSION {
        issues.push(
            "forge.toml",
            format!(
                "schema_version {version} is older than {SCHEMA_VERSION}; run `forge factory migrate`"
            ),
        );
    }
    for (key, value) in [
        ("run_wall_time", &f.budgets.run_wall_time),
        ("tool_timeout", &f.budgets.tool_timeout),
    ] {
        if parse_duration(value).is_none_or(|s| s == 0) {
            issues.push(
                "forge.toml",
                format!("budgets.{key} must look like \"45m\", \"90s\" or \"2h\""),
            );
        }
    }
    if f.budgets.run_tokens == 0 || f.budgets.run_tool_calls == 0 {
        issues.push(
            "forge.toml",
            "budgets.run_tokens and budgets.run_tool_calls must be at least 1",
        );
    }
    if f.budgets.max_concurrent_runs == 0 {
        issues.push(
            "forge.toml",
            "budgets.max_concurrent_runs must be at least 1",
        );
    }
    if let Some(model) = &f.defaults.model {
        check_model("forge.toml", "defaults.model", model, issues);
    }
}

/// A model name is passed to Claude Code as an argument: a name, never
/// something it could read as an option.
fn check_model(rel: &str, key: &str, model: &str, issues: &mut Issues) {
    let fits = |c: char| c.is_ascii_alphanumeric() || "._:/[]-".contains(c);
    if model.is_empty() || model.starts_with('-') || !model.chars().all(fits) {
        issues.push(
            rel,
            format!("{key} `{model}` isn't a model name; use one Claude Code knows, e.g. `sonnet`"),
        );
    }
}

/// `policies/*.toml`, by file name without `.toml`.
fn load_policies(
    root: &Path,
    files: Files<'_>,
    bots: &BTreeMap<Slug, Bot>,
    issues: &mut Issues,
) -> BTreeMap<String, PolicyToml> {
    let mut names = files.policies(root);
    names.retain(|n| !n.starts_with('.') && !n.contains('/') && is_toml(n));
    names.sort();
    let mut policies = BTreeMap::new();
    for name in names {
        let rel = format!("policies/{name}");
        let Some(policy) = read_toml::<PolicyToml>(root, files, &rel, issues) else {
            continue;
        };
        let before = issues.0.len();
        check_policy(&rel, &policy, bots, issues);
        if issues.0.len() == before {
            let stem = Path::new(&name).file_stem().unwrap_or_default();
            policies.insert(stem.to_string_lossy().into_owned(), policy);
        }
    }
    policies
}

/// A `.toml` file name in any case: macOS file systems ignore case, so a
/// policy named `caps.TOML` must not be skipped.
fn is_toml(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
}

fn check_policy(rel: &str, policy: &PolicyToml, bots: &BTreeMap<Slug, Bot>, issues: &mut Issues) {
    const ONLY_CAPS: &str = "a policy can only cap: use `ask` or `never`";
    for (n, r) in policy.commands.iter().enumerate() {
        if let Err(e) = CommandRule::parse(&r.rule, r.mode, RuleSource::FactoryPolicy) {
            issues.push(rel, format!("commands[{n}]: {e}"));
        } else if r.mode == Mode::Always {
            issues.push(rel, format!("commands[{n}]: {ONLY_CAPS}"));
        }
    }
    for (op, mode) in [
        ("read", policy.files.read),
        ("write", policy.files.write),
        ("delete", policy.files.delete),
    ] {
        if mode == Some(Mode::Always) {
            issues.push(rel, format!("files.{op}: {ONLY_CAPS}"));
        }
    }
    for &action in crate::board::BoardAction::ALL {
        if policy.board.get(action) == Some(Mode::Always) {
            issues.push(rel, format!("board.{action}: {ONLY_CAPS}"));
        }
    }
    for bot in &policy.bots {
        if !bots.contains_key(bot) {
            issues.push(rel, format!("bots: `{bot}` isn't a bot in bots/"));
        }
    }
}

fn load_bots(root: &Path, files: Files<'_>, issues: &mut Issues) -> BTreeMap<Slug, Bot> {
    let Ok(entries) = std::fs::read_dir(root.join("bots")) else {
        return BTreeMap::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() || t.is_symlink()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();

    names
        .into_iter()
        .filter_map(|name| load_bot(root, files, &name, issues))
        .map(|bot| (bot.config.bot.id.clone(), bot))
        .collect()
}

/// Load one bot folder; `None` if it has any issue (all of them recorded).
fn load_bot(root: &Path, files: Files<'_>, folder: &str, issues: &mut Issues) -> Option<Bot> {
    let rel_dir = format!("bots/{folder}");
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
    let skills = read_skills(root, &rel, &config, issues);
    (issues.0.len() == before).then_some(Bot {
        config,
        system_prompt,
        skills,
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
    for (n, r) in config.permissions.commands.iter().enumerate() {
        if let Err(e) = CommandRule::parse(&r.rule, r.mode, RuleSource::Bot) {
            issues.push(rel, format!("permissions.commands[{n}]: {e}"));
        }
    }
    for name in &config.permissions.env {
        if super::is_credential_name(name) {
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

fn check_budgets(rel: &str, b: &super::schema::BotBudgets, issues: &mut Issues) {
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

/// The skills a bot lists, each from its `skills/<id>/SKILL.md`: a plain
/// file inside the factory folder, no larger than [`MAX_SKILL`], whose
/// front matter names it.
fn read_skills(root: &Path, rel: &str, config: &BotToml, issues: &mut Issues) -> Vec<Skill> {
    let mut skills = Vec::new();
    for skill in &config.context.skills {
        let file_rel = format!("skills/{skill}/SKILL.md");
        let file = root.join(&file_rel);
        if !file.exists() {
            issues.push(
                rel,
                format!("context.skills: `{skill}` has no skills/{skill}/SKILL.md"),
            );
            continue;
        }
        if !resolves_inside(root, &file) {
            issues.push(
                rel,
                format!("context.skills: skills/{skill} points outside the factory folder"),
            );
            continue;
        }
        let too_big = std::fs::metadata(&file).is_ok_and(|m| m.len() > MAX_SKILL);
        if too_big {
            issues.push(&file_rel, format!("is larger than {} KB", MAX_SKILL / 1024));
            continue;
        }
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) => {
                issues.push(&file_rel, format!("can't be read: {e}"));
                continue;
            }
        };
        match read_skill(skill, &text) {
            Ok(read) => skills.push(read),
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
    std::fs::read_to_string(&path).unwrap_or_else(|e| {
        issues.push(&prompt_rel, format!("can't be read: {e}"));
        String::new()
    })
}

/// The channels a `channels.toml` text holds, checked as loading checks
/// them against `bots` (`#all` included); every problem otherwise.
pub(super) fn read_channels(
    text: &str,
    bots: &BTreeMap<Slug, Bot>,
) -> Result<Vec<ChannelToml>, Vec<Issue>> {
    let mut issues = Issues::default();
    let file: ChannelsToml = parse("channels.toml", text, &mut issues).unwrap_or_default();
    let channels = check_channels(file, bots, &mut issues);
    if issues.0.is_empty() {
        Ok(channels)
    } else {
        Err(issues.0)
    }
}

fn check_channels(
    file: ChannelsToml,
    bots: &BTreeMap<Slug, Bot>,
    issues: &mut Issues,
) -> Vec<ChannelToml> {
    let mut seen = BTreeSet::new();
    let mut channels = Vec::new();
    for ch in file.channels {
        if !seen.insert(ch.name.clone()) {
            issues.push(
                "channels.toml",
                format!("channel `{}` is defined twice", ch.name),
            );
            continue;
        }
        for m in &ch.members {
            if !bots.contains_key(m) {
                issues.push(
                    "channels.toml",
                    format!("#{}: member `{m}` isn't a bot in bots/", ch.name),
                );
            }
        }
        if let Some(d) = &ch.default_bot {
            if !bots.contains_key(d) {
                issues.push(
                    "channels.toml",
                    format!("#{}: default_bot `{d}` isn't a bot in bots/", ch.name),
                );
            } else if !ch.members.is_empty() && !ch.members.contains(d) {
                issues.push(
                    "channels.toml",
                    format!("#{}: default_bot `{d}` must be a member", ch.name),
                );
            }
        }
        if let Some(Err(why)) = ch
            .instructions
            .as_deref()
            .map(super::channels::instructions)
        {
            issues.push(
                "channels.toml",
                format!("#{}: its instructions {why}", ch.name),
            );
        }
        channels.push(ch);
    }
    if !seen.iter().any(|n| n.as_str() == "all") {
        let all = Slug::new("all").expect("`all` is a valid slug");
        channels.insert(
            0,
            ChannelToml {
                name: all,
                members: Vec::new(),
                default_bot: None,
                instructions: None,
            },
        );
    }
    channels
}

fn read_toml<T: DeserializeOwned>(
    root: &Path,
    files: Files<'_>,
    rel: &str,
    issues: &mut Issues,
) -> Option<T> {
    let text = files.text(root, rel, issues)?;
    parse(rel, &text, issues)
}

fn parse<T: DeserializeOwned>(rel: &str, text: &str, issues: &mut Issues) -> Option<T> {
    toml::from_str(text)
        .map_err(|e| issues.push(rel, format!("{}{}", e.message(), line_of(text, e.span()))))
        .ok()
}

fn line_of(text: &str, span: Option<std::ops::Range<usize>>) -> String {
    let Some(span) = span else {
        return String::new();
    };
    let line = text[..span.start.min(text.len())].lines().count().max(1);
    format!(" (line {line})")
}

/// A relative path that stays inside its base: no `..`, no root, not empty.
fn is_contained_relative(p: &str) -> bool {
    !p.is_empty()
        && Path::new(p)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// After resolving symlinks, does `path` still live under `root`?
fn resolves_inside(root: &Path, path: &Path) -> bool {
    match (root.canonicalize(), path.canonicalize()) {
        (Ok(root), Ok(path)) => path.starts_with(root),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const FORGE: &str = r#"
[factory]
id = "acme"
name = "ACME"
schema_version = 2

[chat]
default_bot = "product-owner"
"#;

    const PO: &str = r#"
[bot]
id = "product-owner"
name = "Product owner"
# Ignored now (bots get a spark), but a bot.toml that still says one loads.
avatar = "(•_•)"

[context]
knowledge = ["glossary"]
skills = ["grill-me"]

[permissions]
commands = [{ rule = "cargo test …", mode = "always" }]
"#;

    fn factory(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let p = dir.path().join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        dir
    }

    fn messages(dir: &tempfile::TempDir) -> Vec<String> {
        load_factory(dir.path())
            .unwrap_err()
            .into_iter()
            .map(|i| i.to_string())
            .collect()
    }

    #[test]
    fn loads_a_valid_factory() {
        let dir = factory(&[
            ("forge.toml", FORGE),
            ("bots/product-owner/bot.toml", PO),
            (
                "bots/product-owner/system.md",
                "You turn requests into cards.",
            ),
            (
                "skills/grill-me/SKILL.md",
                "---\nname: grill-me\ndescription: Ask hard questions about a plan.\n---\n",
            ),
            ("channels.toml", "[[channel]]\nname = \"incidents\"\n"),
        ]);
        let f = load_factory(dir.path()).unwrap();
        let po = Slug::new("product-owner").unwrap();
        assert_eq!(f.id().as_str(), "acme");
        assert_eq!(f.channels[0].name.as_str(), "all", "#all is always there");
        assert_eq!(
            f.default_bot_for("all"),
            None,
            "chat.default_bot is still checked but answers nothing"
        );
        assert_eq!(f.default_bot_for("@product-owner"), Some(&po));
        assert_eq!(f.default_bot_for("@ghost"), None);
        assert_eq!(f.default_bot_for("incidents"), None);
        assert_eq!(f.rules_for(&po).unwrap().commands.len(), 1);
        assert_eq!(f.bots[&po].system_prompt, "You turn requests into cards.");

        // A rule that doesn't parse never drops out of the set.
        let mut bad = f.clone();
        let perms = &mut bad.bots.get_mut(&po).unwrap().config.permissions;
        perms.commands.push(crate::config::CommandRuleToml {
            rule: "rm -rf x && ls".into(),
            mode: crate::permissions::Mode::Never,
        });
        bad.rules_for(&po).expect_err("a bad never is an error");
        let gone = Slug::new("gone").unwrap();
        assert_eq!(
            f.rules_for(&gone),
            Err(crate::permissions::RuleError::UnknownBot("gone".into())),
            "a bot the factory doesn't have has no rules to drop"
        );
    }

    #[test]
    fn credentials_are_told_by_their_names() {
        for name in [
            "GITHUB_TOKEN",
            "XAI_API_KEY",
            "AWS_ACCESS_KEY_ID",
            "AWS_SESSION_TOKEN",
            "PGPASSWORD",
            "NPM_TOKEN",
            "SSH_AUTH_SOCK",
            "client_secret",
            "OPENAI_APIKEY",
        ] {
            assert!(crate::config::is_credential_name(name), "{name}");
        }
        for name in [
            "PATH",
            "CARGO_HOME",
            "TOKENIZERS_PARALLELISM",
            "KEYCHAIN_PROFILE",
            "RUST_LOG",
        ] {
            assert!(!crate::config::is_credential_name(name), "{name}");
        }
    }

    #[test]
    fn a_model_is_a_name_never_an_option() {
        for bad in [
            "--dangerously-skip-permissions",
            "-p",
            "",
            "son net",
            "a;b",
            "$(x)",
        ] {
            let forge = format!("{FORGE}\n[defaults]\nmodel = {bad:?}\n");
            let dir = factory(&[("forge.toml", &forge)]);
            let msgs = messages(&dir).join("\n");
            assert!(msgs.contains("isn't a model name"), "{bad}: {msgs}");
        }
        for good in ["sonnet", "opus", "claude-sonnet-5-5", "claude-opus-5-5[1m]"] {
            let forge = format!("{FORGE}\n[defaults]\nmodel = {good:?}\n");
            let dir = factory(&[("forge.toml", &forge)]);
            assert!(!messages(&dir).join("\n").contains("model"), "{good}");
        }
    }

    #[test]
    fn a_provider_is_no_setting_any_more() {
        let forge = format!("{FORGE}\n[defaults]\nprovider = \"openrouter\"\n");
        let dir = factory(&[("forge.toml", &forge)]);
        let msgs = messages(&dir).join("\n");
        assert!(msgs.contains("provider"), "{msgs}");
    }

    #[test]
    fn missing_forge_toml_says_what_it_expected() {
        let dir = factory(&[]);
        assert_eq!(
            messages(&dir),
            vec!["forge.toml: is missing; is this a factory folder?"]
        );
    }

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
    #[test]
    fn the_forge_dev_factory_loads_with_its_skills() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../forge-dev");
        let f = load_factory(&root).unwrap_or_else(|issues| panic!("{issues:?}"));
        let reviewer = &f.bots[&Slug::new("reviewer").unwrap()];
        let ids: Vec<&str> = reviewer.skills.iter().map(|s| s.id.as_str()).collect();
        assert!(
            ids.contains(&"thermo-nuclear-code-quality-review"),
            "{ids:?}"
        );
        assert!(reviewer.skills.iter().all(|s| !s.description.is_empty()));
        let developer = &f.bots[&Slug::new("developer").unwrap()];
        let rust = developer
            .skills
            .iter()
            .find(|s| s.id.as_str() == "rust-best-practices")
            .unwrap();
        assert!(
            rust.description
                .starts_with("Guide for writing idiomatic Rust code"),
            "{}",
            rust.description
        );
    }

    #[test]
    fn reports_every_problem_at_once() {
        let dir = factory(&[
            (
                "forge.toml",
                &FORGE.replace("schema_version = 2", "schema_version = 2\ncolour = 1"),
            ),
            (
                "bots/qa/bot.toml",
                r#"
[bot]
id = "tester"
name = "QA"
[context]
system_prompt = "../../secrets.md"
knowledge = ["everything"]
skills = ["playwright"]
[permissions]
env = ["CARGO_HOME", "GITHUB_TOKEN"]
commands = [{ rule = "npm test && rm -rf x", mode = "always" }]
"#,
            ),
            ("bots/dev/bot.toml", "[bot]\nid = \"dev\"\nname = \"Dev\"\n"),
            ("bots/you/bot.toml", "[bot]\nid = \"you\"\nname = \"You\"\n"),
            ("bots/all/bot.toml", "[bot]\nid = \"all\"\nname = \"All\"\n"),
            (
                "channels.toml",
                "[[channel]]\nname = \"all\"\ndefault_bot = \"ghost\"\n[[channel]]\nname = \"all\"\n",
            ),
        ]);
        let msgs = messages(&dir).join("\n");
        for expected in [
            "forge.toml: unknown field `colour`",
            "bots/qa/bot.toml: bot.id `tester` must match its folder name `qa`",
            "bots/qa/bot.toml: permissions.commands[0]: rule `npm test && rm -rf x` must be one command",
            "bots/qa/bot.toml: permissions.env: `GITHUB_TOKEN` looks like a credential",
            "bots/qa/bot.toml: context.knowledge: `everything` isn't one of glossary, adr, briefs",
            "bots/qa/bot.toml: context.skills: `playwright` has no skills/playwright/SKILL.md",
            "bots/qa/bot.toml: context.system_prompt must be a path inside the bot's folder",
            "bots/dev/system.md: is missing",
            "bots/you/bot.toml: bot.id `you` is kept for you, the person",
            "bots/all/bot.toml: bot.id `all` is kept for @all",
            "channels.toml: #all: default_bot `ghost` isn't a bot in bots/",
            "channels.toml: channel `all` is defined twice",
        ] {
            assert!(msgs.contains(expected), "missing {expected:?} in:\n{msgs}");
        }
    }

    #[test]
    fn guarded_files_are_read_only_from_the_verified_versions() {
        let dir = factory(&[
            ("forge.toml", FORGE),
            ("bots/product-owner/bot.toml", PO),
            ("bots/product-owner/system.md", "x"),
            (
                "skills/grill-me/SKILL.md",
                "---\nname: grill-me\ndescription: Ask hard questions about a plan.\n---\n",
            ),
            (
                "bots/intruder/bot.toml",
                "[bot]\nid = \"intruder\"\nname = \"Intruder\"\n",
            ),
            ("bots/intruder/system.md", "x"),
            ("policies/new.toml", "commands = []\n"),
        ]);
        let older_po = PO.replace("mode = \"always\"", "mode = \"ask\"");
        let verified: Verified = [
            ("forge.toml", FORGE.to_string()),
            ("bots/product-owner/bot.toml", older_po),
            (
                "policies/deleted.toml",
                "commands = [{ rule = \"rm …\", mode = \"never\" }]\n".to_string(),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.into_bytes()))
        .collect();
        let f = load_factory_with(dir.path(), &verified).unwrap();
        assert_eq!(
            f.bots.keys().map(Slug::as_str).collect::<Vec<_>>(),
            ["product-owner"],
            "a bot.toml not verified isn't a bot"
        );
        let po = &f.bots["product-owner"];
        assert_eq!(
            po.config.permissions.commands[0].mode,
            Mode::Ask,
            "the verified text"
        );
        assert_eq!(
            f.policies.keys().map(String::as_str).collect::<Vec<_>>(),
            ["deleted"],
            "a verified policy applies even when deleted; one not verified doesn't"
        );

        let without_forge_toml = Verified::new();
        let issues = load_factory_with(dir.path(), &without_forge_toml).unwrap_err();
        assert_eq!(issues[0].file, "forge.toml", "on disk isn't enough");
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

    #[test]
    fn default_bot_must_exist() {
        let dir = factory(&[("forge.toml", FORGE)]);
        assert_eq!(
            messages(&dir),
            vec!["forge.toml: chat.default_bot `product-owner` isn't a bot in bots/"]
        );
    }

    #[test]
    fn newer_schema_asks_for_an_upgrade() {
        let dir = factory(&[(
            "forge.toml",
            &FORGE.replace("schema_version = 2", "schema_version = 3"),
        )]);
        assert!(messages(&dir)[0].contains("newer than this Forge understands"));
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_cant_escape_the_factory() {
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("system.md"), "stolen").unwrap();
        let dir = factory(&[
            (
                "forge.toml",
                &FORGE.replace("[chat]\ndefault_bot = \"product-owner\"", ""),
            ),
            ("bots/qa/bot.toml", "[bot]\nid = \"qa\"\nname = \"QA\"\n"),
        ]);
        std::os::unix::fs::symlink(
            outside.path().join("system.md"),
            dir.path().join("bots/qa/system.md"),
        )
        .unwrap();
        assert_eq!(
            messages(&dir),
            vec!["bots/qa/system.md: points outside the bot's folder"]
        );
    }

    #[test]
    fn policies_cap_the_bots_they_name() {
        let dir = factory(&[
            ("forge.toml", FORGE),
            ("bots/product-owner/bot.toml", PO),
            ("bots/product-owner/system.md", "Cards."),
            (
                "skills/grill-me/SKILL.md",
                "---\nname: grill-me\ndescription: Ask hard questions about a plan.\n---\n",
            ),
            (
                "bots/qa/bot.toml",
                "[bot]\nid = \"qa\"\nname = \"QA\"\n[permissions.board]\ncreate_card = \"always\"\n",
            ),
            ("bots/qa/system.md", "Test."),
            (
                "policies/safety.toml",
                r#"description = "No force pushes"
commands = [{ rule = "git push --force …", mode = "never" }]
files = { delete = "ask" }
board = { comment = "never" }
"#,
            ),
            (
                "policies/qa-only.TOML",
                "bots = [\"qa\"]\ncommands = [{ rule = \"curl …\", mode = \"ask\" }]\n",
            ),
        ]);
        let f = load_factory(dir.path()).unwrap();
        assert_eq!(f.policies.len(), 2);
        let qa = f.rules_for(&Slug::new("qa").unwrap()).unwrap();
        let po = f.rules_for(&Slug::new("product-owner").unwrap()).unwrap();
        assert!(f.policies.contains_key("qa-only"));
        let from_policy = |set: &crate::permissions::RuleSet| {
            set.commands
                .iter()
                .filter(|r| r.source == RuleSource::FactoryPolicy)
                .map(|r| r.text.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(from_policy(&qa), ["curl …", "git push --force …"]);
        assert_eq!(from_policy(&po), ["git push --force …"]);
        assert_eq!(
            po.decide_file(crate::run::FileOp::Delete).verdict,
            crate::permissions::Verdict::Ask
        );
        let board = |set: &crate::permissions::RuleSet| {
            crate::board::BoardAction::ALL
                .iter()
                .map(|a| set.decide_board(*a).verdict.as_str())
                .collect::<Vec<_>>()
        };
        // create_card, comment: the policy's `never` wins over everything;
        // what nothing covers is asked about.
        assert_eq!(board(&qa), ["allow", "deny"]);
        assert_eq!(board(&po), ["ask", "deny"]);
    }

    #[test]
    fn policies_can_only_cap() {
        let dir = factory(&[
            ("forge.toml", FORGE),
            ("bots/product-owner/bot.toml", PO),
            ("bots/product-owner/system.md", "Cards."),
            (
                "skills/grill-me/SKILL.md",
                "---\nname: grill-me\ndescription: Ask hard questions about a plan.\n---\n",
            ),
            (
                "policies/loose.toml",
                r#"bots = ["ghost"]
commands = [
  { rule = "cargo …", mode = "always" },
  { rule = "a && b", mode = "never" },
]
files = { write = "always" }
board = { create_card = "always" }
"#,
            ),
            ("policies/typo.toml", "comands = []\n"),
        ]);
        let found = messages(&dir);
        assert_eq!(
            found[..5],
            [
                "policies/loose.toml: commands[0]: a policy can only cap: use `ask` or `never`",
                "policies/loose.toml: commands[1]: rule `a && b` must be one command, without operators or redirects",
                "policies/loose.toml: files.write: a policy can only cap: use `ask` or `never`",
                "policies/loose.toml: board.create_card: a policy can only cap: use `ask` or `never`",
                "policies/loose.toml: bots: `ghost` isn't a bot in bots/",
            ]
        );
        assert!(
            found[5].starts_with("policies/typo.toml: unknown field `comands`"),
            "{found:?}"
        );
        assert_eq!(found.len(), 6);
    }
}
