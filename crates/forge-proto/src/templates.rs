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
