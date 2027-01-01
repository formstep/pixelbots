//! Reading a factory folder and checking it, collecting every problem.
//!
//! Every path must stay inside the factory root after symlinks are resolved;
//! a file that points elsewhere is an issue, never followed.

mod bots;
pub(super) mod mcp;
mod policies;
pub(super) mod routines;
mod templates;
pub(super) mod workflows;

use super::guarded::{MAX_GUARDED, is_guarded};
use super::read::read_text;
use super::schema::ForgeToml;
use super::{Factory, Issue, LEAD, SCHEMA_VERSION, parse_duration, team};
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
    issues.0.extend(super::left_boards(root, None));
    issues.0.extend(super::left_channels(root, None));
    let mcp = mcp::load(root, files, &mut issues);
    mcp::check_bots_rules(&bots, &mcp, &mut issues);
    let policies = policies::load(root, files, &bots, &mcp, &mut issues);
    let workflows = workflows::load(root, files, &bots, &mut issues);
    let routines = routines::load(
        root,
        files,
        &templates,
        &routines::Named {
            bots: &bots,
            workflows: &workflows,
        },
        &mut issues,
    );

    let lead = forge.as_ref().map(|forge| team::lead(forge, &bots));
    match (forge, lead) {
        (Some(forge), Some(Ok(lead))) if issues.0.is_empty() => Ok(Factory {
            root: root.to_path_buf(),
            forge,
            lead,
            templates,
            bots,
            policies,
            mcp,
            routines,
            workflows,
        }),
        (Some(forge), Some(Err(why))) => {
            // A bot `lead` that has problems is there: they're said already.
            let has_one = |i: &Issue| Path::new(&i.file).starts_with(format!("bots/{LEAD}"));
            if forge.chat.default_bot.is_some() || !issues.0.iter().any(has_one) {
                issues.push("forge.toml", why);
            }
            Err(issues.0)
        }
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
                "schema_version {version} is too old for Pixelbots; set it to {SCHEMA_VERSION}, and `pixelbots factory validate` lists what else has to change"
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

/// A `.toml` file name in any case: macOS file systems ignore case, so a
/// policy named `caps.TOML` must not be skipped.
fn is_toml(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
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

pub(super) fn parse<T: DeserializeOwned>(rel: &str, text: &str, issues: &mut Issues) -> Option<T> {
    toml::from_str(text)
        .map_err(|e| {
            let (said, line) = (e.message(), line_of(text, e.span()));
            issues.push(rel, format!("{said}{line}{}", if_gone(rel, said)));
        })
        .ok()
}

/// What to do about a setting from before bots ran in Claude Code (ADR
/// 0006), a table by its name before schema 3 (ADR 40), or a routine's
/// channel from before projects (ADR 46); nothing for any other problem.
///
/// It names all there is to change, since only the first unknown field of a
/// file is found.
fn if_gone(rel: &str, said: &str) -> &'static str {
    if rel == "forge.toml" && said.starts_with("unknown field `automations`") {
        return "; it's `[routines]` since schema_version 3: rename it, and set schema_version to 3";
    }
    if rel.contains("routines/") && said.starts_with("unknown field `automation`") {
        return "; it's `[routine]` since schema_version 3: rename it";
    }
    if rel.contains("routines/") && said.starts_with("unknown field `channel`") {
        return "; its runs write on the card they're about, else in its project: remove it, and \
                name the project under `[trigger]`";
    }
    let had_them = rel == "forge.toml" || rel.ends_with("/bot.toml");
    let gone = ["unknown field `provider`", "unknown field `temperature`"];
    if had_them && gone.iter().any(|g| said.starts_with(g)) {
        "; bots run in Claude Code now: remove `provider` and `temperature`, and `model` unless it's one of Claude's"
    } else {
        ""
    }
}

fn line_of(text: &str, span: Option<std::ops::Range<usize>>) -> String {
    let Some(span) = span else {
        return String::new();
    };
    let line = text[..span.start.min(text.len())].matches('\n').count() + 1;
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
pub(super) fn folders(dir: &Path) -> Vec<String> {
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

/// Is any part of `rel` in `root` a link, whose real path is another? What
/// can't be told counts as one.
fn is_linked(root: &Path, rel: &str) -> bool {
    match (root.canonicalize(), root.join(rel).canonicalize()) {
        (Ok(root), Ok(path)) => path != root.join(rel),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Effort;
    use crate::ids::Slug;
    use crate::permissions::{Mode, Verdict};
    use std::fs;
    use std::path::PathBuf;

    pub(super) const FORGE: &str = r#"
[factory]
id = "acme"
name = "ACME"
schema_version = 3

[chat]
default_bot = "lead"
"#;

    pub(super) const PO: &str = r#"
[bot]
id = "lead"
name = "Lead"
# Ignored now (bots get a face), but a bot.toml that still says one loads.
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
            ("bots/lead/bot.toml", PO),
            ("bots/lead/system.md", "You turn requests into cards."),
            (
                "skills/grill-me/SKILL.md",
                "---\nname: grill-me\ndescription: Ask hard questions about a plan.\n---\n",
            ),
        ]);
        let f = load_factory(dir.path()).unwrap();
        let po = Slug::new("lead").unwrap();
        assert_eq!(f.id().as_str(), "acme");
        assert_eq!(f.team().lead, &po);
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

    /// As with its rules: a bot the factory doesn't have isn't read as one
    /// that's granted nothing.
    #[test]
    fn a_bot_the_factory_doesnt_have_has_no_secret_grants_to_read() {
        let dir = factory(&[
            ("forge.toml", FORGE),
            ("bots/lead/bot.toml", PO),
            ("bots/lead/system.md", "You turn requests into cards."),
            (
                "skills/grill-me/SKILL.md",
                "---\nname: grill-me\ndescription: Ask hard questions about a plan.\n---\n",
            ),
        ]);
        let f = load_factory(dir.path()).unwrap();
        f.secret_grants(&Slug::new("lead").unwrap())
            .expect("a bot of the factory");
        let gone = f.secret_grants(&Slug::new("gone").unwrap());
        assert!(
            matches!(&gone, Err(crate::permissions::RuleError::UnknownBot(bot)) if bot == "gone"),
            "{:?}",
            gone.err()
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
                    "bots/lead/bot.toml",
                    "[bot]\nid = \"lead\"\nname = \"PO\"\n",
                ),
                ("bots/lead/system.md", "PO."),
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
                "permissions.secrets[0]: `forge browser goto …` is a Pixelbots command",
            ),
            (
                r#"secrets = [{ name = "K", commands = ["pixelbots browser goto …"] }]"#,
                "permissions.secrets[0]: `pixelbots browser goto …` is a Pixelbots command",
            ),
            (
                r#"secrets = [{ name = "K", commands = ["/opt/bin/forged …"] }]"#,
                "permissions.secrets[0]: `/opt/bin/forged …` is a Pixelbots command",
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
    fn an_effort_is_one_of_claude_codes_levels() {
        let defaults = |effort: &str| {
            let forge = format!("{FORGE}\n[defaults]\neffort = {effort:?}\n");
            factory(&[
                ("forge.toml", &forge),
                (
                    "bots/lead/bot.toml",
                    "[bot]\nid = \"lead\"\nname = \"Lead\"\n",
                ),
                ("bots/lead/system.md", "You lead."),
            ])
        };
        for bad in ["", "Medium", "medium ", "highest", "--effort", "-p", "3"] {
            let msgs = messages(&defaults(bad)).join("\n");
            assert!(msgs.contains("unknown variant"), "{bad:?}: {msgs}");
        }
        for good in ["low", "medium", "high", "xhigh", "max"] {
            let dir = defaults(good);
            let effort = load_factory(dir.path()).unwrap().forge.defaults.effort;
            assert_eq!(effort.map(Effort::as_str), Some(good));
        }
    }

    #[test]
    fn a_setting_from_before_claude_code_says_what_to_remove() {
        let what = "bots run in Claude Code now: remove `provider` and `temperature`";
        for gone in ["provider = \"openrouter\"", "temperature = 0.2"] {
            let key = gone.split(' ').next().unwrap();
            let forge = format!("[defaults]\n{gone}\n{FORGE}");
            let bot = format!("[bot]\n{gone}\nid = \"qa\"\nname = \"QA\"\n");
            let dir = factory(&[("forge.toml", &forge), ("bots/qa/bot.toml", &bot)]);
            let msgs = messages(&dir);
            for file in ["forge.toml", "bots/qa/bot.toml"] {
                let head = format!("{file}: unknown field `{key}`");
                let said = msgs.iter().find(|m| m.starts_with(&head));
                let said = said.unwrap_or_else(|| panic!("{head}: {msgs:?}"));
                assert!(said.contains("(line 2)") && said.contains(what), "{said}");
            }
        }
    }

    #[test]
    fn another_unknown_setting_isnt_put_down_to_claude_code() {
        let forge = format!("[defaults]\ncolour = 1\n{FORGE}");
        let policy = "provider = \"x\"\n";
        let dir = factory(&[("forge.toml", &forge), ("policies/caps.toml", policy)]);
        let msgs = messages(&dir).join("\n");
        assert!(msgs.contains("unknown field `colour`"), "{msgs}");
        assert!(msgs.contains("unknown field `provider`"), "{msgs}");
        assert!(!msgs.contains("Claude Code"), "{msgs}");
    }

    #[test]
    fn missing_forge_toml_says_what_it_expected() {
        let dir = factory(&[]);
        assert_eq!(
            messages(&dir),
            vec!["forge.toml: is missing; is this a factory folder?"]
        );
    }

    /// The top of Forge's own repository, and the folder in it that holds
    /// the factory whose bots develop Forge, `forge-dev` by its id.
    fn forges_own() -> (PathBuf, &'static str) {
        (Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."), "forge")
    }

    #[test]
    fn the_forge_dev_factory_loads_with_its_skills() {
        let (repo, folder) = forges_own();
        let root = repo.join(folder);
        let f = load_factory(&root).unwrap_or_else(|issues| panic!("{issues:?}"));
        let reviewer = &f.bots[&Slug::new("code-reviewer").unwrap()];
        let ids: Vec<&str> = reviewer.skills.iter().map(|s| s.id.as_str()).collect();
        assert!(
            ids.contains(&"thermo-nuclear-code-quality-review"),
            "{ids:?}"
        );
        assert!(reviewer.skills.iter().all(|s| !s.description.is_empty()));
        let developer = &f.bots[&Slug::new("backend-developer").unwrap()];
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

    /// Impeccable's launcher downloads a program and runs it, so no bot
    /// that has the skill in its checkout may start it without your answer.
    #[test]
    fn no_forge_dev_bot_runs_impeccables_scripts_without_asking() {
        let (repo, folder) = forges_own();
        let root = repo.join(folder);
        let scripts = format!("{folder}/skills/impeccable/scripts");
        assert!(root.join("skills/impeccable/scripts/impeccable").is_file());
        let f = load_factory(&root).unwrap_or_else(|issues| panic!("{issues:?}"));
        for bot in f.bots.keys() {
            let rules = f.rules_for(bot).unwrap();
            for command in [
                format!("{scripts}/impeccable context"),
                format!("./{scripts}/impeccable context"),
                format!("/Users/you/forge/{scripts}/impeccable detect docs/design"),
                format!("sh {scripts}/impeccable context"),
                format!("bash {scripts}/impeccable context"),
                format!("env IMPECCABLE_HOME=/tmp/x {scripts}/impeccable context"),
                format!("git status && {scripts}/impeccable context"),
                format!("node {scripts}/live-browser.js"),
            ] {
                let line = crate::command::parse(&command).unwrap();
                let verdict = rules.decide_command(&line).verdict;
                assert_eq!(verdict, Verdict::Ask, "{bot}: {command}");
            }
        }
    }

    /// A path that's never merged by itself protects nothing once what it
    /// names has moved, and nothing else would say so.
    #[test]
    fn what_forge_dev_never_merges_by_itself_is_there() {
        let (repo, folder) = forges_own();
        let never = load_factory(&repo.join(folder))
            .unwrap_or_else(|issues| panic!("{issues:?}"))
            .forge
            .auto_merge
            .never_paths;
        let skills = format!("{folder}/skills/**");
        assert!(never.contains(&skills), "{skills} isn't in {never:?}");
        // The others are any project's, such as `.github/**`.
        let ours = |path: &&String| {
            ["crates/", "relay/", "apps/", folder]
                .iter()
                .any(|ours| path.starts_with(ours))
        };
        for path in never.iter().filter(ours) {
            // `trust/**` stands beside `trust.rs`, for when that's split.
            let named = path.strip_suffix("/**").unwrap_or(path);
            let there = [named.to_string(), format!("{named}.rs")];
            assert!(
                there.iter().any(|p| repo.join(p).exists()),
                "{path} names nothing"
            );
        }
    }

    #[test]
    fn reports_every_problem_at_once() {
        let dir = factory(&[
            (
                "forge.toml",
                &FORGE.replace("schema_version = 3", "schema_version = 3\ncolour = 1"),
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
            ("channels.toml", "[[channel]]\nname = \"ops\"\n"),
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
            "channels.toml: isn't read any more",
        ] {
            assert!(msgs.contains(expected), "missing {expected:?} in:\n{msgs}");
        }
    }

    #[test]
    fn guarded_files_are_read_only_from_the_verified_versions() {
        let dir = factory(&[
            ("forge.toml", FORGE),
            ("bots/lead/bot.toml", PO),
            ("bots/lead/system.md", "x"),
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
            ("bots/lead/bot.toml", older_po),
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
            ["lead"],
            "a bot.toml not verified isn't a bot"
        );
        let po = &f.bots["lead"];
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
            vec!["forge.toml: chat.default_bot `lead` isn't a bot in bots/"]
        );
    }

    /// Every factory has a lead (ADR 50), whether nobody was named or there's
    /// no bot at all. One that's there with a problem isn't said to be
    /// missing.
    #[test]
    fn a_factory_nobody_leads_is_refused() {
        let unnamed = &FORGE.replace("[chat]\ndefault_bot = \"lead\"\n", "");
        let bot = |id: &str| format!("[bot]\nid = \"{id}\"\nname = \"{id}\"\n");
        let (qa, lead) = (bot("qa"), bot("lead"));
        let with_qa = [
            ("forge.toml", unnamed.as_str()),
            ("bots/qa/bot.toml", &qa),
            ("bots/qa/system.md", "Test it."),
        ];
        let said = messages(&factory(&with_qa));
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].starts_with("forge.toml: no bot leads this factory")
                && said[0].contains("`default_bot = \"qa\"`"),
            "{said:?}"
        );
        let none = messages(&factory(&with_qa[..1]));
        assert!(none[0].contains("add a bot `lead`"), "{none:?}");

        let mut files = with_qa.to_vec();
        files.push(("bots/lead/bot.toml", &lead));
        let broken = messages(&factory(&files));
        assert_eq!(broken, ["bots/lead/system.md: is missing"]);
        files.push(("bots/lead/system.md", "Lead."));
        let whole = load_factory(factory(&files).path()).expect("it has a lead");
        assert_eq!(whole.team().lead.as_str(), "lead");
    }

    #[test]
    fn newer_schema_asks_for_an_upgrade() {
        let dir = factory(&[(
            "forge.toml",
            &FORGE.replace("schema_version = 3", "schema_version = 4"),
        )]);
        assert!(messages(&dir)[0].contains("newer than this Forge understands"));
    }

    #[test]
    fn older_schema_says_which_to_set() {
        let forge = FORGE.replace("schema_version = 3", "schema_version = 1");
        let dir = factory(&[("forge.toml", &forge)]);
        let said = &messages(&dir)[0];
        assert!(said.contains("set it to 3"), "{said}");
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_cant_escape_the_factory() {
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("system.md"), "stolen").unwrap();
        let dir = factory(&[
            ("forge.toml", FORGE),
            (
                "bots/lead/bot.toml",
                "[bot]\nid = \"lead\"\nname = \"Lead\"\n",
            ),
            ("bots/lead/system.md", "Lead."),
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
}
