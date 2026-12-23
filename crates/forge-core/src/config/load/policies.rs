//! Loading the factory's policies, `policies/*.toml`: rules over the bots'
//! own, which can only cap (spec §8.3).

use super::{Files, Issues, mcp, read_toml};
use crate::config::schema::PolicyToml;
use crate::config::{Bot, McpServer};
use crate::ids::Slug;
use crate::permissions::{CommandRule, Mode, RuleSource};
use std::collections::BTreeMap;
use std::path::Path;

/// `policies/*.toml`, by file name without `.toml`.
pub(super) fn load(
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
        check(&rel, &policy, bots, issues);
        mcp::check_rules(&rel, "mcp", &policy.mcp, servers, issues);
        if issues.0.len() == before {
            let stem = Path::new(&name).file_stem().unwrap_or_default();
            policies.insert(stem.to_string_lossy().into_owned(), policy);
        }
    }
    policies
}

fn check(rel: &str, policy: &PolicyToml, bots: &BTreeMap<Slug, Bot>, issues: &mut Issues) {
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

#[cfg(test)]
mod tests {
    use super::super::tests::{FORGE, PO, factory, messages};
    use crate::config::load_factory;
    use crate::ids::Slug;
    use crate::permissions::RuleSource;

    #[test]
    fn policies_cap_the_bots_they_name() {
        let dir = factory(&[
            ("forge.toml", FORGE),
            ("bots/lead/bot.toml", PO),
            ("bots/lead/system.md", "Cards."),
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
        let po = f.rules_for(&Slug::new("lead").unwrap()).unwrap();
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
        // create_card, comment, ready_card, move_card, edit_card,
        // propose_brief, propose_glossary_term, propose_adr: the policy's
        // `never` wins over everything; what nothing covers is asked about,
        // but with no rule work on a card is never started, nor a brief, a
        // term or a decision made (ADR 15, ADR 19, ADR 24).
        let rest = ["deny", "deny", "ask", "ask", "deny", "deny", "deny"];
        assert_eq!(board(&qa), [&["allow"][..], &rest].concat());
        assert_eq!(board(&po), [&["ask"][..], &rest].concat());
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
            ("bots/lead/bot.toml", PO),
            ("bots/lead/system.md", "Cards."),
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
