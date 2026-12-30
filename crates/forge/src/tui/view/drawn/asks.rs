//! One ask of every kind, as a bot or Forge would make it, for the pages a
//! person looks at (`pages`): those a permission ask has besides a command
//! and a file, and each of the others.

use super::*;
use forge_proto::{
    Actor, ApprovalStatus, AskedFolder, Budget, BudgetAsk, CardColumn, CardPriority, EditAsk,
    GateAsk, McpToolAsked, McpToolsAsk, MoveAsk, ProposalAsk, QuestionAsk, ReadyAsk, RunStartAsk,
    SkillChangeAsk, StartAsk, TermAsk, Trust, TrustAsk, TrustChange, Was,
};

fn line(kind: DiffKind, line: u32, text: &str) -> DiffLine {
    DiffLine {
        kind,
        line,
        text: text.into(),
    }
}

/// qa's ask about `target`, from its run 1.
fn permission(tool: &str, rule: &str, reason: &str, target: AskTarget) -> ApprovalInfo {
    let mut asked = ask(9, "shop", "", &[rule]);
    asked.requested_by = "qa".into();
    if let Ask::Permission(p) = &mut asked.ask {
        p.tool = tool.into();
        p.reason = Some(reason.into());
        p.target = target;
    }
    asked
}

/// What Forge or a bot asks besides a permission.
pub(super) fn other(by: &str, ask: Ask) -> ApprovalInfo {
    ApprovalInfo {
        id: 9,
        status: ApprovalStatus::Pending,
        run: None,
        requested_by: by.into(),
        channel: Some("shop".into()),
        ask,
        answer: None,
        said: None,
        created_at_ms: 0,
    }
}

/// qa asks developer for work in the lead's chat, for a project whose folder is here.
pub(super) fn request_for_work() -> RunStartAsk {
    RunStartAsk {
        bot: "developer".into(),
        by: "qa".into(),
        channel: "shop".into(),
        run: 1,
        text: "@developer the retry test is flaky again, can you look at #61?".into(),
        trust: Trust::Bot,
        model: Some("sonnet".into()),
        project: Some("csv-export".into()),
        folder: Some(AskedFolder {
            name: "shop".into(),
            linked: true,
        }),
        tainted: false,
    }
}

/// lead's asks about a card that's there: a move that starts another bot's
/// work, as you asked it to, and an edit.
fn about_a_card() -> Vec<(&'static str, ApprovalInfo)> {
    let title = "Export orders as CSV";
    let moved = MoveAsk {
        card: 61,
        project: "shop".into(),
        from: CardColumn::Backlog.into(),
        to: CardColumn::Ready.into(),
        title: title.into(),
        description: "GET /orders.csv, for the month that's picked.\nUTF-8, with a header.".into(),
        labels: vec!["api".into(), "orders".into()],
        priority: CardPriority::High,
        assignee: Some(Actor::Bot("developer".into())),
        starts: vec![StartAsk {
            card: 61,
            title: title.into(),
            bot: "developer".into(),
            starts: "workflow feature".into(),
            after: vec![58],
        }],
        sets_off: Vec::new(),
        tainted: true,
    };
    let edited = EditAsk {
        card: 61,
        project: "shop".into(),
        title: "Export CSV".into(),
        new_title: Some(title.into()),
        description: Some(AskedWrite {
            new: false,
            empty: false,
            added: 1,
            removed: 1,
            diff: vec![
                line(DiffKind::Kept, 1, "GET /orders.csv"),
                line(DiffKind::Removed, 2, "and a button for it"),
                line(DiffKind::Added, 2, "UTF-8, with a header."),
            ],
            more: 0,
        }),
        labels: Some(Was {
            was: vec!["ui".into()],
            now: vec!["api".into(), "orders".into()],
        }),
        priority: Some(Was {
            was: CardPriority::Normal,
            now: CardPriority::High,
        }),
        assignee: Some(Was {
            was: None,
            now: Some(Actor::Bot("developer".into())),
        }),
    };
    let asked = |tool: &str, rule: &str, why: &str, target| {
        let mut asked = permission(tool, rule, why, target);
        asked.requested_by = "lead".into();
        asked
    };
    vec![
        (
            "ask-move",
            asked(
                "move_card",
                "board.ready_card",
                "you asked me to start #61",
                AskTarget::Move(Box::new(moved)),
            ),
        ),
        (
            "ask-edit",
            asked(
                "edit_card",
                "board.edit_card",
                "you said the button can wait",
                AskTarget::Edit(Box::new(edited)),
            ),
        ),
    ]
}

fn permissions() -> Vec<(&'static str, ApprovalInfo)> {
    let card = AskTarget::Card {
        project: "shop".into(),
        title: "Flaky checkout test".into(),
        description: "checkout::retry fails one run in five.\nThe retry races the timer.".into(),
        labels: vec!["tests".into(), "ci".into()],
        priority: Some(CardPriority::High),
        ready: Some(ReadyAsk {
            assignee: "developer".into(),
            starts: "workflow bugfix".into(),
        }),
    };
    let comment = AskTarget::Comment {
        card: 61,
        text: "Fixed in 1a2b3c4: the retry was racing the timer.\nThe test now uses a fixed clock."
            .into(),
    };
    let tool = AskTarget::Tool {
        server: "github".into(),
        tool: "create_issue".into(),
        arguments: r#"{"title":"Flaky checkout test","labels":["tests"]}"#.into(),
    };
    let why = "the test fails one run in five";
    vec![
        (
            "ask-card",
            permission("create_card", "board.create_card", why, card),
        ),
        (
            "ask-comment",
            permission(
                "comment",
                "board.comment",
                "the card should say how",
                comment,
            ),
        ),
        (
            "ask-tool",
            permission("github__create_issue", "github.create_issue", why, tool),
        ),
    ]
}

fn proposals() -> Vec<(&'static str, ApprovalInfo)> {
    let proposal = ProposalAsk {
        bot: "developer".into(),
        file: "bots/developer/bot.toml".into(),
        rules: vec!["cargo test …".into()],
        from_approval: 3,
    };
    let skill = SkillChangeAsk {
        bot: "qa".into(),
        skill: "test-design".into(),
        file: "skills/test-design/SKILL.md".into(),
        reason: "My first attempt failed on data it didn't create.".into(),
        tainted: true,
        diff: vec![
            line(DiffKind::Kept, 5, "# Test design"),
            line(DiffKind::Removed, 6, "One behaviour per test."),
            line(DiffKind::Added, 6, "Seed the test database first."),
            line(DiffKind::Added, 7, "    cargo run --bin seed -- --reset"),
        ],
        more: 12,
        stale: false,
    };
    let term = TermAsk {
        bot: "domain-expert".into(),
        term: "Order".into(),
        avoid: vec!["purchase".into(), "buy".into()],
        file: "knowledge/GLOSSARY.md".into(),
        reason: "the team says order".into(),
        tainted: false,
        diff: vec![line(
            DiffKind::Added,
            14,
            "| Order | What a customer has paid for. | purchase, buy |",
        )],
        more: 0,
        stale: true,
    };
    vec![
        ("ask-proposal", other("developer", Ask::Proposal(proposal))),
        ("ask-skill", other("qa", Ask::SkillChange(skill))),
        ("ask-term", other("domain-expert", Ask::Term(term))),
    ]
}

fn forges() -> Vec<(&'static str, ApprovalInfo)> {
    let tool = |name: &str, says: &str, changed| McpToolAsked {
        name: name.into(),
        description: says.into(),
        arguments: vec!["repo".into(), "id".into()],
        schema: "{}".into(),
        changed,
    };
    let tools = McpToolsAsk {
        server: "github".into(),
        reach: "gh-mcp".into(),
        settings: vec![r#"env = ["GITHUB_TOKEN"]"#.into()],
        known: true,
        tools: vec![
            tool("get_issue", "Reads an issue and its comments.", true),
            tool("create_issue", "Opens an issue in a repository.", false),
        ],
    };
    let trust = TrustAsk {
        path: "bots/qa/bot.toml".into(),
        change: TrustChange::Changed,
        sha256: "abc".into(),
        diff: vec![
            line(DiffKind::Kept, 6, "[permissions.commands]"),
            line(DiffKind::Added, 7, r#""cargo *" = "always""#),
        ],
        more: 0,
        stale: false,
    };
    let start = RunStartAsk {
        tainted: true,
        ..request_for_work()
    };
    let budget = BudgetAsk {
        budget: Budget::ToolCalls,
        reached: "its 200 tool calls".into(),
        more: "100 more tool calls".into(),
    };
    let gate = GateAsk {
        workflow: "feature".into(),
        run: 3,
        step: "approve".into(),
        attempt: 1,
        card: Some(61),
        commit: Some("1a2b3c4d".into()),
    };
    let mut budget = other("developer", Ask::Budget(budget));
    budget.run = Some(1);
    vec![
        ("ask-mcp", other("forge", Ask::McpTools(tools))),
        ("ask-trust", other("forge", Ask::Trust(trust))),
        ("ask-run-start", other("qa", Ask::RunStart(start))),
        ("ask-budget", budget),
        ("ask-gate", other("forge", Ask::Gate(gate))),
    ]
}

/// designer's question with two choices, from a run that read from outside.
pub(super) fn question() -> ApprovalInfo {
    let asked = QuestionAsk {
        about: "the button on the cart page".into(),
        question: "Which button goes on the cart page?".into(),
        choices: vec![
            "black, as Apple's guide shows it".into(),
            "white with an outline, as the other buttons".into(),
        ],
        tainted: true,
    };
    other("designer", Ask::Question(asked))
}

/// Each of those by its page's name.
pub(in crate::tui::view) fn every_kind() -> Vec<(&'static str, ApprovalInfo)> {
    let mut asks = [permissions(), about_a_card(), proposals(), forges()].concat();
    asks.push(("ask-question", question()));
    asks
}

/// The chat with each of those asked in it, by the page's name.
pub(super) fn asked() -> Vec<(&'static str, App)> {
    let shown = |(name, asked)| {
        let mut app = worked();
        show(&mut app, vec![asked]);
        (name, app)
    };
    every_kind().into_iter().map(shown).collect()
}
