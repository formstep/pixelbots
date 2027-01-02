//! The ask, not JSON key names or prose, determines references.

use super::*;
use crate::Slug;
use crate::approval::*;
use crate::new_bot::NewBot;
use serde_json::json;

#[test]
fn done_names_the_speaker_starts_and_continuation_but_not_project_files() {
    let ask = Ask::Done(Box::new(
        serde_json::from_value(json!({
            "card": 1, "version": 1, "title": "developer", "said": {
                "bot": "speaker", "message": "m", "at_ms": 1, "text": "@not-a-reference"
            },
            "edited": [{"path": "bots/project-file/bot.toml"}],
            "after": {
                "starts": [{"card": 2, "title": "Work", "bot": "starter", "starts": "Work"}],
                "works_on": "worker"
            }
        }))
        .unwrap(),
    ));
    let refs = ask.references();
    assert_eq!(refs.bots, ["speaker", "starter", "worker"]);
    assert!(refs.factory_files.is_empty());
}

#[test]
fn plans_name_new_and_existing_bots_and_each_cards_bot() {
    let new_bot = NewBot::new(crate::new_bot::Words {
        id: "new-worker",
        name: "Worker",
        job: "Works",
        instructions: "Work",
        like: "backend-developer",
    })
    .unwrap();
    let ask = Ask::Plan(Box::new(
        serde_json::from_value(json!({
            "by": "planner", "project": "not-a-bot", "instructions": "@not-a-reference",
            "new_bots": [new_bot], "bots": ["member"], "cards": [{
                "title": "Work", "bot": "owner", "then": "backlog", "work": "Work"
            }], "pace": "one_by_one", "sets_off": [], "tainted": false
        }))
        .unwrap(),
    ));
    assert_eq!(
        ask.references().bots,
        ["planner", "member", "new-worker", "owner"]
    );
}

#[test]
fn proposals_and_bot_changes_name_both_identities_and_factory_paths() {
    let proposal = Ask::Proposal(ProposalAsk {
        bot: "worker".into(),
        file: "templates/team/bots/other/bot.toml".into(),
        rules: vec!["developer".into()],
        from_approval: 1,
    });
    let change = Ask::BotChange(Box::new(BotChangeAsk {
        by: "planner".into(),
        bot: Slug::new("worker").unwrap(),
        file: "bots/worker/system.md".into(),
        instructions: Was {
            was: "other".into(),
            now: "other".into(),
        },
        again: false,
    }));
    assert_eq!(proposal.references().bots, ["worker"]);
    assert!(
        proposal
            .references()
            .about("other", "templates/team/bots/other")
    );
    assert!(!proposal.references().about("developer", "bots/developer"));
    assert_eq!(change.references().bots, ["planner", "worker"]);
    assert!(change.references().about("worker", "bots/worker"));
    assert!(!change.references().about("work", "bots/work"));
}

#[test]
fn prose_paths_and_tool_arguments_never_invent_references() {
    let targets = [
        AskTarget::File {
            op: crate::run::FileOp::Write,
            path: "bots/developer/bot.toml".into(),
            write: None,
        },
        AskTarget::Command {
            line: "developer".into(),
            asking: vec![],
            cwd: "bots/developer".into(),
            given: vec![],
        },
        AskTarget::Comment {
            card: 1,
            text: "@developer".into(),
        },
        AskTarget::Tool {
            server: "developer".into(),
            tool: "developer".into(),
            arguments: r#"{"bot":"developer","path":"bots/developer/bot.toml"}"#.into(),
        },
    ];
    for target in targets {
        let ask = Ask::Permission(PermissionAsk {
            tool: "developer".into(),
            target,
            reason: Some("developer".into()),
            keep: Keep::Rules(vec!["developer".into()]),
        });
        assert_eq!(ask.references(), References::default());
    }
}

#[test]
fn shared_file_proposals_name_their_authors_and_exact_factory_files() {
    let asks = [
        Ask::SkillChange(SkillChangeAsk {
            create: false,
            bot: "author".into(),
            skill: "coding".into(),
            reason: "worker".into(),
            tainted: false,
            template: Some("team".into()),
        }),
        Ask::Brief(BriefAsk {
            bot: "author".into(),
            name: "topic".into(),
            reason: "worker".into(),
            tainted: false,
        }),
        Ask::Term(TermAsk {
            bot: "author".into(),
            term: "worker".into(),
            avoid: vec!["other".into()],
            reason: "worker".into(),
            tainted: false,
        }),
        Ask::Decision(DecisionAsk {
            bot: "author".into(),
            name: "topic".into(),
            reason: "worker".into(),
            tainted: false,
        }),
    ];
    for (ask, path) in asks.into_iter().zip([
        "templates/team/skills/coding/SKILL.md",
        "knowledge/briefs/topic.md",
        "knowledge/GLOSSARY.md",
        "knowledge/adr/NNNN-topic.md",
    ]) {
        let refs = ask.references();
        assert_eq!(refs.bots, ["author"]);
        assert_eq!(refs.factory_files, [path]);
    }
}
