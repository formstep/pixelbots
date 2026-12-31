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
    pub skills: Vec<String>,
    /// Its routines: each starts switched off.
    pub routines: Vec<String>,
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
    /// How many memories an earlier bot of its id left, which go as it's
    /// installed.
    #[serde(default)]
    pub memories: u32,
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
    /// Its routines, switched off on this Mac.
    pub switched_off: Vec<String>,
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
    /// Its bots your copy hasn't yet, with what an earlier bot left.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub new_bots: Vec<TemplateNewBot>,
    /// Its routines the update adds or changes, or whose bot's
    /// `bot.toml` or `system.md` it changes: switched off on this Mac.
    pub switched_off: Vec<String>,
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

/// A bot an update brings, and what an earlier one with its id left on this
/// Mac.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TemplateNewBot {
    pub id: String,
    /// The rules kept for that id, which it would have too.
    pub grants: Vec<String>,
    /// How many memories, which go as it's updated.
    pub memories: u32,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{on_the_wire, read, refused};
    use serde_json::json;

    /// An install names the commit and digest you were shown: what is
    /// written is what you saw, and none of it comes from the caller.
    #[test]
    fn a_template_is_installed_as_previewed_and_nothing_else_is_said() {
        let preview: TemplatePreviewParams = read(json!({ "url": "https://x.test/t.git" }));
        assert_eq!(
            preview,
            TemplatePreviewParams {
                factory: None,
                url: "https://x.test/t.git".into(),
                folder: String::new(),
                at: None,
                narrowed: BTreeMap::new(),
            }
        );
        let narrowed: BTreeMap<String, String> =
            [("qa".to_string(), "read-only".to_string())].into();
        on_the_wire(
            &TemplateInstallParams {
                factory: None,
                url: "https://x.test/t.git".into(),
                folder: "web".into(),
                commit: "4f2a91c".into(),
                digest: "sha256:ab".into(),
                narrowed: narrowed.clone(),
            },
            &json!({
                "factory": null, "url": "https://x.test/t.git", "folder": "web",
                "commit": "4f2a91c", "digest": "sha256:ab", "narrowed": { "qa": "read-only" },
            }),
        );
        refused::<TemplateInstallParams>(json!({ "url": "u", "commit": "c" }));
        refused::<TemplateInstallParams>(json!({ "url": "u", "digest": "d" }));
        for extra in ["files", "bots", "permissions", "grants", "force"] {
            let mut install = json!({ "url": "u", "commit": "c", "digest": "d" });
            install[extra] = json!(["x"]);
            refused::<TemplateInstallParams>(install);
            let mut preview = json!({ "url": "u" });
            preview[extra] = json!(["x"]);
            refused::<TemplatePreviewParams>(preview);
        }
        let update: TemplateUpdateParams = read(json!({ "name": "web" }));
        assert_eq!(
            (update.at, update.take, update.commit, update.digest),
            (None, Vec::new(), None, None)
        );
        refused::<TemplateUpdateParams>(json!({ "name": "web", "files": ["x"] }));
        on_the_wire(
            &StarterAddParams {
                factory: None,
                bots: vec!["qa".into()],
                narrowed,
            },
            &json!({ "factory": null, "bots": ["qa"], "narrowed": { "qa": "read-only" } }),
        );
        refused::<StarterAddParams>(json!({ "bots": ["qa"], "bot_toml": "x" }));
        assert_eq!(
            read::<StarterSuggestParams>(json!({})),
            StarterSuggestParams::default()
        );
    }

    #[test]
    fn a_preview_lists_what_it_would_add_and_what_it_refuses() {
        let preview = TemplatePreview {
            name: "web".into(),
            author: "acme".into(),
            version: "1.2.0".into(),
            description: "A web team.".into(),
            url: "https://x.test/t.git".into(),
            folder: "web".into(),
            commit: "4f2a91c".into(),
            digest: "sha256:ab".into(),
            bots: vec![TemplateBot {
                id: "qa".into(),
                name: "QA".into(),
                description: "Tests.".into(),
                permissions: "standard".into(),
                narrowed_from: None,
                grants: vec!["network".into()],
                memories: 3,
            }],
            skills: vec!["testing".into()],
            routines: vec!["nightly".into()],
            mcp: vec![TemplateMcp {
                server: "github".into(),
                in_factory: false,
            }],
            files: vec![TemplateFile {
                path: "bots/qa/bot.toml".into(),
                text: "id = \"qa\"".into(),
            }],
            refused: vec!["hooks/pre-commit".into()],
        };
        on_the_wire(
            &preview,
            &json!({
                "name": "web", "author": "acme", "version": "1.2.0",
                "description": "A web team.", "url": "https://x.test/t.git", "folder": "web",
                "commit": "4f2a91c", "digest": "sha256:ab",
                "bots": [{
                    "id": "qa", "name": "QA", "description": "Tests.",
                    "permissions": "standard", "grants": ["network"], "memories": 3,
                }],
                "skills": ["testing"], "routines": ["nightly"],
                "mcp": [{ "server": "github", "in_factory": false }],
                "files": [{ "path": "bots/qa/bot.toml", "text": "id = \"qa\"" }],
                "refused": ["hooks/pre-commit"],
            }),
        );
        let narrowed = TemplateBot {
            narrowed_from: Some("full".into()),
            ..preview.bots[0].clone()
        };
        let sent = serde_json::to_value(&narrowed).unwrap();
        assert_eq!(sent["narrowed_from"], "full");
        on_the_wire(
            &TemplateInfo {
                name: "web".into(),
                url: "https://x.test/t.git".into(),
                folder: "web".into(),
                commit: "4f2a91c".into(),
                files: 9,
            },
            &json!({
                "name": "web", "url": "https://x.test/t.git", "folder": "web",
                "commit": "4f2a91c", "files": 9,
            }),
        );
        on_the_wire(
            &TemplateInstalled {
                name: "web".into(),
                commit: "4f2a91c".into(),
                files: vec!["bots/qa/bot.toml".into()],
                switched_off: vec!["nightly".into()],
            },
            &json!({
                "name": "web", "commit": "4f2a91c", "files": ["bots/qa/bot.toml"],
                "switched_off": ["nightly"],
            }),
        );
    }

    #[test]
    fn an_update_says_who_changed_each_file_and_shows_only_what_differs() {
        for (by, name) in [
            (ChangedBy::Theirs, "theirs"),
            (ChangedBy::Yours, "yours"),
            (ChangedBy::Both, "both"),
        ] {
            on_the_wire(&by, &json!(name));
        }
        let update = TemplateUpdate {
            name: "web".into(),
            url: "https://x.test/t.git".into(),
            folder: "web".into(),
            from: "4f2a91c".into(),
            to: "9d0e113".into(),
            digest: "sha256:cd".into(),
            files: vec![TemplateChange {
                path: "skills/testing/SKILL.md".into(),
                by: ChangedBy::Both,
                taken: false,
                base: Some("a".into()),
                yours: Some("b".into()),
                theirs: None,
            }],
            bots: vec![TemplateBotChange {
                id: "qa".into(),
                before: "standard".into(),
                after: "full".into(),
            }],
            new_bots: vec![TemplateNewBot {
                id: "notes".into(),
                grants: Vec::new(),
                memories: 2,
            }],
            switched_off: Vec::new(),
            base_unread: None,
            refused: Vec::new(),
            applied: false,
            written: Vec::new(),
            removed: Vec::new(),
        };
        on_the_wire(
            &update,
            &json!({
                "name": "web", "url": "https://x.test/t.git", "folder": "web", "from": "4f2a91c",
                "to": "9d0e113", "digest": "sha256:cd",
                "files": [{
                    "path": "skills/testing/SKILL.md", "by": "both", "taken": false, "base": "a",
                    "yours": "b",
                }],
                "bots": [{ "id": "qa", "before": "standard", "after": "full" }],
                "new_bots": [{ "id": "notes", "grants": [], "memories": 2 }],
                "switched_off": [], "refused": [], "applied": false,
            }),
        );
        let applied = TemplateUpdate {
            applied: true,
            written: vec!["a".into()],
            removed: vec!["b".into()],
            base_unread: Some("it's gone".into()),
            ..update
        };
        let sent = serde_json::to_value(&applied).unwrap();
        assert_eq!(
            (&sent["written"], &sent["removed"], &sent["base_unread"]),
            (&json!(["a"]), &json!(["b"]), &json!("it's gone"))
        );
    }

    #[test]
    fn a_starter_bot_comes_with_its_file_and_why_its_ticked() {
        let bot = StarterBot {
            id: "qa".into(),
            name: "QA".into(),
            job: "Tests what's built.".into(),
            permissions: "standard".into(),
            bot_toml: "id = \"qa\"".into(),
            ticked: true,
            why: Some("there's a tests folder".into()),
            refused: Vec::new(),
        };
        let wire = json!({
            "id": "qa", "name": "QA", "job": "Tests what's built.", "permissions": "standard",
            "bot_toml": "id = \"qa\"", "ticked": true, "why": "there's a tests folder",
        });
        on_the_wire(&bot, &wire);
        on_the_wire(
            &StarterSuggestions {
                folder: None,
                found: None,
                unread: None,
                bots: vec![bot],
            },
            &json!({ "bots": [wire] }),
        );
        on_the_wire(
            &StarterAdded {
                bots: vec!["qa".into()],
                files: vec!["bots/qa/bot.toml".into()],
            },
            &json!({ "bots": ["qa"], "files": ["bots/qa/bot.toml"] }),
        );
    }
}
