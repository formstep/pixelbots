//! `template.*`: templates (spec §13.2, ADR 21), previewed and installed
//! by you. Yours alone: a bot's session can't call them.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// `template.preview`: a template's commit, read and checked as installing
/// it would be; nothing is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplatePreviewParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// The repository: `https://…`, or one on this Mac (`file://…` or a
    /// path).
    pub url: String,
    /// The template's folder in it; its top if empty.
    #[serde(default)]
    pub folder: String,
    /// A branch, tag or commit; the repository's default branch if none.
    #[serde(default)]
    pub at: Option<String>,
    /// Its bots' `bot.toml`s as you narrowed them, by bot id: only their
    /// `[permissions]` may differ, and only to let a bot do less.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub narrowed: BTreeMap<String, String>,
}

/// What installing a template would write, all of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplatePreview {
    /// Its name: its folder under `templates/`.
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub url: String,
    pub folder: String,
    /// The commit read, which installing takes.
    pub commit: String,
    /// All its files' hashes in one, as the template has them (a bot you
    /// narrowed included), which installing takes back.
    pub digest: String,
    pub bots: Vec<TemplateBot>,
    pub channels: Vec<String>,
    pub skills: Vec<String>,
    /// Its automations: each starts switched off.
    pub automations: Vec<String>,
    /// The MCP servers its bots use.
    pub mcp: Vec<TemplateMcp>,
    /// Every file, in full: text from outside, not Forge's.
    pub files: Vec<TemplateFile>,
    /// Why it can't be installed as it is; empty if it can.
    pub refused: Vec<String>,
}

/// One of a template's bots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateBot {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Its `[permissions]`, as they'd be in its `bot.toml`; the factory's
    /// policies can only narrow them.
    pub permissions: String,
    /// The template's own `[permissions]`, if you narrowed them: then
    /// `permissions` are yours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub narrowed_from: Option<String>,
    /// Your grants on this Mac for a bot of its id (one the factory had
    /// once), which it would have too.
    #[serde(default)]
    pub grants: Vec<String>,
}

/// An MCP server a template's bots use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateMcp {
    pub server: String,
    /// Whether the factory has a server of that name; if not, `/connect`
    /// one.
    pub in_factory: bool,
}

/// One of a template's files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateFile {
    /// Its path in the template.
    pub path: String,
    pub text: String,
}

/// `template.install`: install the commit you previewed, if its files are
/// still the ones you saw.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateInstallParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub url: String,
    #[serde(default)]
    pub folder: String,
    /// The preview's commit.
    pub commit: String,
    /// The preview's digest.
    pub digest: String,
    /// The preview's narrowed `bot.toml`s, checked again.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub narrowed: BTreeMap<String, String>,
}

/// What `template.install` wrote, for you to commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateInstalled {
    pub name: String,
    pub commit: String,
    /// The factory's files written, by path.
    pub files: Vec<String>,
    /// Its automations, switched off on this Mac.
    pub switched_off: Vec<String>,
    /// Its bots that have a setup, which waits for you (ADR 23).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setups: Vec<String>,
}

/// `template.update`: an installed template brought to a newer commit.
///
/// A newer commit of its repository (ADR 26). Without `commit` it's shown
/// and nothing is written; with the commit and digest it showed, it's
/// applied as shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateUpdateParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// The template, by its name in `forge.lock`.
    pub name: String,
    /// A branch, tag or commit of its repository; its default branch if
    /// none. Not with `commit`.
    #[serde(default)]
    pub at: Option<String>,
    /// Files you and the template both changed whose template's text you
    /// take, by path in the template; every other keeps yours.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub take: Vec<String>,
    /// To apply: the commit the preview read, in full.
    #[serde(default)]
    pub commit: Option<String>,
    /// To apply: the preview's digest.
    #[serde(default)]
    pub digest: Option<String>,
}

/// What updating a template does, or did once `applied`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateUpdate {
    pub name: String,
    pub url: String,
    pub folder: String,
    /// The commit installed until now, as `forge.lock` pins it.
    pub from: String,
    /// The commit read, which applying takes.
    pub to: String,
    /// What was shown in one hash, which applying takes back.
    pub digest: String,
    /// Each file one of you changed; the others stay as they are.
    pub files: Vec<TemplateChange>,
    /// Its bots whose `[permissions]` the update changes.
    pub bots: Vec<TemplateBotChange>,
    /// Its automations the update adds or changes, or whose bot's
    /// `bot.toml` or `system.md` it changes: switched off on this Mac.
    pub switched_off: Vec<String>,
    /// Bots it adds that have a setup, which waits for you (ADR 23).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setups: Vec<String>,
    /// Why the texts at `from` aren't shown, if they can't be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_unread: Option<String>,
    /// Why it can't be applied as it is; empty if it can.
    pub refused: Vec<String>,
    /// Whether it was applied; if so, the factory's files written and
    /// removed, for you to commit.
    pub applied: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub written: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
}

/// A file of a template that you, the template or both changed, with its
/// texts: each `None` where that side has no such file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateChange {
    /// Its path in the template.
    pub path: String,
    pub by: ChangedBy,
    /// Whether the update takes the template's (writes it, or removes the
    /// file it removed); if not, yours stays.
    pub taken: bool,
    /// At the commit installed until now; only for a file both changed,
    /// and only if it could be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yours: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theirs: Option<String>,
}

/// Who changed a file since the template was installed or last updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangedBy {
    /// The template: its file is taken.
    Theirs,
    /// You: yours stays.
    Yours,
    /// Both, differently: yours stays unless you take the template's.
    Both,
}

/// A bot whose `[permissions]` an update changes, before and after, as
/// they'd be in its `bot.toml`; empty for a bot that isn't there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateBotChange {
    pub id: String,
    pub before: String,
    pub after: String,
}

/// `starter.suggest`: the built-in `starter` template's bots, ticked or not.
///
/// Ticked by what Forge read in your project's folder and what you said
/// (spec §13.1, ADR 22). Nothing is read unless `read`, which you OK first.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StarterSuggestParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// Read your project's folder: you said yes.
    #[serde(default)]
    pub read: bool,
    /// The folder you're in: your project's, if the factory has no project
    /// linked.
    #[serde(default)]
    pub folder: Option<String>,
    /// What you said the bots should help with.
    #[serde(default)]
    pub answer: String,
    /// `bot.toml`s you narrowed, by bot id, to check.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub narrowed: BTreeMap<String, String>,
}

/// What `starter.suggest` found and suggests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StarterSuggestions {
    /// The folder Forge reads if you say yes: the factory's project's, or
    /// the one you're in. Said as Forge says a path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// What Forge read in the folder, said in Forge's words: "a Rust
    /// project in api/ with cargo test, and CI on GitHub Actions".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
    /// Why it read nothing, though you said yes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread: Option<String>,
    pub bots: Vec<StarterBot>,
}

/// A starter bot, as first launch suggests it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StarterBot {
    pub id: String,
    pub name: String,
    pub job: String,
    /// Its main permissions in words, as you narrowed them if you did.
    pub permissions: String,
    /// Its `bot.toml`, the starter's, to narrow.
    pub bot_toml: String,
    pub ticked: bool,
    /// Why it starts unticked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// Why your narrowing of it isn't taken, if it isn't.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub refused: Vec<String>,
}

/// `starter.add`: write bots of the built-in `starter` template into the
/// factory as its own (spec §13.1, ADR 22).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StarterAddParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// The starter's bots to add, by id.
    pub bots: Vec<String>,
    /// A `bot.toml` you narrowed, by bot id: taken only if it narrows the
    /// starter's (as `template.preview` takes one).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub narrowed: BTreeMap<String, String>,
}

/// What `starter.add` wrote, for you to commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StarterAdded {
    pub bots: Vec<String>,
    /// The factory's files written, by path.
    pub files: Vec<String>,
    /// The bots added that have a setup, which waits for you (ADR 23).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setups: Vec<String>,
}

/// `template.list`: the templates installed in the factory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateListParams {
    #[serde(default)]
    pub factory: Option<String>,
}

/// One installed template, as `forge.lock` pins it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateInfo {
    pub name: String,
    pub url: String,
    pub folder: String,
    pub commit: String,
    pub files: u32,
}
