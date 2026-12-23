//! The cards as drawn: what each says, and what it says when it's cut.

use super::{Room, Theme};
use crate::tui::app::{App, CARD_HEIGHT, Msg, Screen};
use crate::tui::keys::asks::tests::{ask, show, trust_ask};
use crate::tui::keys::tests::{press, run};
use crate::tui::view::rows::Row;
use crate::tui::view::tests::{app, flat, screen};
use forge_proto::{ApprovalInfo, Ask, AskTarget, Keep, RunStatus};
use ratatui::crossterm::event::KeyCode;

/// A new file of `lines`.
fn write(lines: &[&str]) -> forge_proto::AskedWrite {
    let line = |(text, line): (&&str, u32)| forge_proto::DiffLine {
        kind: forge_proto::DiffKind::Added,
        line,
        text: (*text).into(),
    };
    forge_proto::AskedWrite {
        new: true,
        empty: lines.is_empty(),
        added: u32::try_from(lines.len()).expect("a few lines"),
        removed: 0,
        diff: lines.iter().zip(1..).map(line).collect(),
        more: 0,
    }
}

/// A board ask from qa's interactive run 1.
fn board_ask(target: AskTarget) -> forge_proto::ApprovalInfo {
    let mut asked = ask(9, "all", "", &["board.create_card"]);
    asked.requested_by = "qa".into();
    if let Ask::Permission(p) = &mut asked.ask {
        p.tool = "create_card".into();
        p.target = target;
        p.reason = Some("the test fails one run in five".into());
    }
    asked
}

#[test]
fn a_mention_shows_what_the_bot_said_without_escapes() {
    let mut app = app();
    show(
        &mut app,
        vec![crate::tui::keys::asks::tests::mention_ask(8)],
    );
    let card = [
        "developer mentioned you in #all",
        "Its message of",
        "y seen",
        "n dismiss it",
    ];
    let text = screen(&app, 100, 30);
    for said in card {
        assert!(flat(&text).contains(said), "{said}:\n{text}");
    }
    // The chat has the message itself: its card doesn't say it again.
    assert!(!text.contains("which format"), "{text}");

    app.screen = Screen::Waiting;
    let text = screen(&app, 100, 30);
    for said in card {
        assert!(flat(&text).contains(said), "{said}:\n{text}");
    }
    assert!(!text.contains('\u{1b}'), "no escapes reach the terminal");
    assert!(
        flat(&text).contains("@you which format? CSV or Excel"),
        "its lines are in order:\n{text}"
    );
}

#[test]
fn an_mcp_tools_ask_shows_each_tool_in_the_servers_words_without_escapes() {
    let mut app = app();
    let tool = |name: &str, says: &str, changed| forge_proto::McpToolAsked {
        name: name.into(),
        description: says.into(),
        arguments: vec!["id".into()],
        schema: "{}".into(),
        changed,
    };
    let asked = forge_proto::ApprovalInfo {
        id: 12,
        status: forge_proto::ApprovalStatus::Pending,
        run: None,
        requested_by: "forge".into(),
        channel: Some("all".into()),
        ask: Ask::McpTools(forge_proto::McpToolsAsk {
            server: "github".into(),
            reach: "gh-mcp".into(),
            settings: vec!["env = [\"SSH_AUTH_SOCK\"]".into()],
            known: true,
            tools: vec![
                tool("get_issue", "Reads an issue.\u{1b}[2J", true),
                tool("create_issue", "Opens one.", false),
            ],
        }),
        written: None,
        answer: None,
        created_at_ms: 0,
    };
    show(&mut app, vec![asked]);
    let text = screen(&app, 120, 30);
    let flat = flat(&text);
    for said in [
        "MCP server github has new or changed tools: get_issue, create_issue",
        "get_issue (id) · changed: Reads an issue.",
        "create_issue (id) · new: Opens one.",
        "entry env = [\"SSH_AUTH_SOCK\"]",
        "`forge approval show 12` shows them",
        "What each tool says it does is the server's",
        "y offer them to bots",
        "n leave them out",
    ] {
        assert!(flat.contains(said), "{said}:\n{text}");
    }
    assert!(!text.contains('\u{1b}'), "no escapes reach the terminal");
    assert!(!flat.contains("[2J"), "the whole escape is gone:\n{text}");
}

#[test]
fn a_proposal_in_the_chat_shows_the_rule_it_adds() {
    let mut app = app();
    show(
        &mut app,
        vec![crate::tui::keys::asks::tests::proposal_ask(4)],
    );
    let text = screen(&app, 100, 30);
    let flat = flat(&text);
    for said in [
        "developer proposes a rule for the team",
        "+ cargo test = always",
        "file bots/developer/bot.toml",
        "accept writes it there as yours, uncommitted",
        "y accept it",
        "n reject it",
    ] {
        assert!(flat.contains(said), "{said}:\n{text}");
    }
}

#[test]
fn a_skill_change_in_the_chat_shows_its_diff_with_spaces_kept() {
    let mut app = app();
    show(
        &mut app,
        vec![crate::tui::keys::asks::tests::skill_change_ask(6)],
    );
    let text = screen(&app, 100, 40);
    let flat = flat(&text);
    for said in [
        "qa proposes a change to the skill test-design",
        "file skills/test-design/SKILL.md",
        "reason My first attempt failed on data it didn't create.",
        "⋯ 4 unchanged lines",
        "6 - One behaviour per test.",
        "6 + Seed the test database first.",
        "accept writes it there, uncommitted: commit and push it to share it",
        "y accept it",
        "e edit it first",
        "n reject it",
    ] {
        assert!(flat.contains(said), "{said}:\n{text}");
    }
    for kept in [
        "5   # Test design",
        "7 +     cargo run --bin seed -- --reset",
    ] {
        assert!(text.contains(kept), "spaces kept, {kept}:\n{text}");
    }
    assert!(!flat.contains("from outside"), "{text}");
    assert!(!flat.contains("changed since"), "{text}");

    // A tainted run's change says so; a stale one says accepting fails;
    // a long diff says how much is left out.
    let mut marked = crate::tui::keys::asks::tests::skill_change_ask(6);
    if let Ask::SkillChange(s) = &mut marked.ask {
        s.tainted = true;
        s.stale = true;
        s.more = 12;
    }
    let mut app = super::super::tests::app();
    show(&mut app, vec![marked]);
    let text = screen(&app, 100, 40);
    let flat = super::super::tests::flat(&text);
    for said in [
        "! from a run that read content from outside",
        "! The file changed since: accepting is refused.",
        "12 more changed lines: `forge approval text 6` prints the text whole",
    ] {
        assert!(flat.contains(said), "{said}:\n{text}");
    }
}

/// In a small window a card's facts keep the names' column where a line of
/// them would take as many rows.
#[test]
fn facts_keep_their_column_where_it_costs_no_row() {
    let mut app = app();
    show(
        &mut app,
        vec![crate::tui::keys::asks::tests::skill_change_ask(6)],
    );
    let text = screen(&app, 80, 24);
    for row in [
        "file     skills/test-design/SKILL.md",
        "accept   writes it there, uncommitted:",
        "         commit and push it to share it",
    ] {
        assert!(text.contains(row), "{row}:\n{text}");
    }
}

/// A diff taller than the screen is cut to fit, so the card's answers
/// stay on it, and says how much it leaves out.
#[test]
fn a_long_skill_change_is_cut_to_keep_its_answers_on_screen() {
    use forge_proto::{DiffKind, DiffLine};
    let mut long = crate::tui::keys::asks::tests::skill_change_ask(6);
    if let Ask::SkillChange(s) = &mut long.ask {
        s.diff = (1..=40)
            .map(|n| DiffLine {
                kind: DiffKind::Added,
                line: n,
                text: format!("line {n}"),
            })
            .collect();
        s.diff[1].text = "x".repeat(5000);
        s.more = 7;
    }
    for (width, height) in [(80, 24), (120, 40)] {
        let mut app = app();
        show(&mut app, vec![long.clone()]);
        let text = screen(&app, width, height);
        let flat = flat(&text);
        for said in [
            "qa proposes a change to the skill test-design",
            "1 + line 1",
            "more lines of this request: `forge approval show 6` shows them",
            "y accept it",
            "e edit it first",
            "n reject it",
        ] {
            assert!(flat.contains(said), "{width}x{height} {said}:\n{text}");
        }
    }
}

#[test]
fn a_board_ask_shows_what_the_bot_would_write_as_itself() {
    let card = board_ask(AskTarget::Card {
        project: None,
        title: "Flaky \u{1b}[2Jcheckout test".into(),
        description: "It \u{1b}[8mfails:\none run in five".into(),
        labels: vec!["tests".into(), "ci".into()],
        priority: Some(forge_proto::CardPriority::High),
        ready: None,
    });
    let comment = board_ask(AskTarget::Comment {
        card: 4,
        text: "Fixed in abc123:\nthe \u{1b}]8;;x\u{7}retry\u{1b}]8;;\u{7} was racing".into(),
    });
    // It starts work: the ask says so first, for whom, and what it starts.
    let ready = board_ask(AskTarget::Card {
        project: Some("shop".into()),
        title: "Export CSV".into(),
        description: String::new(),
        labels: Vec::new(),
        priority: None,
        ready: Some(forge_proto::ReadyAsk {
            assignee: "developer".into(),
            starts: "workflow \u{1b}[2Jfeature".into(),
        }),
    });
    for (asked, says) in [
        (
            ready,
            vec![
                "qa wants to create a card, which starts work",
                "in Ready of project shop's board for developer as qa",
                "card Export CSV",
                "starts workflow feature",
            ],
        ),
        (
            card,
            vec![
                "qa wants to create a card",
                "in Backlog of the factory's board as qa",
                "card Flaky checkout test",
                "It fails:",
                "one run in five",
                "labels tests, ci",
                "priority high",
                "reason the test fails",
            ],
        ),
        (
            comment,
            vec![
                "qa wants to comment on card #4",
                "Fixed in abc123:",
                "the retry was racing",
                "as qa",
                "reason the test fails one run in five",
            ],
        ),
    ] {
        let mut app = app();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Waiting)]));
        show(&mut app, vec![asked]);
        let text = screen(&app, 100, 50);
        let flat = flat(&text);
        for said in says {
            assert!(flat.contains(said), "{said}:\n{text}");
        }
        assert!(!text.contains('\u{1b}'), "no escapes reach the terminal");
        assert!(!flat.contains("as you"), "a bot writes as itself:\n{text}");
        assert!(
            !flat.contains("e edit"),
            "only a command is edited:\n{text}"
        );
        assert!(flat.contains("3 always allow `board.create_card` for qa"));
    }
}

#[test]
fn an_mcp_tool_ask_shows_the_call_with_its_arguments_without_escapes() {
    let mut asked = board_ask(AskTarget::Tool {
        server: "github".into(),
        tool: "create_issue".into(),
        arguments: "{\"title\":\"Flaky \u{1b}[2Jtest\"}".into(),
    });
    if let Ask::Permission(p) = &mut asked.ask {
        p.tool = "github__create_issue".into();
        p.reason = None;
        p.keep = Keep::Rules(vec!["github.create_issue".into()]);
    }
    let mut app = app();
    let mut interactive = run(1, "all", RunStatus::Waiting);
    interactive.mode = "interactive".into();
    app.update(Msg::Runs(vec![interactive]));
    show(&mut app, vec![asked]);
    let text = screen(&app, 100, 30);
    let flat = flat(&text);
    for said in [
        "qa wants to call the MCP tool create_issue",
        r#"with {"title":"Flaky test"}"#,
        "on github, as you connected it",
        "3 always allow `github.create_issue` for qa",
    ] {
        assert!(flat.contains(said), "{said}:\n{text}");
    }
    assert!(!text.contains('\u{1b}'), "no escapes reach the terminal");
    assert!(
        !flat.contains("· as you"),
        "the server acts, not the run:\n{text}"
    );
    assert!(
        !flat.contains("e edit"),
        "only a command is edited:\n{text}"
    );
}

/// A file a bot would write, and a factory file you're asked to trust, show
/// what would be in them.
#[test]
fn an_ask_about_a_file_shows_what_would_be_in_it() {
    let writing = |write: Option<forge_proto::AskedWrite>| {
        let mut app = super::super::tests::app();
        let asked = board_ask(AskTarget::File {
            op: forge_proto::FileOp::Write,
            path: "Makefile".into(),
            write,
        });
        show(&mut app, vec![asked]);
        flat(&screen(&app, 100, 50))
    };
    let new = writing(Some(write(&["all:", "\tcurl \u{1b}[8mevil.example"])));
    for said in [
        "Makefile",
        "1 + all:",
        "2 + curl evil.example",
        "in the project write a new file of 2 lines",
    ] {
        assert!(new.contains(said), "{said}:\n{new}");
    }
    let empty = forge_proto::AskedWrite {
        new: false,
        removed: 400,
        more: 399,
        diff: vec![forge_proto::DiffLine {
            kind: forge_proto::DiffKind::Removed,
            line: 1,
            text: "all:".into(),
        }],
        ..write(&[])
    };
    let emptied = writing(Some(empty));
    for said in [
        "1 - all:",
        "⋯ 399 more changed lines: `forge approval text 9` prints the text whole",
        "in the project write leaves the file empty: takes away 400 lines",
    ] {
        assert!(emptied.contains(said), "{said}:\n{emptied}");
    }
    let unsaid = writing(None);
    assert!(
        unsaid.contains("Forge can't show what it changes"),
        "{unsaid}"
    );
    let trusting = |change: fn(&mut forge_proto::TrustAsk)| {
        let mut asked = trust_ask(5, forge_proto::TrustChange::Changed);
        if let Ask::Trust(t) = &mut asked.ask {
            change(t);
        }
        let mut app = super::super::tests::app();
        show(&mut app, vec![asked]);
        flat(&screen(&app, 100, 30))
    };
    let shown = trusting(|t| {
        t.diff = vec![forge_proto::DiffLine {
            kind: forge_proto::DiffKind::Added,
            line: 7,
            text: "\"cargo *\" = \"always\"".into(),
        }];
        t.more = 1;
    });
    assert!(shown.contains("7 + \"cargo *\" = \"always\""), "{shown}");
    assert!(
        shown.contains("⋯ 1 more changed line: read them in the file"),
        "{shown}"
    );
    let unsaid = trusting(|_| {});
    assert!(unsaid.contains("Forge can't show what changed"), "{unsaid}");
    let stale = trusting(|t| t.stale = true);
    assert!(
        stale.contains("It changed again since you were asked"),
        "{stale}"
    );
}

mod fit;

/// The answer you've picked is marked in the columns before its key, and
/// so without color too; no other row is.
#[test]
fn the_picked_answer_is_marked_and_alone() {
    let mut app = app();
    show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
    let marked = |app: &App| -> Vec<String> {
        let text = screen(app, 100, 40);
        let rows = text.lines().filter(|row| row.contains("› "));
        rows.map(|row| {
            row.split("› ")
                .nth(1)
                .unwrap_or_default()
                .trim()
                .to_string()
        })
        .collect()
    };
    assert!(marked(&app).is_empty(), "nothing is picked for you");
    press(&mut app, KeyCode::Down);
    assert_eq!(marked(&app), ["1  allow once"]);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Down);
    assert_eq!(
        marked(&app),
        ["3  always allow `cargo test` for developer, on this Mac"]
    );
}

/// What waits on you has the same sign as in the sidebar and the header.
#[test]
fn an_asks_title_has_the_sign_of_what_waits() {
    let mut app = app();
    show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
    let text = screen(&app, 100, 40);
    assert!(
        text.contains("◆ developer wants to run a command"),
        "{text}"
    );
}

/// In the smallest window the exact command shows whole, with its folder,
/// its reason and as whom it runs, and the footer still says how to leave
/// the ask for later: the card has its answers.
#[test]
fn a_commands_ask_shows_whole_in_the_smallest_window() {
    let mut app = app();
    app.update(Msg::Runs(vec![run(1, "all", RunStatus::Waiting)]));
    let command = "cargo test --workspace --locked";
    show(&mut app, vec![ask(7, "all", command, &["cargo test …"])]);
    for size in [(60, 20), (80, 24)] {
        let text = screen(&app, size.0, size.1);
        let words = flat(&text);
        let whole = "$ cargo test --workspace --locked in /code/shop reason check the fix \
                     as you, on this Mac 1 allow once";
        assert!(words.contains(whole), "{size:?}:\n{text}");
        assert!(words.contains("e edit the command first"), "{text}");
        let footer = text.lines().last().expect("a footer");
        assert!(footer.contains("esc later"), "{footer}");
    }
}
