//! Drawing the TUI from its state (spec §17): a header, the screen, a footer
//! with the keys valid right now. Nothing here changes state. Each screen
//! and each part every screen shares has its own module.

mod ask;
mod chat;
mod chrome;
mod runs;
mod sidebar;
mod text;

use super::app::{App, Screen};
use super::theme::Theme;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout};
use ratatui::widgets::Paragraph;

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let t = Theme::from_env();
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    frame.render_widget(Paragraph::new(chrome::header_line(app, &t)), header);
    match app.screen {
        Screen::Chat => chat::chat(frame, app, &t, body),
        Screen::Runs => runs::runs(frame, app, &t, body),
    }
    frame.render_widget(
        Paragraph::new(chrome::footer_line(app, &t, footer.width)),
        footer,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::app::Msg;
    use crate::tui::app::RunsTab;
    use crate::tui::app::tests::{delta, message, posted};
    use forge_proto::{Ask, BotInfo, BotStatus, RunStatus, RunSummary};
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn screen(app: &App, width: u16, height: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        let buffer = terminal.backend().buffer();
        buffer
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

    fn app() -> App {
        let mut app = App::default();
        app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        });
        app.update(Msg::Bots(vec![BotInfo {
            id: "developer".into(),
            name: "Developer".into(),
            description: String::new(),
            avatar: ">_".into(),
            status: BotStatus::Running,
            run: Some(3),
        }]));
        app
    }

    #[test]
    fn an_ask_shows_in_place_with_its_five_answers() {
        let mut app = app();
        app.update(Msg::Asks(vec![crate::tui::keys::asks::tests::ask(
            7,
            "all",
            "npx playwright test web/tests/orders.spec.ts \u{1b}[2J; rm -rf build/cache",
            &["npx playwright test …"],
        )]));
        let text = screen(&app, 80, 24);
        let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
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
        assert!(flat.contains("reason: check the fix"), "{text}");
        for answer in [
            "1 once",
            "2 this run: npx playwright test …",
            "3 always on this Mac: npx playwright test …",
            "4 share with the team",
            "n deny",
            "e edit the command first",
        ] {
            assert!(flat.contains(answer), "{answer} missing:\n{text}");
        }
        assert!(flat.contains("1–4 allow"), "{text}");
    }

    #[test]
    fn a_capped_ask_offers_only_once_and_deny() {
        let mut app = app();
        let mut capped = crate::tui::keys::asks::tests::ask(7, "all", "curl x", &["curl …"]);
        if let Ask::Permission(p) = &mut capped.ask {
            p.keep =
                forge_proto::Keep::OnlyOnce("a factory policy asks each time for `curl x`".into());
        }
        app.update(Msg::Asks(vec![capped]));
        let flat = screen(&app, 80, 24)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert!(
            flat.contains("only once or deny: a factory policy asks each time"),
            "{flat}"
        );
        assert!(!flat.contains("this run:"), "{flat}");
    }

    #[test]
    fn chat_fits_80_by_24_with_header_sidebar_messages_and_footer() {
        let mut app = app();
        app.update(posted(1, &message(1, "all", "you", "you", "fix the build")));
        app.update(delta("On it, looking at"));
        let text = screen(&app, 80, 24);
        let rows: Vec<&str> = text.lines().collect();
        assert!(
            rows[0].starts_with(" forge   chat · board · files · git · runs"),
            "{}",
            rows[0]
        );
        assert!(rows[0].ends_with("acme"));
        assert!(text.contains("▌# all"));
        assert!(text.contains(">_  developer ● run #3"));
        assert!(text.contains("fix the build"));
        assert!(text.contains("developer  ● writing · run #1"));
        assert!(text.contains("On it, looking at▍"));
        assert!(rows[23].starts_with(" ⏎ send · esc browse"), "{}", rows[23]);
        assert!(rows[23].ends_with("● forged 0.1.0"));
    }

    #[test]
    fn a_lost_daemon_is_shown_in_the_footer() {
        let mut app = app();
        app.update(Msg::Disconnected);
        let text = screen(&app, 80, 24);
        let footer = text.lines().last().unwrap();
        assert!(footer.ends_with("× forged down · retrying"), "{footer}");
        assert!(footer.starts_with(" ⏎ send · esc browse"), "{footer}");
    }

    #[test]
    fn runs_screen_lists_runs_with_glyph_and_word() {
        let mut app = app();
        app.screen = Screen::Runs;
        app.update(Msg::Runs(vec![RunSummary {
            number: 7,
            id: "r7".into(),
            bot: "developer".into(),
            channel: "all".into(),
            status: RunStatus::Interrupted,
            wait_reason: None,
            authorization: "you_confirmed".into(),
            mode: "interactive".into(),
            created_at_ms: 0,
            updated_at_ms: 0,
            error: None,
            tokens_in: 10,
            tokens_out: 2,
            project: None,
        }]));
        let text = screen(&app, 80, 24);
        assert!(text.contains("#7    ■ interrupted  developer"), "{text}");
        assert!(text.contains(" runs · log"), "{text}");
        assert!(text.lines().next().unwrap().contains("◆ 1 waiting"));
    }

    #[test]
    fn a_budget_ask_shows_what_going_on_grants() {
        let mut app = app();
        app.update(Msg::Asks(vec![crate::tui::keys::asks::tests::budget_ask(
            5, "all",
        )]));
        let text = screen(&app, 90, 24);
        assert!(
            text.contains("developer reached its tool-call budget (2 calls) · run #1"),
            "{text}"
        );
        assert!(text.contains(" y go on with 2 more tool calls"), "{text}");
        assert!(text.contains(" n stop the run"), "{text}");
    }

    #[test]
    fn a_trust_ask_says_which_file_and_what_each_key_does() {
        let mut app = app();
        app.update(Msg::Asks(vec![crate::tui::keys::asks::tests::trust_ask(
            6,
            forge_proto::TrustChange::Deleted,
        )]));
        let text = screen(&app, 90, 24);
        assert!(
            text.contains("bots/developer/bot.toml was deleted outside Forge"),
            "{text}"
        );
        assert!(text.contains(" y accept the deletion"), "{text}");
        assert!(text.contains(" n keep it"), "{text}");
    }

    #[test]
    fn the_log_tab_shows_events_in_words() {
        let mut app = app();
        app.screen = Screen::Runs;
        app.runs_tab = RunsTab::Log;
        assert!(screen(&app, 80, 24).contains("Loading the log"));
        let tool = forge_proto::EventRecord {
            seq: 9,
            factory: "acme".into(),
            ts_ms: 0,
            kind: "tool.called".into(),
            subject: "run:3".into(),
            data: serde_json::json!({ "summary": "run `cargo test`", "status": "failed" }),
        };
        app.update(Msg::Log {
            search: String::new(),
            events: vec![tool],
        });
        let text = screen(&app, 90, 24);
        assert!(
            text.contains("tool.called         run:3           run `cargo test` → failed"),
            "{text}"
        );
        app.log.typing = Some("cargo".into());
        assert!(screen(&app, 90, 24).contains("find: cargo▍"));
    }
}
