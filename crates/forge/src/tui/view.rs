//! Drawing the TUI from its state (spec §17): a header, the screen, a footer
//! with the keys valid right now. Nothing here changes state. Each screen
//! and each part every screen shares has its own module.

mod ask;
mod automations;
mod avatar;
mod board;
mod card;
mod chat;
mod chrome;
#[cfg(test)]
mod drawn;
mod files;
mod first_launch;
mod install;
mod log;
mod memory;
mod palette;
mod rows;
mod runs;
mod secrets;
mod settings;
mod sidebar;
mod text;
mod waiting;

use super::app::{App, Screen};
use super::messages::Place;
use super::theme::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};

/// The height from which a screen's parts get blank lines around them, as
/// on the design canvas; a shorter terminal gets every line for content.
const ROOMY: u16 = 30;

/// The card named by the link drawn at `column`, `row` of the chat
/// screen, if one is there.
pub fn card_at(app: &App, column: u16, row: u16) -> Option<u64> {
    let all = Rect::new(0, 0, app.panes.width, app.panes.height);
    let [_, _, body, _, _] = parts(all);
    chat::card_at(app, body, column, row)
}

/// Where scrolling the chat `by` rows ends up, as it's laid out now.
pub fn scroll_chat(app: &App, by: isize) -> chat::Scrolled {
    let all = Rect::new(0, 0, app.panes.width, app.panes.height);
    let [_, _, body, _, _] = parts(all);
    chat::scrolled(app, body, by)
}

/// The chat's place without blank rows above its first one, if it has any.
pub fn without_blanks(app: &App) -> Option<Place> {
    let all = Rect::new(0, 0, app.panes.width, app.panes.height);
    let [_, _, body, _, _] = parts(all);
    chat::without_blanks(app, body)
}

/// `/install`'s form as the chat shows it now: all its rows, and how many
/// the chat has room for. The keys scroll it and know its end by it, so
/// what's read is what was drawn.
pub fn install_window(app: &App) -> (usize, usize) {
    let all = Rect::new(0, 0, app.panes.width, app.panes.height);
    let [_, _, body, _, _] = parts(all);
    chat::install_window(app, body)
}

/// The header and its rule, the screen's body, the footer's rule and the
/// footer.
fn parts(area: Rect) -> [Rect; 5] {
    Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(area)
}

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    draw_in(frame, app, &Theme::shown(app.settings.colored()));
}

fn draw_in(frame: &mut Frame<'_>, app: &App, t: &Theme) {
    // The TUI's own background, whatever the terminal's theme is.
    let area = frame.area();
    frame.buffer_mut().set_style(area, t.canvas);
    let [header, under, body, over, footer] = parts(area);
    chrome::header(frame, app, t, header, under);
    chrome::footer(frame, app, t, over, footer);
    match app.screen {
        Screen::Chat => chat::chat(frame, app, t, body),
        Screen::Board => board::board(frame, app, t, body),
        Screen::Runs => runs::runs(frame, app, t, body),
        Screen::Files => files::files(frame, app, t, body),
        Screen::Waiting => waiting::waiting(frame, app, t, body),
        Screen::Memory => memory::memory(frame, app, t, body),
        Screen::Settings => settings::settings(frame, app, t, body),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tui::activity::tests::{call, called, event};
    use crate::tui::app::tests::{delta, message, posted};
    use crate::tui::app::{Focus, Msg, RunsTab};
    use crate::tui::keys::asks::tests::{ask, budget_ask, show, trust_ask};
    use crate::tui::keys::tests::run;
    use forge_proto::{
        Ask, BotInfo, BotStatus, ChannelInfo, Keep, RunDetail, RunStatus, StepInfo, StepKind,
        StepStatus, WaitReason,
    };
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;
    use ratatui::style::Color;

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

    /// The words right of the sidebar on one line, however they wrapped.
    pub(crate) fn flat(text: &str) -> String {
        let side = text
            .lines()
            .nth(1)
            .and_then(|rule| rule.chars().position(|c| c == '┬'));
        let words: Vec<&str> = text
            .lines()
            .map(
                |row| match (side, row.char_indices().nth(side.unwrap_or(0))) {
                    (Some(_), Some((at, _))) => &row[at..],
                    _ => row,
                },
            )
            .flat_map(|row| row.split(|c: char| c.is_whitespace() || "│├┬┴─━".contains(c)))
            .filter(|w| !w.is_empty())
            .collect();
        words.join(" ")
    }

    fn bot(id: &str, status: BotStatus, run: Option<u64>) -> BotInfo {
        BotInfo {
            id: id.into(),
            name: id.into(),
            description: "writes and fixes the code".into(),
            status,
            run,
            notes: 0,
        }
    }

    pub(super) fn app() -> App {
        let mut app = App::default();
        app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        });
        app.update(Msg::Project(Some("shop".into())));
        app.update(Msg::Channels(vec![ChannelInfo {
            name: "all".into(),
            members: Vec::new(),
            default_bot: Some("product-owner".into()),
            instructions: None,
        }]));
        app.update(Msg::Bots(vec![
            bot("developer", BotStatus::Running, Some(3)),
            bot("qa", BotStatus::Idle, None),
        ]));
        app
    }

    #[test]
    fn an_ask_shows_in_place_with_its_five_answers() {
        let mut app = app();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Waiting)]));
        show(
            &mut app,
            vec![ask(
                7,
                "all",
                "npx playwright test web/tests/orders.spec.ts \u{1b}[2J; rm -rf build/cache",
                &["npx playwright test …"],
            )],
        );
        for (width, height) in [(80, 24), (90, 26), (164, 40)] {
            let text = screen(&app, width, height);
            let flat = flat(&text);
            assert!(
                flat.contains("developer wants to run a command it isn't allowed yet"),
                "{text}"
            );
            assert!(
                !text.contains('\u{1b}'),
                "escapes from a bot never reach the terminal"
            );
            assert!(
                flat.contains("rm -rf build/cache"),
                "the whole command shows:\n{text}"
            );
            assert!(
                flat.contains("in /code/shop reason: check the fix as you"),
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
            assert!(
                text.contains("  1–4 allow   y allow for this run"),
                "{text}"
            );
            assert!(
                flat.contains("› Answer developer's request above"),
                "{text}"
            );
        }
    }

    #[test]
    fn a_capped_ask_offers_only_once_and_deny() {
        let mut app = app();
        let mut capped = ask(7, "all", "curl x", &["curl …"]);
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
    fn chat_fits_80_by_24_with_header_sidebar_messages_and_footer() {
        let mut app = app();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Running)]));
        app.update(posted(1, &message(1, "all", "you", "you", "fix the build")));
        app.update(delta("On it, looking at"));
        let text = screen(&app, 80, 24);
        let rows: Vec<&str> = text.lines().collect();
        assert!(
            rows[0].starts_with("  forge   chat  board  files  runs  settings"),
            "{}",
            rows[0]
        );
        assert!(
            rows[0].ends_with("◆ 0 waiting   acme / shop"),
            "{}",
            rows[0]
        );
        assert!(
            rows[1].starts_with("──────────━━━━──"),
            "the current screen is underlined: {}",
            rows[1]
        );
        assert!(text.contains("  # all"), "{text}");
        assert!(
            text.contains("# all   @ a bot to ask it, @all for every bot"),
            "{text}"
        );
        assert!(
            text.contains("  ·✢· developer"),
            "at work, spinning: {text}"
        );
        assert!(text.contains("      working"), "{text}");
        assert!(text.contains("   ❋  qa"), "idle, without: {text}");
        assert!(!text.contains("idle"), "a still spark says idle: {text}");
        assert!(text.contains("fix the build"));
        assert!(text.contains("developer  ● writing\n"), "{text}");
        assert!(!text.contains("run #"), "run numbers are details: {text}");
        assert!(text.contains("On it, looking at▍"));
        assert!(
            text.contains("› Ask for something · @ a bot · / commands"),
            "{text}"
        );
        assert!(
            rows[23].starts_with("  ⏎ send   esc screens, channels   ^c stop run  "),
            "a narrow footer keeps the keys the composer doesn't name: {}",
            rows[23]
        );
        let wide = screen(&app, 164, 40);
        let all = "  ⏎ send   esc screens, channels   @ ask a bot   / commands   ! shell   \
                   ^c stop run";
        let wide_footer = wide.lines().last().unwrap();
        assert!(wide_footer.starts_with(all), "{wide}");
        assert!(
            rows[23].ends_with("● Forge is on · 1 bot working"),
            "{}",
            rows[23]
        );
        assert!(
            wide_footer.ends_with("● Forge's background service is running · 1 bot working"),
            "said in full where there's room: {wide_footer}"
        );
        app.switch_details();
        let text = screen(&app, 80, 24);
        assert!(text.contains("      run #3"), "{text}");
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
        runs.screen = Screen::Runs;
        runs.update(Msg::Runs(vec![run(1, "all", RunStatus::Interrupted)]));
        let board = board::tests::on_board();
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
    fn a_narrow_terminal_drops_the_sidebar_and_keeps_the_chat() {
        let mut app = app();
        app.update(posted(1, &message(1, "all", "developer", "bot", "Done.")));
        let text = screen(&app, 60, 20);
        assert!(
            !text.contains('┬') && !text.contains("\n  channels"),
            "{text}"
        );
        assert!(text.contains("# all"), "{text}");
        assert!(
            text.lines()
                .last()
                .unwrap()
                .starts_with("  ⏎ send   esc screens, channels"),
            "how to send and to move stay: {text}"
        );
        assert!(
            text.trim_end().ends_with("● on"),
            "the state in a word: {text}"
        );
        assert!(text.contains("developer"), "{text}");
        assert!(text.contains("Done."), "{text}");
        assert!(text.contains("✢ developer"), "its spark stays: {text}");
    }

    #[test]
    fn a_short_sidebar_gives_each_bot_one_line() {
        let mut app = app();
        let many = (0..9)
            .map(|n| bot(&format!("bot-{n}"), BotStatus::Waiting, None))
            .collect();
        app.update(Msg::Bots(many));
        let text = screen(&app, 120, 24);
        assert!(text.contains("   ✹  bot-8 asking you"), "{text}");
        let tall = screen(&app, 120, 40);
        assert!(tall.contains("   ✹  bot-8  "), "{tall}");
        assert!(tall.contains("      asking you"), "{tall}");
    }

    #[test]
    fn the_sidebar_says_working_or_queued_and_the_run_only_with_details_on() {
        let mut app = app();
        app.update(Msg::Bots(vec![
            bot("developer", BotStatus::Running, Some(3)),
            bot("qa", BotStatus::Queued, Some(4)),
        ]));
        let text = screen(&app, 120, 40);
        assert!(text.contains("      working "), "{text}");
        assert!(text.contains("      queued "), "{text}");
        assert!(!text.contains("run #"), "{text}");
        app.switch_details();
        let text = screen(&app, 120, 40);
        assert!(text.contains("      run #3 "), "{text}");
        assert!(text.contains("      run #4 queued "), "{text}");
    }

    #[test]
    fn the_sidebar_counts_a_bots_waiting_notes() {
        let mut app = app();
        let notes = |mut b: BotInfo, n| {
            b.notes = n;
            b
        };
        app.update(Msg::Bots(vec![
            notes(bot("developer", BotStatus::Running, Some(3)), 2),
            notes(bot("qa", BotStatus::Idle, None), 1),
        ]));
        let text = screen(&app, 120, 40);
        assert!(text.contains("working · 2 notes"), "{text}");
        app.switch_details();
        let text = screen(&app, 120, 40);
        assert!(text.contains("run #3 · 2 notes"), "{text}");
        assert!(
            text.contains("1 note"),
            "an idle bot shows its note: {text}"
        );
    }

    #[test]
    fn a_bots_message_has_its_avatar_its_run_and_what_it_did() {
        let mut app = app();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Running)]));
        let mut first = message(10, "all", "developer", "bot", "I'll run the tests.");
        first.run_id = Some("r1".into());
        let mut second = message(30, "all", "developer", "bot", "Fixed.");
        second.run_id = Some("r1".into());
        app.update(posted(10, &first));
        app.update(posted(30, &second));
        app.update(Msg::Activity(vec![
            called(1, 20, "r1", "run_command", "cargo test"),
            called(2, 40, "r1", "read_file", "src/lib.rs"),
        ]));
        app.switch_details();
        let text = screen(&app, 120, 32);
        let rows: Vec<&str> = text.lines().collect();
        let at = |needle: &str| rows.iter().position(|r| r.contains(needle)).unwrap();
        assert!(text.contains("│   ✢ developer "), "{text}");
        assert!(text.contains("│   │ I'll run the tests."), "{text}");
        assert!(text.contains(" · run #1"), "{text}");
        assert!(text.contains("│     run      cargo test"), "{text}");
        assert!(
            at("run      cargo test") < at("Fixed.") && at("Fixed.") < at("read     src/lib.rs"),
            "each call is under the message before it:\n{text}"
        );
    }

    #[test]
    fn notices_are_one_muted_line_and_a_card_isnt_repeated() {
        let mut app = app();
        let asked = "developer asks to run `cargo test` (reason: check the fix). It waits for \
                     your answer: in the TUI, or `forge approval show 7`, then `forge \
                     approval resolve 7 once|deny` (only once: it's a test).";
        let mut notice = message(1, "all", "forge", "forge", asked);
        notice.run_id = Some("r1".into());
        notice.approval = Some(forge_proto::ApprovalNotice::Asks {
            id: 7,
            what: "developer asks to run `cargo test`".into(),
        });
        app.update(posted(1, &notice));
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        let text = screen(&app, 120, 32);
        assert!(!text.contains("forge approval resolve"), "{text}");
        assert!(!text.contains("asks to run"), "the card says it: {text}");

        let mut answer = message(2, "all", "forge", "forge", "You allowed `cargo test` once.");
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
        assert!(text.contains("  $ cargo test"), "{text}");
        assert!(text.contains("  running 1 test"), "{text}");
        assert!(text.contains("exit 101"), "{text}");
        assert!(!text.contains("[exit code"), "{text}");
    }

    #[test]
    fn a_bot_chat_says_what_the_bot_does() {
        let mut app = app();
        app.open("@developer");
        app.focus = Focus::Navigating;
        let text = screen(&app, 120, 32);
        assert!(
            text.contains("developer   writes and fixes the code"),
            "{text}"
        );
        assert!(
            text.contains("› ·✢· developer"),
            "the cursor's row is marked: {text}"
        );
    }

    #[test]
    fn the_header_marks_the_screen_the_arrows_move_while_you_navigate() {
        let mut app = app();
        let typing = screen(&app, 100, 24);
        assert!(
            typing.starts_with("  forge   chat  board  files  runs"),
            "{typing}"
        );
        app.focus = Focus::Navigating;
        let text = screen(&app, 100, 24);
        assert!(
            text.starts_with("  forge  ‹chat› board  files  runs"),
            "{text}"
        );
        assert!(text.contains("› # all"), "the open chat is marked: {text}");
        assert!(
            text.lines()
                .last()
                .unwrap()
                .starts_with("  ←/→ screens   ↑/↓ channels, bots, waiting   ⏎ or type to write  "),
            "{text}"
        );
        app.screen = Screen::Runs;
        let text = screen(&app, 100, 24);
        assert!(
            text.starts_with("  forge   chat  board  files ‹runs›"),
            "nothing else moves: {text}"
        );
        assert!(text.lines().nth(1).unwrap().contains("─━━━━─"), "{text}");
        let plain = buffer(&app, &Theme::plain(), 100, 24);
        assert!(
            plain[(30, 0)]
                .modifier
                .contains(ratatui::style::Modifier::REVERSED),
            "without color the tab is reversed"
        );
    }

    /// Spec §17.2: the git tab shows once Git is built; until then `/git`
    /// still lists the snapshots and puts one back.
    #[test]
    fn the_header_hides_git_until_it_is_built() {
        use crate::tui::app::{Effect, Request};
        use crate::tui::keys::tests::{press, type_text};
        use ratatui::crossterm::event::KeyCode;
        let mut app = app();
        for focus in [Focus::Typing, Focus::Navigating] {
            app.focus = focus;
            let header = screen(&app, 120, 24).lines().next().unwrap().to_string();
            assert!(!header.contains("git"), "{header}");
            assert!(header.contains("files  runs"), "{header}");
        }
        assert!(!Screen::ALL.iter().any(|s| s.name() == "git"));
        app.focus = Focus::Typing;
        type_text(&mut app, "/git");
        assert_eq!(
            press(&mut app, KeyCode::Enter),
            [Effect::Request(Request::GitSnapshots)]
        );
    }

    #[test]
    fn no_factory_yet_isnt_shown_as_a_lost_daemon() {
        let mut app = App::default();
        app.update(Msg::NoFactory);
        let text = screen(&app, 80, 24);
        let footer = text.lines().last().unwrap();
        assert!(footer.ends_with("○ no factory yet"), "{footer}");
    }

    #[test]
    fn a_lost_daemon_is_shown_in_the_footer() {
        let mut app = app();
        app.update(Msg::Disconnected);
        let text = screen(&app, 80, 24);
        let footer = text.lines().last().unwrap();
        assert!(
            footer.ends_with("× Forge is off · starting it…"),
            "{footer}"
        );
        assert!(
            footer.starts_with("  ⏎ send   esc screens, channels"),
            "{footer}"
        );
        let wide = screen(&app, 164, 40);
        let footer = wide.lines().last().unwrap();
        assert!(
            footer.ends_with("× Forge's background service isn't running · starting it again…"),
            "{footer}"
        );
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
        }
    }

    #[test]
    fn runs_screen_lists_runs_by_day_with_the_selected_runs_steps() {
        let mut app = app();
        app.screen = Screen::Runs;
        let mut interrupted = run(7, "@developer", RunStatus::Interrupted);
        interrupted.tokens_in = 2_449;
        interrupted.project = Some("shop".into());
        interrupted.tainted = true;
        interrupted.taint_sources = vec!["shell output in #all".into()];
        let mut asking = run(5, "all", RunStatus::Waiting);
        asking.wait_reason = Some(WaitReason::Question);
        let effects = app.update(Msg::Runs(vec![
            interrupted.clone(),
            run(6, "all", RunStatus::Completed),
            asking,
        ]));
        assert_eq!(effects.len(), 1, "the selected run's steps are asked for");
        // With details off: no log tab, and the taint's mark without why.
        for (width, height) in [(164, 40), (90, 26)] {
            let text = screen(&app, width, height);
            assert!(text.contains("  runs  automations"), "{text}");
            assert!(!text.contains("automations  log"), "{text}");
            assert!(text.contains("! tainted"), "{text}");
            assert!(!text.contains("it read shell output"), "{text}");
        }
        app.switch_details();
        for (width, height) in [(164, 40), (90, 26)] {
            let text = screen(&app, width, height);
            assert!(
                text.lines().next().unwrap().contains("◆ 1 waiting"),
                "{text}"
            );
            assert!(text.contains("  runs  automations  log"), "{text}");
            assert!(
                text.contains("  ━━━━"),
                "the open tab is underlined: {text}"
            );
            assert!(
                text.contains("run #7    developer       ■ interrupted"),
                "{text}"
            );
            assert!(
                text.contains("from developer chat · shop · ! tainted"),
                "{text}"
            );
            assert!(
                text.contains("run #6    developer       ✓ completed"),
                "{text}"
            );
            assert!(text.contains("from #all"), "{text}");
            assert!(
                text.contains("run #5    developer       ● waiting"),
                "a run waiting for a bot's answer is at work: {text}"
            );
            assert!(text.contains("from #all · waits: question"), "{text}");
            assert!(text.contains("run #7 was interrupted"), "{text}");
            assert!(
                text.contains("! it read shell output in #all: it can't widen"),
                "{text}"
            );
            assert!(text.contains("loading its steps…"), "{text}");
        }
        app.update(Msg::Run(Box::new(detail(&interrupted))));
        // With details off the steps fold into a line that names what
        // went wrong; where it works and its tokens go too.
        app.switch_details();
        for (width, height) in [(164, 40), (90, 26)] {
            let text = screen(&app, width, height);
            assert!(
                text.contains("3 steps · step 2 failed · step 3 outcome unknown · v shows them"),
                "{text}"
            );
            assert!(!text.contains("steps, saved as they ran"), "{text}");
            assert!(!text.contains("tokens"), "{text}");
            assert!(
                text.contains("r resume from the last saved step · d discard"),
                "{text}"
            );
        }
        app.switch_details();
        for (width, height) in [(164, 40), (90, 26)] {
            let text = screen(&app, width, height);
            assert!(text.contains("developer · started "), "{text}");
            assert!(
                text.contains("in /code/shop · tokens: 2.4k in, 0 out"),
                "{text}"
            );
            assert!(text.contains("steps, saved as they ran"), "{text}");
            assert!(text.contains("1   model    Claude Code (sonnet)"), "{text}");
            assert!(text.contains("2   run      cargo test · failed"), "{text}");
            assert!(
                text.contains("3   write    src/lib.rs · outcome unknown"),
                "{text}"
            );
            assert!(
                text.contains("r resume from the last saved step · d discard"),
                "{text}"
            );
            assert!(
                !text.contains('\u{1b}'),
                "escapes from a bot never reach the terminal"
            );
        }
    }

    /// A run resumed after a crash goes on past the step it lost: that step's
    /// unknown outcome is still said when it no longer fits (spec §20, 9).
    #[test]
    fn an_unknown_outcome_is_shown_among_steps_that_dont_fit() {
        let mut app = app();
        app.screen = Screen::Runs;
        // Each step shows with the details.
        app.switch_details();
        let resumed = run(7, "@developer", RunStatus::Completed);
        app.update(Msg::Runs(vec![resumed.clone()]));
        let mut d = detail(&resumed);
        d.steps = (1..=40)
            .map(|n| {
                let status = if n == 2 {
                    StepStatus::Unknown
                } else {
                    StepStatus::Finished
                };
                step(
                    n,
                    StepKind::ToolCall,
                    Some("read_file"),
                    "read_file a",
                    status,
                )
            })
            .collect();
        app.update(Msg::Run(Box::new(d.clone())));
        for (width, height) in [(80, 24), (164, 40)] {
            let text = screen(&app, width, height);
            assert!(
                flat(&text).contains("earlier steps · 1 with outcome unknown"),
                "{text}"
            );
            assert!(
                text.contains("40  read     a"),
                "the newest step shows: {text}"
            );
        }
        // Once none of the hidden ones is unknown, the line says only how many.
        d.steps[1].status = StepStatus::Finished;
        app.update(Msg::Run(Box::new(d)));
        let text = screen(&app, 80, 24);
        assert!(text.contains("earlier steps"), "{text}");
        assert!(!text.contains("unknown"), "{text}");
    }

    /// With details off, a run's steps are one line, and it names every
    /// step that failed or whose outcome is unknown, however many steps
    /// there are (spec §17.1: a fold never hides what went wrong).
    #[test]
    fn folded_steps_name_each_failed_and_unknown_step() {
        let mut app = app();
        app.screen = Screen::Runs;
        let resumed = run(7, "@developer", RunStatus::Completed);
        app.update(Msg::Runs(vec![resumed.clone()]));
        let mut d = detail(&resumed);
        d.steps = (1..=40)
            .map(|n| {
                let status = match n {
                    3 => StepStatus::Failed,
                    7 | 9 | 38 => StepStatus::Unknown,
                    _ => StepStatus::Finished,
                };
                step(
                    n,
                    StepKind::ToolCall,
                    Some("read_file"),
                    "read_file a",
                    status,
                )
            })
            .collect();
        app.update(Msg::Run(Box::new(d.clone())));
        for (width, height) in [(80, 24), (164, 40)] {
            let text = screen(&app, width, height);
            assert!(
                flat(&text).contains(
                    "40 steps · step 3 failed · steps 7, 9, 38 outcome unknown · v shows them"
                ),
                "{text}"
            );
            assert!(!text.contains("read     a"), "no step on its own: {text}");
        }
        d.steps.truncate(2);
        app.update(Msg::Run(Box::new(d)));
        let text = screen(&app, 80, 24);
        assert!(flat(&text).contains("2 steps · v shows them"), "{text}");
    }

    #[test]
    fn a_budget_ask_shows_what_going_on_grants() {
        let mut app = app();
        show(&mut app, vec![budget_ask(5, "all")]);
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
        let mut app = app();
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
        app.screen = Screen::Runs;
        // The log tab shows with the details.
        app.switch_details();
        app.runs_tab = RunsTab::Log;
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
            text.contains("tool.called         run #3      run cargo test · failed"),
            "{text}"
        );
        assert!(
            text.contains("run.granted         run #3      may read files for the rest of the run"),
            "{text}"
        );
        assert!(!text.contains('{'), "no JSON: {text}");
        app.log.typing = Some("cargo".into());
        assert!(screen(&app, 90, 24).contains("find: cargo▍"));
    }
}
