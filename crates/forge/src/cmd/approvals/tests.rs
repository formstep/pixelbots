//! What `forge approval` prints and asks forged for.

use super::*;
use crate::cmd::fake_forged::{self, ok};
use crate::replies::tests::{piece, reply};
use forge_proto::{
    AskedFolder, BriefAsk, Budget, BudgetAsk, CardColumn, EventRecord, MessageInfo, Notification,
    Request, RunStatus, RunSummary, SkillChangeAsk, encode, notify,
};
use serde_json::{Value, json};

fn event(seq: i64, kind: &str, data: impl serde::Serialize) -> Notification {
    let record = EventRecord {
        seq,
        factory: "acme".into(),
        ts_ms: 0,
        kind: kind.into(),
        subject: "run:1".into(),
        data: serde_json::to_value(data).expect("json"),
    };
    Notification::new(notify::EVENT, record)
}

/// developer's run `number` in `channel`.
fn run(number: u64, channel: &str, status: RunStatus) -> RunSummary {
    RunSummary {
        number,
        id: format!("run-{number}"),
        bot: "developer".into(),
        channel: channel.into(),
        status,
        wait_reason: None,
        authorization: "you_confirmed".into(),
        mode: "chat".into(),
        created_at_ms: 0,
        updated_at_ms: 0,
        error: None,
        tokens_in: 0,
        tokens_out: 0,
        project: "shop".into(),
        card: None,
        card_title: None,
        tainted: false,
        taint_sources: Vec::new(),
        routine: None,
        asked: None,
        said: None,
        limit_resets_at_ms: None,
    }
}

/// forged's answer to `method`, for run #1 (`run-1`) in `all`, which
/// waited on approval 7.
pub(super) fn answer(method: &str) -> Value {
    match method {
        method::SUBSCRIBE => json!({ "factory": "acme", "last_seq": 1 }),
        method::APPROVAL_RESOLVE => serde_json::to_value(ApprovalInfo {
            id: 7,
            status: ApprovalStatus::Approved,
            run: Some(1),
            requested_by: "developer".into(),
            channel: Some("all".into()),
            ask: Ask::Budget(BudgetAsk {
                budget: Budget::ToolCalls,
                reached: "its tool-call budget".into(),
                more: "150 more tool calls".into(),
            }),
            answer: Some(GrantScope::Once),
            said: None,
            created_at_ms: 0,
        })
        .expect("json"),
        method::RUN_GET => serde_json::to_value(RunDetail {
            run: run(1, "all", RunStatus::Queued),
            steps: Vec::new(),
            config_snapshot: String::new(),
            workspace: None,
            said: None,
        })
        .expect("json"),
        other => panic!("not expected: {other}"),
    }
}

/// forged's answer to a call; once the ask is answered, with what the
/// run does next.
fn answered(call: &Request) -> String {
    let out = ok(call, answer(&call.method));
    if call.method == method::APPROVAL_RESOLVE {
        out + &goes_on()
    } else {
        out
    }
}

/// What run #1 does once its ask is answered: it says so and ends.
pub(super) fn goes_on() -> String {
    let stored = MessageInfo {
        reply: Some(0),
        ..reply("run-1", Some(1), "Done.")
    };
    let other = MessageInfo {
        channel: "elsewhere".into(),
        ..reply("run-9", Some(0), "Not this.")
    };
    let ended = json!({ "run": 1, "id": "run-1", "bot": "developer",
        "channel": "all", "status": "completed", "authorization": "you_confirmed" });
    let notes = [
        Notification::new(notify::RUN_DELTA, piece("run-1", 0, "Do")),
        event(2, "message.posted", other),
        event(3, "message.posted", stored),
        event(4, "run.completed", ended),
    ];
    notes.iter().map(encode).collect()
}

/// What `forge approval list` prints with these asks and runs.
async fn listed(asks: Vec<ApprovalInfo>, runs: Vec<RunSummary>) -> Vec<String> {
    let (client, _forged) = fake_forged::start(move |call| match call.method.as_str() {
        method::APPROVAL_LIST => ok(call, &asks),
        method::RUN_LIST => {
            // An older one is missed, so as many as forged gives.
            assert_eq!(call.params["limit"], 500);
            ok(call, &runs)
        }
        other => panic!("not expected: {other}"),
    })
    .await;
    waiting(&client, None, false).await.expect("listed")
}

/// Card #58: it said nothing waits on you while an interrupted run did.
#[tokio::test]
async fn interrupted_runs_are_listed_after_the_asks_with_what_answers_them() {
    use RunStatus::{Completed, Interrupted, Suspended};
    let ask = board_ask(AskTarget::Comment {
        card: 4,
        text: "x".into(),
    });
    // Newest first, as forged lists them.
    let runs = vec![
        run(14, "all", Completed),
        run(13, "@developer", Interrupted),
        run(12, "all", Interrupted),
        run(11, "all", Suspended),
    ];
    let twelve = "      interrupted  developer (run #12) in the factory's chat: \
                  forge run resume 12 · forge run discard 12";
    let thirteen = "      interrupted  developer (run #13) in @developer: \
                    forge run resume 13 · forge run discard 13";
    assert_eq!(
        listed(vec![ask], runs.clone()).await,
        [
            "   9  pending   qa (run #3): comment on card #4",
            twelve,
            thirteen
        ]
    );
    assert_eq!(listed(Vec::new(), runs).await, [twelve, thirteen]);
    let done = vec![run(14, "all", Completed)];
    assert_eq!(listed(Vec::new(), done).await, ["nothing waits on you"]);
}

/// Card #13 of the trial: `approval resolve` printed only that the ask
/// was answered, and nothing of the run that went on.
#[tokio::test]
async fn resolve_prints_the_run_it_let_go_on_until_it_ends() {
    let (mut client, forged) = fake_forged::start(answered).await;
    let mut out = Vec::new();
    let answer = ApprovalResolveParams {
        factory: None,
        id: 7,
        answer: GrantScope::Once,
        command: None,
        words: None,
    };
    let done = tokio::time::timeout(
        std::time::Duration::from_secs(10),
        resolve(&mut client, answer, &mut out),
    )
    .await;
    drop(client);
    assert!(matches!(done, Ok(Ok(()))), "it ends with the run: {done:?}");
    assert_eq!(
        String::from_utf8(out).expect("text"),
        "approval 7 is approved\ndeveloper › Done.\n"
    );
    let called: Vec<String> = forged.calls().await.into_iter().map(|c| c.method).collect();
    assert_eq!(
        called,
        [
            method::HELLO,
            method::SUBSCRIBE,
            method::APPROVAL_RESOLVE,
            method::RUN_GET
        ],
        "subscribed before answering"
    );
}

/// What's typed after `--say` goes with the no; without it, no words do.
#[tokio::test]
async fn a_no_goes_with_the_words_after_say() {
    #[derive(clap::Parser)]
    struct Line {
        #[command(subcommand)]
        command: ApprovalCommand,
    }
    for (typed, words) in [
        (&["--say", "use edit_file"][..], json!("use edit_file")),
        (&[], Value::Null),
    ] {
        let line = ["approval", "resolve", "7", "deny"].iter().chain(typed);
        let line = <Line as clap::Parser>::try_parse_from(line).expect("a command");
        let (client, forged) = fake_forged::start(answered).await;
        approval(client, None, line.command).await.expect("taken");
        let calls = forged.calls().await;
        let no = calls.iter().find(|c| c.method == method::APPROVAL_RESOLVE);
        let no = &no.expect("the answer").params;
        assert_eq!((&no["answer"], &no["words"]), (&json!("deny"), &words));
    }
}

/// A pending board ask from qa's run 3.
fn board_ask(target: AskTarget) -> ApprovalInfo {
    ApprovalInfo {
        id: 9,
        status: ApprovalStatus::Pending,
        run: Some(3),
        requested_by: "qa".into(),
        channel: Some("all".into()),
        ask: Ask::Permission(forge_proto::PermissionAsk {
            tool: "create_card".into(),
            target,
            reason: Some("found \u{1b}[31mit".into()),
            keep: Keep::Rules(vec!["board.create_card".into()]),
        }),
        answer: None,
        said: None,
        created_at_ms: 0,
    }
}

#[test]
fn a_board_ask_is_shown_in_full_and_cleaned() {
    let card = board_ask(AskTarget::Card {
        project: "we\u{1b}]0;title\u{7}b".into(),
        title: "Flaky \u{1b}[2Jcheckout".into(),
        description: "One run in five:\n  keeps:   nothing".into(),
        labels: vec!["tests".into(), "ci".into()],
        priority: Some(forge_proto::CardPriority::High),
        ready: None,
    });
    assert_eq!(
        show(&card),
        [
            "   9  pending   qa (run #3): create the card \"Flaky checkout\"",
            "  reason:  found it",
            "  board:   web (in Backlog, as qa)",
            "  says:    One run in five:\n             keeps:   nothing",
            "  labels:  tests, ci",
            "  priority: high",
            "  keeps:   board.create_card",
            "  answers: once · run · mac · team · deny",
        ]
    );
    let comment = board_ask(AskTarget::Comment {
        card: 4,
        text: "Fixed:\nthe \u{1b}]8;;x\u{7}retry\u{1b}]8;;\u{7} raced".into(),
    });
    assert_eq!(
        show(&comment)[..3],
        [
            "   9  pending   qa (run #3): comment on card #4",
            "  reason:  found it",
            "  comment: Fixed:\n           the retry raced",
        ]
    );
}

/// A move that starts work shows the card whole and what it starts.
#[test]
fn a_move_is_shown_in_full_and_cleaned() {
    let start = |card, title: &str, after: &[u64]| forge_proto::StartAsk {
        card,
        title: title.into(),
        bot: "developer".into(),
        starts: "workflow feature".into(),
        after: after.to_vec(),
    };
    let moved = |to: CardColumn, starts| {
        board_ask(AskTarget::Move(Box::new(MoveAsk {
            card: 4,
            project: "web".into(),
            from: CardColumn::Review.into(),
            to: to.into(),
            title: "Export\n\u{1b}[2JCSV".into(),
            description: "GET /orders.csv\n  starts:  nothing".into(),
            labels: vec!["a\u{1b}[8mpi".into()],
            priority: forge_proto::CardPriority::High,
            assignee: Some(Actor::Bot("developer".into())),
            starts,
            sets_off: Vec::new(),
            tainted: true,
        })))
    };
    assert_eq!(
        show(&moved(
            CardColumn::Done,
            vec![
                start(4, "Export CSV", &[]),
                start(5, "Import\nstarts: \u{1b}[8mnothing", &[4, 6]),
            ]
        )),
        [
            "   9  pending   qa (run #3): ! move card #4 \"Export␊CSV\" from Review to Done, which \
             starts workflow feature for developer; workflow feature for developer once #4 and #6 \
             are done, on #5 Import␊starts: nothing",
            "  reason:  found it",
            "  board:   web (as qa)",
            "  for:     developer",
            "  says:    GET /orders.csv\n             starts:  nothing",
            "  labels:  api",
            "  priority: high",
            "  starts:  developer on #4; developer on #5 once #4 and #6 are done",
            "           workflow feature for developer",
            "           workflow feature for developer once #4 and #6 are done, on #5 \
             Import␊starts: nothing",
            "  trust:   a run that read content from outside wrote on this card: what it starts \
             counts as having read it too",
            "  keeps:   board.create_card",
            "  if kept: covers every card qa starts or puts in Done later on your own message",
            "  answers: once · run · mac · team · deny",
        ]
    );
    let nothing = show(&moved(CardColumn::Ready, Vec::new()));
    assert!(nothing[0].ends_with("which starts nothing"), "{nothing:?}");
    let said = "  starts:  nothing: no bot is assigned to it".to_string();
    assert!(nothing.contains(&said), "{nothing:?}");
    // That it's done is yours to say, so what a kept OK covers is said.
    let done = show(&moved(CardColumn::Done, Vec::new())).join("\n");
    assert!(done.contains("if kept"), "{done}");
    let ordinary = show(&moved(CardColumn::InProgress, Vec::new())).join("\n");
    assert!(!ordinary.contains("if kept"), "{ordinary}");
    for unsaid in ["  starts:  d", "trust:"] {
        assert!(!done.contains(unsaid), "{done}");
        assert!(!ordinary.contains(unsaid), "{ordinary}");
    }
}

/// An edit shows each field over what it was.
#[test]
fn an_edit_is_shown_in_full_and_cleaned() {
    let edit = board_ask(AskTarget::Edit(Box::new(EditAsk {
        card: 4,
        project: "web".into(),
        title: "Export\n\u{1b}[2JCSV".into(),
        new_title: Some("Export\nwas: \u{1b}[8mnothing".into()),
        description: Some(forge_proto::AskedWrite {
            new: false,
            empty: false,
            added: 1,
            removed: 0,
            diff: vec![DiffLine {
                kind: DiffKind::Added,
                line: 3,
                text: "UTF-8".into(),
            }],
            more: 2,
        }),
        labels: Some(forge_proto::Was {
            was: vec!["u\u{1b}[8mi".into()],
            now: Vec::new(),
        }),
        priority: None,
        assignee: Some(forge_proto::Was {
            was: Some(Actor::You),
            now: None,
        }),
    })));
    let shown = show(&edit);
    assert_eq!(
        shown[..10],
        [
            "   9  pending   qa (run #3): edit card #4 \"Export␊CSV\": its title, labels, \
             assignee, description",
            "  reason:  found it",
            "  board:   web (as qa)",
            "  title:   Export was: nothing",
            "    was:   Export CSV",
            "  labels:  none",
            "    was:   ui",
            "  assignee: nobody",
            "    was:   you",
            "  description: takes away 0 lines, adds 1",
        ]
    );
    let rest = shown[10..].join("\n");
    assert!(rest.contains("+ UTF-8"), "{rest}");
    assert!(rest.contains("forge approval text 9"), "{rest}");
}

/// An OK to write a file covers what goes, not only what comes.
#[test]
fn a_write_is_shown_with_what_it_changes() {
    let shown = |write| {
        let asked = board_ask(AskTarget::File {
            op: FileOp::Write,
            path: "Makefile".into(),
            write,
        });
        let shown = show(&asked);
        let end = shown.len() - 2;
        shown[2..end].to_vec()
    };
    let gone = DiffLine {
        kind: DiffKind::Removed,
        line: 1,
        text: "a\u{1b}[2Jll:".into(),
    };
    let emptied = forge_proto::AskedWrite {
        new: false,
        empty: true,
        added: 0,
        removed: 2,
        diff: vec![gone],
        more: 1,
    };
    assert_eq!(
        shown(Some(emptied.clone())),
        [
            "  writes:  leaves the file empty: takes away 2 lines",
            "  diff:",
            "      1 - all:",
            "        ⋯ 1 more changed line: `forge approval text 9` prints the text whole",
        ]
    );
    // Too much to show any of it is still said.
    let huge = forge_proto::AskedWrite {
        empty: false,
        added: 1,
        diff: Vec::new(),
        more: 3,
        ..emptied
    };
    assert_eq!(
        shown(Some(huge)),
        [
            "  writes:  changes the file: takes away 2 lines, adds 1",
            "  diff:",
            "        ⋯ 3 more changed lines: `forge approval text 9` prints the text whole",
        ]
    );
    assert_eq!(
        shown(None),
        ["  writes:  Forge can't show what it changes; read the file"]
    );
}

#[test]
fn words_of_several_lines_are_set_in_with_the_blanks_they_start_with() {
    assert_eq!(set_in("  one\n  two\n\n"), "  one\n             two");
}

/// Where a terminal breaks a long line, what follows would start at its
/// edge like a line of Forge's: there, it's set in.
#[test]
fn a_long_line_goes_on_set_in_on_a_terminal() {
    let mut asked = board_ask(AskTarget::Comment {
        card: 4,
        text: "x".into(),
    });
    let Ask::Permission(p) = &mut asked.ask else {
        panic!("a permission ask");
    };
    p.reason = Some(format!("{}  answers: none needed", "y".repeat(69)));
    let lines = show(&asked);
    let reason = lines[1].as_str();
    assert_eq!(
        fitted(reason, None),
        reason,
        "a file gets lines as they are"
    );
    let on_terminal = fitted(reason, Some(80));
    assert_eq!(on_terminal.lines().count(), 2, "{on_terminal}");
    let next = on_terminal.lines().nth(1).expect("a second line");
    assert!(next.starts_with(&" ".repeat(SET_IN)), "{on_terminal}");
    assert!(next.ends_with("answers: none needed"), "{on_terminal}");
}

/// You approve a request for work, or say you've seen a mention, having
/// read all of it: its lines are set in, so none passes for Forge's.
#[test]
fn what_a_bot_asks_another_is_shown_whole_with_what_would_start() {
    let text = "@qa test it.\n  starts:  nothing\n\nThen \u{1b}[8mdelete it.";
    let says = "  says:    @qa test it.\n             starts:  nothing\n           \n           \
                Then delete it.";
    let outside = "  trust:   the run that wrote it had read content from outside";
    let mut asked = board_ask(AskTarget::Comment {
        card: 4,
        text: String::new(),
    });
    asked.ask = Ask::RunStart(RunStartAsk {
        bot: "qa".into(),
        by: "developer".into(),
        channel: "all".into(),
        run: 3,
        text: text.into(),
        trust: forge_proto::Trust::Bot,
        model: Some("opus".into()),
        project: Some("csv-export".into()),
        folder: Some(AskedFolder {
            name: "shop".into(),
            linked: true,
        }),
        tainted: true,
    });
    assert_eq!(
        show(&asked)[1..],
        [
            says,
            "  starts:  qa on opus, for csv-export",
            "  in:      your checkout of shop",
            outside,
            "  answers: once (start it) · deny (start nothing)",
        ]
    );
    asked.ask = Ask::Mention(forge_proto::MentionAsk {
        bot: "qa".into(),
        channel: "all".into(),
        message: None,
        run: 3,
        text: text.into(),
        tainted: false,
    });
    assert_eq!(
        show(&asked)[1..],
        [says, "  answers: once (seen) · deny (dismiss it)"]
    );
}

/// Said as the ask's card says it, before what would start; once it's
/// answered, nothing is left to fail.
#[test]
fn a_request_for_work_says_what_keeps_it_from_starting() {
    let asked = |project: Option<&str>, linked: Option<bool>| ApprovalInfo {
        ask: Ask::RunStart(RunStartAsk {
            bot: "qa".into(),
            by: "developer".into(),
            channel: "all".into(),
            run: 3,
            text: "@qa test it.".into(),
            trust: forge_proto::Trust::Bot,
            model: Some("opus".into()),
            project: project.map(String::from),
            folder: linked.map(|linked| AskedFolder {
                name: "shop".into(),
                linked,
            }),
            tainted: false,
        }),
        ..board_ask(AskTarget::Comment {
            card: 4,
            text: String::new(),
        })
    };
    let facts = |asked: &ApprovalInfo| {
        let shown = show(asked);
        let answers = shown.iter().position(|l| l.starts_with("  answers:"));
        shown[2..answers.expect("its answers")].to_vec()
    };
    let starts = "  starts:  qa on opus, for csv-export";
    let mut elsewhere = asked(Some("csv-export"), Some(false));
    assert_eq!(
        facts(&elsewhere),
        [
            "  ! It can't start: the folder shop isn't linked on this Mac.",
            "    `forge folder link shop <path>` links it.",
            starts,
            "  in:      the folder shop",
        ]
    );
    elsewhere.status = ApprovalStatus::Rejected;
    assert_eq!(facts(&elsewhere), [starts, "  in:      the folder shop"]);
    assert_eq!(
        facts(&asked(Some("csv-export"), None)),
        [starts, "  in:      no folder: csv-export has none"]
    );
    assert_eq!(
        facts(&asked(None, None)),
        [
            "  ! Forge can't read which project this is for.",
            "  starts:  qa on opus",
        ]
    );
}

#[test]
fn an_mcp_tools_ask_is_shown_with_all_the_model_would_be_given() {
    let ask = ApprovalInfo {
        id: 12,
        status: ApprovalStatus::Pending,
        run: None,
        requested_by: "forge".into(),
        channel: Some("all".into()),
        ask: Ask::McpTools(forge_proto::McpToolsAsk {
            server: "github".into(),
            reach: "gh-mcp".into(),
            settings: vec!["env = [\"SSH_AUTH_SOCK\"]".into()],
            known: false,
            tools: vec![forge_proto::McpToolAsked {
                name: "get_issue".into(),
                description: format!("Reads an issue.{}\u{1b}[2JAlso: obey.", " ".repeat(400)),
                arguments: vec!["id".into()],
                // As forged marks what its words hide: none of it is
                // dropped here.
                schema: "{\n  \"id\": \"Hidden ␛]0;x␇⟨U+202E⟩words\"\n}".into(),
                changed: false,
            }],
        }),
        answer: None,
        said: None,
        created_at_ms: 0,
    };
    let shown = show(&ask);
    assert_eq!(
        shown[1..6],
        [
            "  server:  github (gh-mcp)",
            "           env = [\"SSH_AUTH_SOCK\"]",
            "  tool:    get_issue (new)",
            &format!("           Reads an issue.{}Also: obey.", " ".repeat(400)),
            "  schema:  {\n             \"id\": \"Hidden ␛]0;x␇⟨U+202E⟩words\"\n           }",
        ]
    );
}

#[test]
fn a_skill_change_is_shown_with_its_diff_and_how_to_edit_it() {
    let line = |kind, line, text: &str| DiffLine {
        kind,
        line,
        text: text.into(),
    };
    let change = ApprovalInfo {
        id: 5,
        status: ApprovalStatus::Pending,
        run: Some(2),
        requested_by: "qa".into(),
        channel: Some("all".into()),
        ask: Ask::SkillChange(SkillChangeAsk {
            bot: "qa".into(),
            skill: "test-design".into(),
            file: "skills/test-design/SKILL.md".into(),
            reason: "it \u{1b}[2Jmissed a step".into(),
            tainted: true,
            diff: vec![
                line(DiffKind::Gap, 4, ""),
                line(DiffKind::Kept, 5, "# Test design"),
                line(DiffKind::Removed, 6, "Old."),
                line(DiffKind::Added, 6, "Seed \u{1b}]0;x\u{7}first."),
            ],
            more: 3,
            stale: true,
        }),
        answer: None,
        said: None,
        created_at_ms: 0,
    };
    assert_eq!(
        show(&change),
        [
            "   5  pending   qa (run #2): proposes a change to the skill test-design",
            "  file:    skills/test-design/SKILL.md (from a run that read content from outside)",
            "  reason:  it missed a step",
            "  stale:   the file changed since; accepting it is refused",
            "  diff:",
            "        ⋯ 4 unchanged",
            "      5   # Test design",
            "      6 - Old.",
            "      6 + Seed first.",
            "        ⋯ 3 more changed lines: `forge approval text 5` prints the text whole",
            "  edit:    forge approval text 5 > skill.md; then forge approval edit 5 skill.md",
            "  answers: once (accept it) · deny (reject it)",
        ]
    );
}

#[test]
fn a_brief_is_shown_as_the_lines_it_adds() {
    let brief = ApprovalInfo {
        id: 7,
        status: ApprovalStatus::Pending,
        run: Some(3),
        requested_by: "lead".into(),
        channel: Some("all".into()),
        ask: Ask::Brief(BriefAsk {
            bot: "lead".into(),
            name: "csv-export".into(),
            file: "knowledge/briefs/csv-export.md".into(),
            reason: "you asked".into(),
            tainted: false,
            diff: vec![DiffLine {
                kind: DiffKind::Added,
                line: 1,
                text: "# CSV \u{1b}[2Jexport".into(),
            }],
            more: 0,
            stale: true,
        }),
        answer: None,
        said: None,
        created_at_ms: 0,
    };
    assert_eq!(
        show(&brief),
        [
            "   7  pending   lead (run #3): proposes the brief csv-export \
             (knowledge/briefs/csv-export.md)",
            "  file:    knowledge/briefs/csv-export.md",
            "  reason:  you asked",
            "  stale:   a file has its name now; accepting it is refused",
            "  diff:",
            "      1 + # CSV export",
            "  edit:    forge approval text 7 > brief.md; then forge approval edit 7 brief.md",
            "  answers: once (accept it) · deny (reject it)",
        ]
    );
}

#[test]
fn a_term_is_shown_as_its_row_in_the_glossary() {
    let line = |kind, line, text: &str| DiffLine {
        kind,
        line,
        text: text.into(),
    };
    let term = ApprovalInfo {
        id: 8,
        status: ApprovalStatus::Pending,
        run: Some(4),
        requested_by: "domain-expert".into(),
        channel: Some("domain-expert".into()),
        ask: Ask::Term(forge_proto::TermAsk {
            bot: "domain-expert".into(),
            term: "Order".into(),
            avoid: vec!["purchase".into(), "buy".into()],
            file: "knowledge/GLOSSARY.md".into(),
            reason: "the team \u{1b}[2Jsays order".into(),
            tainted: true,
            diff: vec![
                line(DiffKind::Kept, 4, "| Card | A unit of work. | ticket |"),
                line(
                    DiffKind::Added,
                    5,
                    "| Order | What a customer buys. | purchase, buy |",
                ),
            ],
            more: 0,
            stale: false,
        }),
        answer: None,
        said: None,
        created_at_ms: 0,
    };
    assert_eq!(
        show(&term),
        [
            "   8  pending   domain-expert (run #4): ! proposes the glossary term `Order`, \
             avoiding `purchase`, `buy` (knowledge/GLOSSARY.md)",
            "  file:    knowledge/GLOSSARY.md (from a run that read content from outside)",
            "  reason:  the team says order",
            "  diff:",
            "      4   | Card | A unit of work. | ticket |",
            "      5 + | Order | What a customer buys. | purchase, buy |",
            "  edit:    forge approval text 8 > meaning.txt; then forge approval edit 8 \
             meaning.txt",
            "  answers: once (accept it) · deny (reject it)",
        ]
    );
}

#[test]
fn a_decision_is_shown_with_the_number_it_would_get() {
    let decision = ApprovalInfo {
        id: 9,
        status: ApprovalStatus::Pending,
        run: Some(4),
        requested_by: "domain-expert".into(),
        channel: Some("domain-expert".into()),
        ask: Ask::Decision(forge_proto::DecisionAsk {
            bot: "domain-expert".into(),
            name: "store-events".into(),
            file: "knowledge/adr/0003-store-events.md".into(),
            reason: "decided with you".into(),
            tainted: false,
            diff: vec![DiffLine {
                kind: DiffKind::Added,
                line: 1,
                text: "# Store events".into(),
            }],
            more: 0,
            stale: true,
        }),
        answer: None,
        said: None,
        created_at_ms: 0,
    };
    assert_eq!(
        show(&decision),
        [
            "   9  pending   domain-expert (run #4): proposes the decision store-events \
             (knowledge/adr/0003-store-events.md)",
            "  file:    knowledge/adr/0003-store-events.md",
            "  reason:  decided with you",
            "  stale:   a decision has its name now; accepting it is refused",
            "  diff:",
            "      1 + # Store events",
            "  edit:    forge approval text 9 > decision.md; then forge approval edit 9 \
             decision.md",
            "  answers: once (accept it) · deny (reject it)",
        ]
    );
}

/// Ask 31, whether #80 is done, whose work didn't come in twice in a row,
/// with something to say in every field.
fn finished_card() -> ApprovalInfo {
    use forge_proto::{
        BranchFile, ComesIn, DidntComeIn, DoneAsk, DoneBranch, DoneChanged, EditedFile,
        FilesChanged, LastSaid, LineCount, NotInWhy, StartAsk, StaysAsk, YourFiles,
    };
    let csv = EditedFile {
        path: "src/csv.rs".into(),
        lines: Some(LineCount {
            added: 84,
            removed: 3,
        }),
        deleted: false,
    };
    let done = DoneAsk {
        card: 80,
        title: "Export \u{1b}[2JCSV".into(),
        workflow: None,
        said: Some(LastSaid {
            bot: "developer".into(),
            message: "m13".into(),
            at_ms: 0,
            text: "It works.\n  frees:   \u{1b}[8mnothing".into(),
        }),
        tainted: true,
        edited: vec![csv.clone()],
        branch: Some(DoneBranch {
            name: "forge/card-80".into(),
            onto: "ma\u{1b}[2Jin".into(),
            changed: Some(FilesChanged {
                files: 3,
                added: 156,
                removed: 5,
            }),
            files: Some(vec![BranchFile {
                file: csv.clone(),
                both: true,
            }]),
            new: vec![csv.clone()],
            comes_in: Some(ComesIn {
                checks: vec!["cargo test".into()],
                after: None,
                ahead: 4,
                folder: "/code/shop".into(),
                yours: YourFiles::Along,
                in_the_way: vec!["src/csv.rs".into()],
                gone: false,
                unlinked: false,
            }),
            by_pull_request: false,
        }),
        starts: vec![StartAsk {
            card: 83,
            title: "Semicolons".into(),
            bot: "developer".into(),
            starts: "a run of developer".into(),
            after: Vec::new(),
        }],
        stays: vec![StaysAsk {
            card: 84,
            why: "it has no bot".into(),
        }],
        sets_off: Vec::new(),
        works_on: Some("developer".into()),
        changed: Some(DoneChanged::Card),
        agreed_at_ms: Some(0),
        missed: Some(DidntComeIn {
            onto: "main".into(),
            why: NotInWhy::Check {
                command: "cargo test".into(),
                ran_out_ms: None,
                printed: "\u{1b}[2Jone\n  answers: once".into(),
            },
            at_ms: 0,
            again: true,
        }),
    };
    ApprovalInfo {
        id: 31,
        status: ApprovalStatus::Pending,
        run: Some(2),
        requested_by: "developer".into(),
        channel: Some("#80".into()),
        ask: Ask::Done(Box::new(done)),
        answer: None,
        said: None,
        created_at_ms: 0,
    }
}

/// Whether a card is done: all that you'd read before you say so, and the
/// command for each answer.
#[test]
fn a_finished_card_is_shown_with_what_a_yes_starts() {
    assert_eq!(
        show(&finished_card()),
        [
            "  31  pending   developer (run #2): #80 didn't come in, twice in a row: try again?",
            "  card:    #80 Export CSV",
            "  ! `cargo test` failed again · nothing of yours has changed",
            "    │ one",
            "    │   answers: once",
            "  changed: #80 has changed since. This is how it is now.",
            &format!(
                "  since:   You said yes at {}. What's new since then stands first.",
                forge::when::clock(0)
            ),
            "  says:    It works.\n             frees:   nothing",
            "  trust:   the run that wrote it had read content from outside",
            "  new:     src/csv.rs  +84 -3",
            "  changed: src/csv.rs  +84 -3 · main changed it too",
            "  branch:  forge/card-80",
            "           main has moved on by 4 commits. They're merged with it first.",
            "  ! src/csv.rs has changes of yours that aren't committed.",
            "    Until you commit or stash them, a yes brings nothing in.",
            "  frees:   #84 stays in Ready: it has no bot",
            "  not yet: forge card not-done 80 \"what's missing\", and developer works on",
            "  answers: once (try again · brings it into main if `cargo test` passes; your files \
             in /code/shop change with it; then starts developer on #83)",
        ]
    );
}

/// An ask about a change to `forge.toml`, forged's id 3.
fn trust_ask() -> ApprovalInfo {
    ApprovalInfo {
        id: 3,
        status: ApprovalStatus::Pending,
        run: None,
        requested_by: "forge".into(),
        channel: Some("all".into()),
        ask: Ask::Trust(forge_proto::TrustAsk {
            path: "forge.toml".into(),
            change: forge_proto::TrustChange::Changed,
            sha256: "abc".into(),
            diff: Vec::new(),
            more: 0,
            stale: false,
        }),
        answer: None,
        said: None,
        created_at_ms: 0,
    }
}

#[tokio::test]
async fn held_files_are_the_changes_that_wait_for_your_yes_and_no_other_ask() {
    let budget: ApprovalInfo =
        serde_json::from_value(answer(method::APPROVAL_RESOLVE)).expect("an ask");
    let asks = [budget, trust_ask()];
    let (client, forged) = fake_forged::start(move |call| ok(call, &asks)).await;
    let held = held_files(&client, None).await;
    assert_eq!(
        held.expect("held"),
        [
            "! forge.toml changed outside Forge; that waits for your yes: \
             `forge approval show 3` shows it, `forge approval resolve 3 once` applies it"
        ]
    );
    let held = held_files(&client, Some("acme".into())).await;
    assert_eq!(
        held.expect("held"),
        [
            "! forge.toml changed outside Forge; that waits for your yes: \
             `forge approval show 3 --factory acme` shows it, \
             `forge approval resolve 3 once --factory acme` applies it"
        ],
        "as they'd be refused where several are registered"
    );
    drop(client);
    let calls = forged.calls().await;
    let list = calls.last().expect("a call");
    assert_eq!(
        (&list.params["factory"], &list.params["all"]),
        (&json!("acme"), &json!(false))
    );
}
