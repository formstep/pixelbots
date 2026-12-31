//! Screens as text, for the tests of every view, and what holds for all of
//! them at every size.

use super::*;
use crate::replies::tests::piece;
use crate::tui::activity::tests::{call, called, event};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{Msg, Part};
use crate::tui::keys::asks::tests::{ask, budget_ask, show, trust_ask};
use crate::tui::keys::tests::run;
use crate::tui::projects::tests::{listed, project, shop};
use crate::tui::spots::Target;
use forge_proto::{
    Ask, BotInfo, BotStatus, Face, Keep, RunDelta, RunDetail, RunStatus, StepInfo, StepKind,
    StepStatus,
};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::layout::Position;

pub(crate) fn buffer(app: &App, t: &Theme, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw_in(f, app, t)).unwrap();
    terminal.backend().buffer().clone()
}

pub(crate) fn screen(app: &App, width: u16, height: u16) -> String {
    buffer(app, &Theme::color(), width, height)
        .content()
        .chunks(usize::from(width))
        .map(|row| {
            row.iter()
                .map(ratatui::buffer::Cell::symbol)
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The row the sidebar and the header stand on in a terminal `height` tall:
/// under a blank one if it has the room.
pub(crate) fn first_row(height: u16) -> usize {
    usize::from(height >= super::TALL)
}

/// What of a drawn row is right of the sidebar, where that's beside it.
pub(crate) fn beside(row: &str) -> &str {
    let edge = row.char_indices().nth(usize::from(sidebar::WIDTH));
    let edge = edge.filter(|(_, c)| "│├".contains(*c));
    edge.map_or(row, |(at, c)| &row[at + c.len_utf8()..])
}

/// Where the cursor is in `app` drawn `width` by `height`, if it shows
/// one.
pub(crate) fn cursor(app: &App, width: u16, height: u16) -> Option<Position> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|f| draw_in(f, app, &Theme::color())).unwrap();
    // Hidden, it stays where it began, and nothing is written there.
    let at = terminal.get_cursor_position().unwrap();
    (at != Position::ORIGIN).then_some(at)
}

/// Where the composer is in `app` drawn `width` by `height`, if it has
/// one: the text and padding, excluding the clickable prompt mark.
pub(crate) fn composer_area(app: &App, width: u16, height: u16) -> Option<Rect> {
    buffer(app, &Theme::color(), width, height);
    let its = |at: &Position| matches!(app.spots.at(*at), Some(Target::Composer { text, .. }) if at.x >= text.x);
    let cells: Vec<Position> = Rect::new(0, 0, width, height)
        .positions()
        .filter(its)
        .collect();
    let (first, last) = (cells.first()?, cells.last()?);
    let (wide, tall) = (last.x - first.x + 1, last.y - first.y + 1);
    Some(Rect::new(first.x, first.y, wide, tall))
}

/// The words of a drawn page on one line, however they wrapped: those
/// right of the sidebar, and of the page's list where that has some
/// beside it.
pub(crate) fn flat(text: &str) -> String {
    let text = text.lines().map(beside).collect::<Vec<_>>().join("\n");
    let rows = text.lines().skip_while(|row| row.trim().is_empty());
    let under = rows.clone().nth(2).unwrap_or_default();
    let edge = under.chars().position(|c| c == '│');
    let right = |row: &'_ str| -> usize {
        let at = edge.and_then(|edge| row.char_indices().nth(edge));
        at.filter(|(_, c)| *c == '│').map_or(0, |(at, _)| at)
    };
    let rows = text.lines().map(|row| &row[right(row)..]);
    let words: Vec<&str> = rows
        .flat_map(|row| row.split(|c: char| c.is_whitespace() || "│├┬┴─".contains(c)))
        .filter(|w| !w.is_empty())
        .collect();
    words.join(" ")
}

/// The face the design (card #195) gives a made-up factory's bot; another has
/// the first.
pub(crate) fn face_of(id: &str) -> Face {
    let (shape, hue) = match id {
        "lead" => (9, 0),
        "designer" => (4, 1),
        "developer" => (3, 4),
        "mobile" => (10, 2),
        "qa" => (5, 3),
        "reviewer" => (2, 5),
        "ios-developer" => (1, 2),
        _ => (0, 0),
    };
    Face { shape, hue }
}

pub(crate) fn bot(id: &str, status: BotStatus, run: Option<u64>) -> BotInfo {
    BotInfo {
        id: id.into(),
        name: id.into(),
        description: "writes and fixes the code".into(),
        face: face_of(id),
        status,
        standing: crate::tui::stands::bot(status),
        run,
        card: None,
        notes: 0,
        proposes_projects: id == "lead",
        proposes_bots: id == "lead",
    }
}

/// developer at work, qa and Travis, who leads, with `shop` the one
/// project.
pub(super) fn app() -> App {
    let mut app = App::default();
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    app.update(listed(vec![shop(&["developer", "qa"])]));
    let travis = BotInfo {
        name: "Travis".into(),
        ..bot("lead", BotStatus::Idle, None)
    };
    app.update(Msg::Bots(vec![
        bot("developer", BotStatus::Running, Some(3)),
        bot("qa", BotStatus::Idle, None),
        travis,
    ]));
    app
}

/// The same in `shop`'s chat.
pub(super) fn in_shop() -> App {
    let mut app = app();
    app.open("shop");
    app
}

#[test]
fn an_ask_shows_in_place_with_its_five_answers() {
    let mut app = in_shop();
    app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Waiting)]));
    show(
        &mut app,
        vec![ask(
            7,
            "shop",
            "npx playwright test web/tests/orders.spec.ts \u{1b}[2J; rm -rf build/cache",
            &["npx playwright test …"],
        )],
    );
    for (width, height) in [(80, 24), (90, 26), (164, 40)] {
        let text = screen(&app, width, height);
        let flat = flat(&text);
        assert!(flat.contains("developer wants to run a command"), "{text}");
        assert!(
            !text.contains('\u{1b}'),
            "escapes from a bot never reach the terminal"
        );
        assert!(
            flat.contains("rm -rf build/cache"),
            "the whole command shows:\n{text}"
        );
        assert!(
            flat.contains("in /code/shop reason check the fix as you, on this Mac"),
            "{text}"
        );
        for answer in [
            "1 allow once",
            "2 allow for this run · recommended",
            "3 always allow `npx playwright test …` for developer, on this Mac",
            "4 always allow, and share with the team · proposes developer's bot.toml",
            "n deny",
            "e edit the command first",
        ] {
            assert!(
                flat.contains(answer),
                "{answer} missing at {width}x{height}:\n{text}"
            );
        }
        let footer = text.lines().last().expect("a footer");
        let same = footer.contains("y allow for this run");
        assert!(same == (width > 90), "`2` on the card does it: {footer}");
        let keys = "n deny   e edit   esc back  ";
        assert!(footer.contains(keys), "{footer}");
        let end = "e edit the command first Answer developer's request above";
        assert!(flat.replace("▌ ", "").contains(end), "{text}");
    }
}

#[test]
fn a_capped_ask_offers_only_once_and_deny() {
    let mut app = in_shop();
    let mut capped = ask(7, "shop", "curl x", &["curl …"]);
    if let Ask::Permission(p) = &mut capped.ask {
        p.keep = Keep::OnlyOnce("a factory policy asks each time for `curl x`".into());
    }
    show(&mut app, vec![capped]);
    let flat = flat(&screen(&app, 80, 24));
    assert!(
        flat.contains("only once or deny: a factory policy asks each time"),
        "{flat}"
    );
    for kept in ["this run", "always allow", "share with the team", "1–4"] {
        assert!(!flat.contains(kept), "{kept} isn't offered: {flat}");
    }
}

#[test]
fn chat_fits_80_by_24_with_header_messages_and_footer() {
    let mut app = in_shop();
    app.update(listed(vec![
        project("web", &[]),
        shop(&["developer", "qa"]),
    ]));
    app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Running)]));
    app.update(posted(
        1,
        &message(1, "shop", "you", "you", "fix the build"),
    ));
    app.update(Msg::Delta(RunDelta {
        channel: "shop".into(),
        ..piece("run-1", 0, "On it, looking at")
    }));
    let text = screen(&app, 80, 24);
    let rows: Vec<&str> = text.lines().collect();
    let views = "   shop    board  › chat    about";
    assert_eq!(rows[0], views, "the current one marked, and nothing waits");
    assert!(text.contains("fix the build"));
    assert!(text.contains("developer  ● writing\n"), "{text}");
    assert!(!text.contains("run #"), "run numbers are details: {text}");
    assert!(text.contains("On it, looking at▍"));
    let asks = "\n ❯ Write to shop · @ a bot · / commands\n";
    assert!(text.contains(asks), "{text}");
    let keys = "   ⏎ send to shop   ^c stop run   esc then ←/→ view  ";
    assert!(
        rows[23].starts_with(keys) && rows[23].ends_with("  ● Forge is on"),
        "a narrow footer has its keys, then the state: {}",
        rows[23]
    );
    app.update(Msg::Resized {
        width: 180,
        height: 40,
    });
    let wide = screen(&app, 180, 40);
    let all = "   ⏎ send to shop   ^c stop run   esc then ↑/↓ project or bot, ←/→ view  ";
    let wide_footer = wide.lines().last().unwrap();
    assert!(wide_footer.starts_with(all), "{wide}");
    app.switch_details();
    let text = screen(&app, 80, 24);
    assert!(text.contains("developer  ● writing · run #1"), "{text}");
}

#[test]
fn the_tui_paints_its_own_background_unless_color_is_off() {
    let mut chat = app();
    chat.update(posted(1, &message(1, "all", "you", "you", "fix the build")));
    show(
        &mut chat,
        vec![ask(7, "all", "cargo test", &["cargo test"])],
    );
    let mut runs = app();
    runs.open_part(Part::Runs);
    runs.update(Msg::Runs(vec![run(1, "all", RunStatus::Interrupted)]));
    let board = crate::tui::keys::project::tests::on_board();
    for app in [&chat, &runs, &board] {
        let colored = buffer(app, &Theme::color(), 120, 32);
        assert!(
            colored.content().iter().all(|c| c.bg != Color::Reset),
            "no cell is left to the terminal's theme"
        );
        let plain = buffer(app, &Theme::plain(), 120, 32);
        assert!(
            plain
                .content()
                .iter()
                .all(|c| c.bg == Color::Reset && c.fg == Color::Reset),
            "NO_COLOR sets no color at all"
        );
    }
}

#[test]
fn a_bots_message_has_its_avatar_its_run_and_what_it_did() {
    let mut app = in_shop();
    app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Running)]));
    let mut first = message(10, "shop", "developer", "bot", "I'll run the tests.");
    first.run_id = Some("r1".into());
    let mut second = message(30, "shop", "developer", "bot", "Fixed.");
    second.run_id = Some("r1".into());
    app.update(posted(10, &first));
    app.update(posted(30, &second));
    app.update(Msg::Activity(vec![
        called(1, 20, "r1", "run_command", "cargo test"),
        called(2, 40, "r1", "read_file", "src/lib.rs"),
    ]));
    app.switch_details();
    let drawn = screen(&app, 120, 32);
    let text: Vec<&str> = drawn.lines().map(beside).collect();
    let text = text.join("\n");
    let rows: Vec<&str> = text.lines().collect();
    let at = |needle: &str| rows.iter().position(|r| r.contains(needle)).unwrap();
    assert!(text.contains("\n   ▚▄▞ developer "), "{text}");
    assert!(text.contains("\n     │ I'll run the tests."), "{text}");
    assert!(text.contains(" · run #1"), "{text}");
    assert!(text.contains("\n       run      cargo test"), "{text}");
    assert!(
        at("run      cargo test") < at("Fixed.") && at("Fixed.") < at("read     src/lib.rs"),
        "each call is under the message before it:\n{text}"
    );
}

#[test]
fn notices_are_one_muted_line_and_a_card_isnt_repeated() {
    let mut app = in_shop();
    let asked = "developer asks to run `cargo test` (reason: check the fix). It waits for \
                 your answer: in the TUI, or `forge approval show 7`, then `forge \
                 approval resolve 7 once|deny` (only once: it's a test).";
    let mut notice = message(1, "shop", "forge", "forge", asked);
    notice.run_id = Some("r1".into());
    notice.approval = Some(forge_proto::ApprovalNotice::Asks {
        id: 7,
        what: "developer asks to run `cargo test`".into(),
    });
    app.update(posted(1, &notice));
    show(
        &mut app,
        vec![ask(7, "shop", "cargo test", &["cargo test"])],
    );
    let text = screen(&app, 120, 32);
    assert!(!text.contains("forge approval resolve"), "{text}");
    assert!(!text.contains("asks to run"), "the card says it: {text}");

    let mut answer = message(
        2,
        "shop",
        "forge",
        "forge",
        "You allowed `cargo test` once.",
    );
    answer.run_id = Some("r1".into());
    answer.approval = Some(forge_proto::ApprovalNotice::Answers { id: 7 });
    app.update(posted(2, &answer));
    app.update(Msg::Asks(Vec::new()));
    app.update(Msg::Answered {
        id: 7,
        reply: Ok(()),
    });
    let text = screen(&app, 120, 32);
    assert!(text.contains(" · you allowed `cargo test` once"), "{text}");
    assert!(
        !text.contains("asks to run"),
        "one line for ask and answer:\n{text}"
    );
    assert!(!text.contains("is approved"), "{text}");

    // Once forged says it was a plain yes, only the details show it.
    let how = forge_proto::Ending::Answered {
        answer: forge_proto::GrantScope::Once,
        edited: false,
    };
    let kind = forge_proto::ApprovalKind::Permission;
    let ended = forge_proto::AskEnded {
        kind,
        command: true,
        how,
    };
    app.asks.have_ended([(7, ended)]);
    let text = screen(&app, 120, 32);
    assert!(!text.contains("you allowed"), "{text}");
    app.switch_details();
    let text = screen(&app, 120, 32);
    assert!(text.contains(" · you allowed `cargo test` once"), "{text}");
}

#[test]
fn a_shell_command_shows_in_a_block_with_how_it_ended() {
    let mut app = app();
    let ran = message(
        1,
        "all",
        "you",
        "shell",
        "$ cargo test\nrunning 1 test\n[exit code 101]",
    );
    app.update(posted(1, &ran));
    let text = screen(&app, 120, 32);
    assert!(text.contains("· ! shell"), "{text}");
    assert!(text.contains("▌ $ cargo test"), "{text}");
    assert!(text.contains("  │ running 1 test"), "{text}");
    assert!(text.contains("exit 101"), "{text}");
    assert!(!text.contains("[exit code"), "{text}");
}

/// Once it's known that nothing was said the page says that, where it said
/// that it loads, unless an ask or a bot at work stands there.
#[test]
fn an_empty_chat_says_who_reads_what_you_write() {
    let mut app = app();
    for (chat, views, asks) in [
        (
            "all",
            "› chat activity used knowledge settings",
            "Write to lead · @ another bot · / commands",
        ),
        (
            "shop",
            "board › chat about",
            "Write to shop · @ a bot · / commands",
        ),
    ] {
        app.open(chat);
        let says = |app: &mut App, says: &str| {
            let (width, height) = (120, 32);
            app.update(Msg::Resized { width, height });
            let text = flat(&screen(app, width, height));
            let all = format!("{views} {says} ❯ {asks}").replace("  ", " ");
            assert!(text.starts_with(&all), "{says:?}: {text}");
        };
        let row_of = |app: &mut App, says: &str| {
            let (width, height) = (80, 24);
            app.update(Msg::Resized { width, height });
            let text = screen(app, 80, 24);
            let at = text.lines().position(|line| line.starts_with(says));
            at.unwrap_or_else(|| panic!("no {says:?}: {text}"))
        };
        // The factory's chat is the lead's own, so its face looks around in
        // the columns before the word.
        let loads = if chat == "all" {
            "   ▟█▙ loading…"
        } else {
            "       loading…"
        };
        says(&mut app, loads.trim_start());
        let loaded_at = row_of(&mut app, loads);
        assert_eq!(loaded_at, 2, "right under the header");
        crate::tui::messages::tests::none_said(&mut app, chat);
        let nothing = match chat {
            "all" => "Say what you want, and lead proposes the work and the bots for it.",
            _ => "Nothing here yet.",
        };
        says(&mut app, nothing);
        let begins = format!("       {}", &nothing[..16]);
        assert_eq!(row_of(&mut app, &begins), loaded_at);

        app.update(Msg::Runs(vec![run(1, chat, RunStatus::Running)]));
        says(&mut app, "");
        app.update(Msg::Runs(Vec::new()));
        show(&mut app, vec![ask(7, chat, "cargo test", &["cargo test"])]);
        let text = screen(&app, 120, 32);
        let says = text.contains(&nothing[..16]);
        assert_eq!(says, chat == "all", "its asks stand on Waiting: {text}");
        app.update(Msg::Asks(Vec::new()));
    }
}

#[test]
fn a_bar_is_a_background_with_no_character_on_it() {
    let mut app = in_shop();
    app.update(posted(1, &message(1, "shop", "developer", "bot", "Done.")));
    app.update(posted(2, &message(2, "shop", "you", "you", "Thanks.")));
    let marked = buffer(&app, &Theme::color(), 120, 32);
    let mut shown = marked.clone();
    solid(&mut shown);
    let mut bars = 0;
    let cells = marked.content().iter().zip(shown.content());
    for (at, (before, after)) in cells.enumerate() {
        assert_eq!((before.fg, before.bg), (after.fg, after.bg));
        // The sidebar's edge is drawn as a bar is.
        if at % 120 == usize::from(sidebar::WIDTH) && "│├".contains(before.symbol()) {
            assert_eq!(after.symbol(), " ", "a line of its own background");
            continue;
        }
        if "│▌".contains(before.symbol()) {
            bars += 1;
            assert_eq!(after.symbol(), " ", "a line of its own background");
        } else {
            assert_eq!(after.symbol(), before.symbol(), "nothing else goes");
        }
    }
    assert_eq!(bars, 3, "a bot's bar, and yours beside your name too");
    let plain = buffer(&app, &Theme::plain(), 120, 32);
    let mut kept = plain.clone();
    solid(&mut kept);
    assert_eq!(plain, kept, "without color the characters are all there is");
}

pub(crate) fn step(
    n: u32,
    kind: StepKind,
    tool: Option<&str>,
    summary: &str,
    status: StepStatus,
) -> StepInfo {
    StepInfo {
        n,
        kind,
        tool: tool.map(String::from),
        status,
        started_at_ms: 0,
        finished_at_ms: None,
        summary: Some(summary.into()),
        secrets: Vec::new(),
    }
}

/// A run's three steps: one finished, one failed, one whose outcome is
/// unknown.
pub(crate) fn detail(run: &forge_proto::RunSummary) -> RunDetail {
    RunDetail {
        run: run.clone(),
        steps: vec![
            step(
                1,
                StepKind::ModelCall,
                None,
                "Claude Code (sonnet)",
                StepStatus::Finished,
            ),
            step(
                2,
                StepKind::ToolCall,
                Some("run_command"),
                "run_command cargo test\u{1b}[2J",
                StepStatus::Failed,
            ),
            step(
                3,
                StepKind::ToolCall,
                Some("write_file"),
                "write_file src/lib.rs",
                StepStatus::Unknown,
            ),
        ],
        config_snapshot: "a1c4e02".into(),
        workspace: Some("/code/shop".into()),
        said: None,
    }
}

#[test]
fn a_budget_ask_shows_what_going_on_grants() {
    let mut app = in_shop();
    show(&mut app, vec![budget_ask(5, "shop")]);
    let text = screen(&app, 90, 24);
    assert!(
        flat(&text).contains("developer reached its tool-call budget (2 calls) · run #1"),
        "{text}"
    );
    assert!(text.contains("y  go on with 2 more tool calls"), "{text}");
    assert!(text.contains("n  stop the run"), "{text}");
}

#[test]
fn a_trust_ask_says_which_file_and_what_each_key_does() {
    let mut app = in_shop();
    show(
        &mut app,
        vec![trust_ask(6, forge_proto::TrustChange::Deleted)],
    );
    let text = screen(&app, 90, 24);
    assert!(
        flat(&text).contains("bots/developer/bot.toml was deleted outside Forge"),
        "{text}"
    );
    assert!(text.contains("y  accept the deletion"), "{text}");
    assert!(text.contains("n  keep it"), "{text}");
}

#[test]
fn the_log_tab_shows_events_in_words() {
    let mut app = app();
    app.open_part(Part::Runs);
    app.factory.part = Part::Log;
    assert!(screen(&app, 80, 24).contains("Loading the log"));
    let failed = forge_proto::ToolCalled {
        run: 3,
        status: forge_proto::StepStatus::Failed,
        ..call("r3", "run_command", "cargo test")
    };
    let tool = event(9, 0, &failed);
    let granted = forge_proto::EventRecord {
        seq: 10,
        kind: "run.granted".into(),
        data: serde_json::json!({
            "run_id": "r3",
            "grant": r#"{"kind":"files","op":"read","mode":"always"}"#,
        }),
        ..tool.clone()
    };
    app.update(Msg::Log {
        search: String::new(),
        events: vec![tool, granted],
    });
    let text = screen(&app, 90, 24);
    assert!(
        text.contains("tool.called         run #3        run cargo test · failed"),
        "{text}"
    );
    assert!(
        text.contains("run.granted         run #3        may read files for the rest"),
        "{text}"
    );
    assert!(!text.contains('{'), "no JSON: {text}");
    app.log.typing = Some("cargo".into());
    assert!(screen(&app, 90, 24).contains("find: cargo▍"));
}
