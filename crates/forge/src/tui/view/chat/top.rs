//! What stands at the top of a chat and doesn't scroll (spec §17.2): what
//! its project is about, or what its bot does, on two rows. A longer text
//! ends in `… more`: a click shows it whole and another folds it, and with
//! the details on it's whole. The chat's name stands over it only where
//! nothing beside it says it.

use super::Theme;
use crate::tui::app::App;
use crate::tui::spots::Target;
use crate::tui::view::rows::Row;
use crate::tui::view::text::{first_lines, tail_cut, wrap};
use forge::columns::wide;
use forge::text::clean;
use forge_proto::LEAD_CHAT;

/// The rows a long text has until you ask for the rest.
const FOLDED: usize = 2;
/// The rows of messages a whole text leaves, under its blank one.
const LEFT: usize = 5;
/// What says there's more of it.
const MORE: &str = " more";

/// Whether a project's list is drawn beside its chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Beside {
    List,
    Nothing,
}

/// The rows at the top of the open chat, `width` columns wide, where it and
/// the messages have `room` rows. `beside` it stands its list or nothing.
pub(super) fn top(app: &App, t: &Theme, beside: Beside, width: usize, room: usize) -> Vec<Row> {
    let mut rows: Vec<Row> = name(app, t, beside, width).into_iter().collect();
    let text = about(app);
    if !text.trim().is_empty() {
        // An ask or a form has the room: a longer text would push it out.
        let asked = app.card().is_some() || app.install_form().is_some();
        let asked = asked || app.launch_form().is_some();
        let most = room.saturating_sub(rows.len() + 1 + LEFT);
        let most = if asked { 0 } else { most };
        rows.extend(text_rows(app, t, &text, width.max(10), most));
    }
    rows
}

/// What the open project is about, or what the open bot does.
fn about(app: &App) -> String {
    let text = if let Some(id) = app.chat_bot() {
        let bot = app.bots.iter().find(|bot| bot.id == id);
        bot.map(|bot| bot.description.as_str())
    } else {
        let project = app.projects.named(&app.current);
        project.map(|project| project.about.as_str())
    };
    clean(text.unwrap_or_default())
}

/// The text's rows: all of them if they're few, else the first ones and
/// that there's more, or all that `most` rows hold.
fn text_rows(app: &App, t: &Theme, text: &str, width: usize, most: usize) -> Vec<Row> {
    let lines = wrap(text, width);
    let row = |line: String| Row::text(0, line, t.muted);
    if lines.len() <= FOLDED {
        return lines.into_iter().map(row).collect();
    }
    // Where opening it would show no more, nothing says it would.
    if most <= FOLDED {
        return first_lines(lines, FOLDED, width)
            .into_iter()
            .map(row)
            .collect();
    }
    let rows: Vec<Row> = if whole(app) {
        let lines = first_lines(lines, most, width);
        lines.into_iter().map(row).collect()
    } else {
        let mut lines = first_lines(lines, FOLDED, width);
        let last = lines.pop().unwrap_or_default();
        let last = last.trim_end_matches('…');
        let last = format!("{}…{MORE}", kept(last, width - wide(MORE) - 1));
        lines.into_iter().chain([last]).map(row).collect()
    };
    let rows = rows.into_iter();
    rows.map(|row| row.on(Target::About)).collect()
}

/// The start of `text` in `width` columns, without a mark for what's cut.
fn kept(text: &str, width: usize) -> String {
    if wide(text) <= width {
        return text.trim_end().to_string();
    }
    let cut = tail_cut(text, width + 1);
    cut.trim_end_matches('…').trim_end().to_string()
}

/// Whether the text is shown whole: as you last clicked, or as the chat's
/// details are.
fn whole(app: &App) -> bool {
    let clicked = app.folds.about_clicked();
    clicked.unwrap_or_else(|| app.details.shows(app.details_here()))
}

/// The chat's name, where nothing else on screen has it: a project's stands
/// over its list, and the lead's is its tab.
fn name(app: &App, t: &Theme, beside: Beside, width: usize) -> Option<Row> {
    if beside == Beside::List || app.current == LEAD_CHAT {
        return None;
    }
    let name = app.chat_bot().unwrap_or(&app.current);
    Some(Row::text(0, tail_cut(&clean(name), width), t.strong))
}

impl App {
    /// A click on the text at the top: whole, or folded again.
    pub(in crate::tui) fn switch_about(&mut self) {
        let whole = whole(self);
        self.folds.click_about(!whole);
    }
}

#[cfg(test)]
mod tests {
    use crate::tui::app::tests::{message, posted};
    use crate::tui::app::{App, Msg};
    use crate::tui::keys::asks::tests::{ask, show};
    use crate::tui::keys::tests::{press, type_text};
    use crate::tui::messages::tests::none_said;
    use crate::tui::mouse::tests::{at, click_on};
    use crate::tui::projects::tests::{listed, project, shop};
    use crate::tui::view::tests::{app, screen};
    use forge_proto::ProjectInfo;
    use ratatui::crossterm::event::{KeyCode, MouseButton, MouseEventKind};

    /// `#wins`, about this, with 60 messages in it.
    fn about(text: &str) -> App {
        let mut app = app();
        let wins = ProjectInfo {
            about: text.into(),
            ..project("wins", &["qa"])
        };
        app.update(listed(vec![wins, shop(&["developer", "qa"])]));
        none_said(&mut app, "all");
        app.open("wins");
        for n in 1..=60 {
            let said = message(n, "wins", "you", "you", &format!("message {n}"));
            app.update(posted(n, &said));
        }
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        app
    }

    /// The first `count` rows of the chat, right of its list if it has one:
    /// under the blank row over both, if there is one.
    fn top(app: &App, (width, height): (u16, u16), count: usize) -> Vec<String> {
        let text = screen(app, width, height);
        let blank = |row: &&str| row.replace('│', "").trim().is_empty();
        let rows = text.lines().skip(2).skip_while(blank).take(count);
        let right = |row: &str| match row.split_once('│') {
            Some((_, chat)) if width >= 64 => chat.trim_end().to_string(),
            _ => row.to_string(),
        };
        rows.map(right).collect()
    }

    const LONG: &str = "Once a week every bot reports what it finished. ";

    #[test]
    fn what_a_project_is_about_stands_alone_at_its_top() {
        let app = about("Three lines, no plans.\u{1b}[2J");
        let rows = top(&app, (80, 24), 5);
        assert_eq!(rows[..2], ["   Three lines, no plans.", ""]);
        assert!(rows[2..].concat().contains("message "), "they follow");
        let mut none = about("");
        // The messages start on the first row, with no blank kept for it.
        none.open("shop");
        none.update(posted(61, &message(61, "shop", "you", "you", "Hello")));
        assert_eq!(top(&none, (80, 24), 2)[1], "   ▌ Hello");
        none.open("all");
        assert_eq!(top(&none, (80, 24), 1), ["     Nothing here yet."]);
    }

    #[test]
    fn a_longer_text_says_theres_more_which_a_click_shows_and_another_folds() {
        let text = LONG.repeat(4);
        let mut app = about(text.trim());
        let folded = [
            "   Once a week every bot reports what it finished.",
            "   Once a week every bot reports what it fin… more",
            "",
        ];
        assert_eq!(top(&app, (80, 24), 3), folded);
        // Text dragged over is copied, and nothing folds or opens.
        app.mouse(at(MouseEventKind::Down(MouseButton::Left), 35, 3));
        app.mouse(at(MouseEventKind::Drag(MouseButton::Left), 45, 3));
        app.mouse(at(MouseEventKind::Up(MouseButton::Left), 45, 3));
        assert_eq!(top(&app, (80, 24), 3), folded);
        press(&mut app, KeyCode::Esc);
        click_on(&mut app, " more");
        let whole = ["   Once a week every bot reports what it finished."; 4];
        assert_eq!(top(&app, (80, 24), 4), whole);
        assert_eq!(top(&app, (80, 24), 5)[4], "");
        click_on(&mut app, "bot reports");
        assert_eq!(top(&app, (80, 24), 3), folded);
        // Another chat starts folded.
        click_on(&mut app, " more");
        app.open("shop");
        app.open("wins");
        assert_eq!(top(&app, (80, 24), 3), folded);
    }

    #[test]
    fn with_details_on_its_whole_until_a_click() {
        let mut app = about(LONG.repeat(4).trim());
        click_on(&mut app, " more");
        click_on(&mut app, "bot reports");
        let details = |app: &mut App| {
            type_text(app, "/details");
            press(app, KeyCode::Enter);
        };
        details(&mut app);
        assert!(!top(&app, (80, 24), 2)[1].contains(" more"));
        click_on(&mut app, "bot reports");
        assert!(top(&app, (80, 24), 2)[1].ends_with(" more"));
        details(&mut app);
        assert!(top(&app, (80, 24), 2)[1].ends_with(" more"));
    }

    /// It leaves the messages five rows, and where it could show no more
    /// than it does, or an ask needs the room, it doesn't say it could.
    #[test]
    fn a_whole_text_leaves_the_messages_five_rows() {
        let mut app = about(LONG.repeat(40).trim());
        click_on(&mut app, " more");
        let rows = top(&app, (80, 24), 18);
        assert!(rows[10].ends_with('…'), "{rows:#?}");
        assert_eq!(rows[11], "", "{rows:#?}");
        assert!(rows[16].contains("message 60"), "{rows:#?}");
        let low = top(&app, (80, 14), 2);
        assert!(low[1].ends_with("finished…"), "{low:#?}");

        show(
            &mut app,
            vec![ask(7, "wins", "cargo test", &["cargo test"])],
        );
        let rows = top(&app, (80, 24), 3);
        assert!(rows[1].ends_with('…'), "{rows:#?}");
        assert_eq!(rows[2], "");
    }

    /// A project's name stands over its list; what has none is named.
    #[test]
    fn a_name_stands_over_it_only_where_the_list_has_none() {
        let mut app = about("Three lines, no plans.");
        let narrow = (60, 20);
        let rows = top(&app, narrow, 3);
        let says = ["   wins", "   Three lines, no plans.", ""];
        assert_eq!(rows, says);
        app.open("@qa");
        assert_eq!(
            top(&app, (80, 24), 3),
            ["   qa", "   writes and fixes the code", ""]
        );
        assert_eq!(top(&app, narrow, 1), ["   qa"]);
        // One of the project's or not, a bot's chat has the whole width.
        app.open("@developer");
        let says = ["   developer", "   writes and fixes the code", ""];
        assert_eq!(top(&app, (80, 24), 3), says);
        app.open("all");
        assert_eq!(
            top(&app, narrow, 1),
            ["     Nothing here yet."],
            "his tab's"
        );
    }
}
