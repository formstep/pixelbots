//! Reading a factory folder and checking it, collecting every problem.
//!
//! Every path must stay inside the factory root after symlinks are resolved;
//! a file that points elsewhere is an issue, never followed.

pub(super) mod automations;
mod bots;
pub(super) mod mcp;
mod templates;
pub(super) mod workflows;

use super::guarded::{MAX_GUARDED, is_guarded};
use super::read::read_text;
use super::schema::{ChannelToml, ChannelsToml, ForgeToml, PolicyToml};
use super::{ALL_CHANNEL, Bot, Factory, Issue, McpServer, SCHEMA_VERSION, parse_duration};
use crate::ids::Slug;
use crate::permissions::{CommandRule, Mode, RuleSource};
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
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
pub(super) enum Files<'a> {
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

    /// The names of the `.toml` files to load in the guarded folder `top`
    /// (`policies`: `caps.toml`), sorted.
    fn tomls_in(self, root: &Path, top: &str) -> Vec<String> {
        let mut names: Vec<String> = match self {
            // Every one is guarded: the ones in force are the verified
            // ones, even if deleted from disk since.
            Self::Trusted(verified) => verified
                .keys()
                .filter_map(|path| path.strip_prefix(top)?.strip_prefix('/'))
                .map(String::from)
                .collect(),
            Self::Disk => std::fs::read_dir(root.join(top))
                .map(|entries| {
                    entries
                        .filter_map(Result::ok)
                        .map(|e| e.file_name().to_string_lossy().into_owned())
                        .collect()
                })
                .unwrap_or_default(),
        };
        names.retain(|n| !n.starts_with('.') && !n.contains('/') && is_toml(n));
        names.sort();
        names
    }

    /// The text of `rel`; `None` if it isn't there or can't be read (an
    /// issue, recorded).
    pub(super) fn text(self, root: &Path, rel: &str, issues: &mut Issues) -> Option<String> {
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
        match read_text(&path, MAX_GUARDED) {
            Ok(text) => Some(text),
            Err(e) => {
                issues.push(rel, e.to_string());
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

    let templates = templates::load(root, files, &mut issues);
    templates::check_skills(root, &templates, &mut issues);
    let bots = bots::load(root, files, &templates, &mut issues);
    let mut channel_files = vec![(
        None,
        read_toml(root, files, "channels.toml", &mut issues).unwrap_or_default(),
    )];
    for template in &templates {
        let rel = format!("{}channels.toml", crate::template::top(Some(template)));
        if let Some(file) = read_toml::<ChannelsToml>(root, files, &rel, &mut issues) {
            channel_files.push((Some(template.clone()), file));
        }
    }
    let channels = check_channels(channel_files, &bots, &mut issues);
    let mcp = mcp::load(root, files, &mut issues);
    mcp::check_bots_rules(&bots, &mcp, &mut issues);
    let policies = load_policies(root, files, &bots, &mcp, &mut issues);
    let workflows = workflows::load(root, files, &bots, &mut issues);
    let automations = automations::load(
        root,
        files,
        &templates,
        &bots,
        &channels,
        &workflows,
        &mut issues,
    );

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
            mcp,
            automations,
            workflows,
        }),
        _ => Err(issues.0),
    }
}

#[derive(Default)]
pub(super) struct Issues(Vec<Issue>);

impl Issues {
    pub(super) fn push(&mut self, file: impl Into<String>, message: impl Into<String>) {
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
pub(super) fn check_model(rel: &str, key: &str, model: &str, issues: &mut Issues) {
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
    servers: &BTreeMap<Slug, McpServer>,
    issues: &mut Issues,
) -> BTreeMap<String, PolicyToml> {
    let mut policies = BTreeMap::new();
    for name in files.tomls_in(root, "policies") {
        let rel = format!("policies/{name}");
        let Some(policy) = read_toml::<PolicyToml>(root, files, &rel, issues) else {
            continue;
        };
        let before = issues.0.len();
        check_policy(&rel, &policy, bots, issues);
        mcp::check_rules(&rel, "mcp", &policy.mcp, servers, issues);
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
    for (n, r) in policy.mcp.iter().enumerate() {
        if r.mode == Mode::Always {
            issues.push(rel, format!("mcp[{n}]: {ONLY_CAPS}"));
        }
    }
    for bot in &policy.bots {
        if !bots.contains_key(bot) {
            issues.push(rel, format!("bots: `{bot}` isn't a bot in bots/"));
        }
    }
}

/// The channels a `channels.toml` text holds, checked as loading checks
/// them against `bots` (`#all` included); every problem otherwise.
pub(super) fn read_channels(
    text: &str,
    bots: &BTreeMap<Slug, Bot>,
) -> Result<Vec<ChannelToml>, Vec<Issue>> {
    let mut issues = Issues::default();
    let file: ChannelsToml = parse("channels.toml", text, &mut issues).unwrap_or_default();
    let channels = check_channels(vec![(None, file)], bots, &mut issues);
    if issues.0.is_empty() {
        Ok(channels)
    } else {
        Err(issues.0)
    }
}

/// The channels of `files`, each a `channels.toml` by the installed
/// template it's of: the factory's first, then each template's. A channel
/// a later file names again is refused there (ADR 21), as is a template's
/// `#all`, which is the factory's.
fn check_channels(
    files: Vec<(Option<Slug>, ChannelsToml)>,
    bots: &BTreeMap<Slug, Bot>,
    issues: &mut Issues,
) -> Vec<ChannelToml> {
    let mut seen = BTreeMap::<Slug, String>::new();
    let mut channels = Vec::new();
    for (template, file) in files {
        for ch in file.channels {
            let ch = ChannelToml {
                template: template.clone(),
                ..ch
            };
            let rel = ch.file();
            let rel = rel.as_str();
            if template.is_some() && ch.name.as_str() == ALL_CHANNEL {
                issues.push(
                    rel,
                    "#all is the factory's: a template's channels are its own",
                );
                continue;
            }
            if let Some(first) = seen.get(&ch.name) {
                let said = if first == rel {
                    format!("channel `{}` is defined twice", ch.name)
                } else {
                    format!("channel `{}` is also in {first}: rename this one", ch.name)
                };
                issues.push(rel, said);
                continue;
            }
            seen.insert(ch.name.clone(), rel.to_string());
            check_channel(rel, &ch, bots, issues);
            channels.push(ch);
        }
    }
    if !seen.keys().any(|n| n.as_str() == ALL_CHANNEL) {
        let all = Slug::new(ALL_CHANNEL).expect("`all` is a valid slug");
        channels.insert(
            0,
            ChannelToml {
                name: all,
                members: Vec::new(),
                default_bot: None,
                instructions: None,
                template: None,
            },
        );
    }
    channels
}

/// One channel's problems, as `rel` defines it.
fn check_channel(rel: &str, ch: &ChannelToml, bots: &BTreeMap<Slug, Bot>, issues: &mut Issues) {
    if ch.name.as_str() == ALL_CHANNEL && !ch.members.is_empty() {
        issues.push(
            rel,
            "#all is every bot's: it lists no members; make a channel of its own for fewer",
        );
    }
    for m in &ch.members {
        if !bots.contains_key(m) {
            issues.push(
                rel,
                format!("#{}: member `{m}` isn't a bot in bots/", ch.name),
            );
        }
    }
    if let Some(d) = &ch.default_bot {
        if !bots.contains_key(d) {
            issues.push(
                rel,
                format!("#{}: default_bot `{d}` isn't a bot in bots/", ch.name),
            );
        } else if !ch.members.is_empty() && !ch.members.contains(d) {
            issues.push(
                rel,
                format!("#{}: default_bot `{d}` must be a member", ch.name),
            );
        }
    }
    if let Some(Err(why)) = ch
        .instructions
        .as_deref()
        .map(super::channels::instructions)
    {
        issues.push(rel, format!("#{}: its instructions {why}", ch.name));
    }
}

pub(super) fn read_toml<T: DeserializeOwned>(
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
pub(super) fn is_contained_relative(p: &str) -> bool {
    !p.is_empty()
        && Path::new(p)
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// The folders in `dir` that aren't hidden, sorted.
fn folders(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() || t.is_symlink()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

/// After resolving symlinks, does `path` still live under `root`?
pub(super) fn resolves_inside(root: &Path, path: &Path) -> bool {
    match (root.canonicalize(), path.canonicalize()) {
        (Ok(root), Ok(path)) => path.starts_with(root),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    pub(super) const FORGE: &str = r#"
[factory]
id = "acme"
name = "ACME"
schema_version = 2

[chat]
default_bot = "product-owner"
"#;

    pub(super) const PO: &str = r#"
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

    pub(super) fn factory(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let p = dir.path().join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        dir
    }

    pub(super) fn messages(dir: &tempfile::TempDir) -> Vec<String> {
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
    fn a_secret_is_granted_once_to_commands_and_never_from_your_shell() {
        let bot = |perms: &str| {
            let toml = format!("[bot]\nid = \"qa\"\nname = \"QA\"\n[permissions]\n{perms}\n");
            let dir = factory(&[
                ("forge.toml", FORGE),
                (
                    "bots/product-owner/bot.toml",
                    "[bot]\nid = \"product-owner\"\nname = \"PO\"\n",
                ),
                ("bots/product-owner/system.md", "PO."),
                ("bots/qa/bot.toml", &toml),
                ("bots/qa/system.md", "QA."),
            ]);
            let found = load_factory(dir.path());
            found.err().map(|issues| {
                issues
                    .into_iter()
                    .map(|i| i.to_string())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
        };
        assert_eq!(
            bot(
                r#"secrets = [{ name = "STRIPE_TEST_KEY", commands = ["npm test", "npx playwright test …"] }]"#
            ),
            None
        );
        for (perms, expected) in [
            (
                r#"secrets = [{ name = "K", commands = ["npm test"] }, { name = "K", commands = ["ls"] }]"#,
                "permissions.secrets: `K` is granted twice",
            ),
            (
                r#"secrets = [{ name = "K", commands = [] }]"#,
                "permissions.secrets[0]: `K` is granted to no command",
            ),
            (
                r#"secrets = [{ name = "K", commands = ["npm test && env"] }]"#,
                "permissions.secrets[0]: rule `npm test && env` must be one command",
            ),
            (
                r#"secrets = [{ name = "K", commands = ["npm test", "forge browser goto …"] }]"#,
                "permissions.secrets[0]: `forge browser goto …` is Forge's own command",
            ),
            (
                r#"secrets = [{ name = "K", commands = ["/opt/bin/forged …"] }]"#,
                "permissions.secrets[0]: `/opt/bin/forged …` is Forge's own command",
            ),
            (
                "env = [\"DATABASE_URL\"]\nsecrets = [{ name = \"DATABASE_URL\", commands = [\"npm test\"] }]",
                "permissions.secrets: `DATABASE_URL` is also in permissions.env",
            ),
            (
                r#"secrets = [{ name = "stripe", commands = ["npm test"] }]"#,
                "`stripe` isn't a secret name",
            ),
            (
                r#"secrets = [{ name = "GIT_SSH_COMMAND", commands = ["git push"] }]"#,
                "one of git's own settings",
            ),
            (
                r#"secrets = [{ name = "K", commands = ["npm test"], env = "x" }]"#,
                "unknown field `env`",
            ),
        ] {
            let found = bot(perms).unwrap_or_default();
            assert!(found.contains(expected), "{perms}: {found}");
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
                "[bot]\nid = \"qa\"\nname = \"QA\"\n[permissions]\n\
                 mcp = [{ server = \"github\", mode = \"always\" }]\n\
                 [permissions.board]\ncreate_card = \"always\"\n",
            ),
            ("bots/qa/system.md", "Test."),
            (
                "mcp/servers.toml",
                "[[server]]\nid = \"github\"\ncommand = [\"gh-mcp\"]\n",
            ),
            (
                "policies/safety.toml",
                r#"description = "No force pushes"
commands = [{ rule = "git push --force …", mode = "never" }]
files = { delete = "ask" }
board = { comment = "never" }
mcp = [{ server = "github", tools = ["merge_pull_request"], mode = "never" }]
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
            po.decide(crate::permissions::Action::File(crate::run::FileOp::Delete))
                .verdict,
            crate::permissions::Verdict::Ask
        );
        let board = |set: &crate::permissions::RuleSet| {
            crate::board::BoardAction::ALL
                .iter()
                .map(|a| {
                    set.decide(crate::permissions::Action::Board(*a))
                        .verdict
                        .as_str()
                })
                .collect::<Vec<_>>()
        };
        // create_card, comment, ready_card, propose_brief,
        // propose_glossary_term, propose_adr: the policy's `never` wins over
        // everything; what nothing covers is asked about, but a card in
        // Ready, a brief, a term or a decision with no rule is never made
        // (ADR 15, ADR 19, ADR 24).
        assert_eq!(
            board(&qa),
            ["allow", "deny", "deny", "deny", "deny", "deny"]
        );
        assert_eq!(board(&po), ["ask", "deny", "deny", "deny", "deny", "deny"]);
        let tool = |set: &crate::permissions::RuleSet, tool| {
            set.decide_tool("github", tool).verdict.as_str()
        };
        assert_eq!(tool(&qa, "get_pull_request"), "allow");
        assert_eq!(
            tool(&qa, "merge_pull_request"),
            "deny",
            "the policy's never"
        );
        assert_eq!(tool(&po, "get_pull_request"), "ask");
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
