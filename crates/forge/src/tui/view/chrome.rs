//! What every screen has (spec §17.1): the header with the navigation and
//! what waits on you, the footer with the keys valid right now and the
//! daemon's state, and the thin rules between the parts of a screen.

use super::Theme;
use super::text::{clock, tail_cut};
use crate::tui::app::{App, Build, Connection, Focus, Part, Screen};
use crate::tui::keys::{Goes, Hint, goes, hints};
use crate::tui::mentions::{Looking, Sought};
use crate::tui::roll_call;
use crate::tui::spots::Target;
use forge::columns::wide;
use forge::text::{clean, place as chat_name};
use forge_proto::{RunStatus, RunSummary};
use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

/// Blank columns at the left and right edge of the header and footer.
const MARGIN: usize = super::MARGIN as usize;

/// The header, and the rule under it with the current screen underlined.
/// While you navigate, the current screen stands between `‹` and `›`:
/// that's what ←/→ move.
pub(super) fn header(frame: &mut Frame<'_>, app: &App, t: &Theme, line: Rect, rule: Rect) {
    let names = Screen::ALL.map(Screen::name);
    let mut spans = vec![
        Span::raw(" ".repeat(MARGIN)),
        Span::styled("forge", t.strong),
        Span::raw("   "),
    ];
    let before = BEFORE_TABS;
    let width = usize::from(line.width);
    let mut right = waiting(app, t);
    let waits: usize = right.iter().map(Span::width).sum();
    let (apart, _) = tabs_apart(width, waits);
    let (mut tabs, underline) = spaced(&names, app.screen.index(), t, apart);
    if app.focus == Focus::Navigating {
        // The spaces around the current tab are its marks' places.
        spans.pop();
        spans.push(Span::raw("  "));
        tabs = marked(tabs, app.screen.index(), t, apart);
    }
    spans.extend(tabs);
    // A tab's rule is a part of it.
    let tab = Rect { height: 2, ..line };
    note_tabs(
        app,
        tab,
        before,
        apart,
        Screen::ALL.map(|s| (s.name(), Target::Screen(s))),
    );
    let left: usize = spans.iter().map(Span::width).sum();
    let room = place_room(app, line.width);
    let cut = || {
        let place = places(app).pop();
        let place = place.filter(|_| room >= PLACE && !names_its_place(app));
        place.map(|place| tail_cut(&place, room))
    };
    if let Some(place) = place(app, line.width).or_else(cut) {
        right.push(Span::styled(format!("   {place}"), t.muted));
    }
    let used = |right: &[Span<'_>]| left + right.iter().map(Span::width).sum::<usize>() + MARGIN;
    let gap = width.saturating_sub(used(&right)).max(2);
    spans.push(Span::raw(" ".repeat(gap)));
    let count = part(line, left + gap, waits);
    app.spots.note(count, Target::Waiting);
    spans.extend(right);
    frame.render_widget(Line::from(spans), line);

    hrule(frame, t, rule);
    let from = u16::try_from(before + underline.0).unwrap_or(u16::MAX);
    let under = Rect::new(rule.x.saturating_add(from), rule.y, underline.1, 1).intersection(rule);
    frame.render_widget(
        Span::styled("━".repeat(usize::from(under.width)), t.accent),
        under,
    );
}

/// `tabs`, set `gap` columns apart, with `‹` and `›` around the current
/// one, in the last column of the gap before it and the first of the gap
/// after, so nothing moves. The caller leaves one column less before the
/// first tab.
fn marked(tabs: Vec<Span<'static>>, current: usize, t: &Theme, gap: usize) -> Vec<Span<'static>> {
    let mut out = Vec::with_capacity(tabs.len() + 2);
    // `tabs` is name, gap, name, gap, …: the current name is at 2 × current.
    let at = current * 2;
    for (i, span) in tabs.into_iter().enumerate() {
        if i == at {
            out.push(Span::styled("‹", t.accent));
            out.push(span.style(t.picked.patch(t.strong)));
            out.push(Span::styled("›", t.accent));
        } else if i + 1 == at || i == at + 1 {
            out.push(Span::raw(" ".repeat(gap.saturating_sub(1))));
        } else {
            out.push(span);
        }
    }
    if at > 0 {
        // The first tab's left mark took the caller's spare column instead.
        out.insert(0, Span::raw(" "));
    }
    out
}

/// Note `tabs`, each its name and what it goes to, `gap` columns apart from
/// column `from` of `area` on. Where there's room, the column on each side
/// of a name is a part of it.
pub(super) fn note_tabs<const N: usize>(
    app: &App,
    area: Rect,
    from: usize,
    gap: usize,
    tabs: [(&str, Target); N],
) {
    let beside = gap / 2;
    let mut at = from;
    for (name, spot) in tabs {
        let tab = part(area, at.saturating_sub(beside), wide(name) + 2 * beside);
        app.spots.note(tab, spot);
        at += wide(name) + gap;
    }
}

/// The columns of `area` from `from` on, `width` of them.
pub(super) fn part(area: Rect, from: usize, width: usize) -> Rect {
    let columns = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
    let x = area.x.saturating_add(columns(from));
    Rect::new(x, area.y, columns(width), area.height).intersection(area)
}

/// The columns before the header's first tab: the margin and `forge`.
const BEFORE_TABS: usize = MARGIN + "forge".len() + 3;

/// The columns between the header's tabs in a terminal `width` wide, and
/// those left beside them and what waits on you, `waits` wide, which always
/// shows: in a narrow terminal the tabs stand a column closer for it.
fn tabs_apart(width: usize, waits: usize) -> (usize, usize) {
    let names = Screen::ALL.map(|screen| wide(screen.name()));
    let words: usize = names.iter().sum();
    let left = |apart: usize| {
        let tabs = BEFORE_TABS + words + apart * (names.len() - 1);
        width.checked_sub(tabs + 2 + waits + MARGIN)
    };
    match left(TAB_GAP) {
        Some(left) => (TAB_GAP, left),
        None => (1, left(1).unwrap_or_default()),
    }
}

/// The columns between two tabs, where there's room.
pub(super) const TAB_GAP: usize = 2;

/// Tabs side by side: the current one in the text color, the others muted.
/// Also where the current one starts and how wide it is, for its underline.
pub(super) fn tabs(
    names: &[&str],
    current: usize,
    t: &Theme,
) -> (Vec<Span<'static>>, (usize, u16)) {
    spaced(names, current, t, TAB_GAP)
}

/// [`tabs`], `gap` columns apart.
fn spaced(
    names: &[&str],
    current: usize,
    t: &Theme,
    gap: usize,
) -> (Vec<Span<'static>>, (usize, u16)) {
    let mut spans = Vec::new();
    let mut underline = (0, 0);
    let mut at = 0;
    for (i, name) in names.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw(" ".repeat(gap)));
            at += gap;
        }
        if i == current {
            underline = (at, u16::try_from(wide(name)).unwrap_or(0));
            spans.push(Span::styled((*name).to_string(), t.strong));
        } else {
            spans.push(Span::styled((*name).to_string(), t.muted));
        }
        at += wide(name);
    }
    (spans, underline)
}

fn waiting(app: &App, t: &Theme) -> Vec<Span<'static>> {
    match app.waiting() {
        0 => vec![Span::styled("◆ 0 waiting", t.muted)],
        n => vec![
            Span::styled(format!("◆ {n}"), t.accent),
            Span::styled(" waiting", t.text),
        ],
    }
}

/// What the header names, longest first: the factory, and with it a project
/// where the page doesn't say which one it's about. The sidebar names it
/// beside the chat, and the row over the board's columns there, where
/// there's more than one board; an open card's page has its card's, which
/// may be another than what's picked.
/// Every other page is the whole factory's, and names the main project after
/// it where there's room.
fn places(app: &App) -> Vec<String> {
    let Connection::Connected { factory, .. } = &app.connection else {
        return Vec::new();
    };
    let both = |project: &str| format!("{factory} / {project}");
    let main = || app.projects.main().map(|main| both(&main.name));
    match (app.screen, app.card_page()) {
        (Screen::Board, Some(card)) => match app.board.project_of(card) {
            Some(project) => vec![both(project), project.into()],
            None => vec![factory.clone()],
        },
        // Over the only board no row says whose it is.
        (Screen::Board, None) if app.has_other_boards() => vec![factory.clone()],
        (Screen::Board | Screen::Files | Screen::Factory | Screen::Settings, _) => {
            main().into_iter().chain([factory.clone()]).collect()
        }
        _ => vec![factory.clone()],
    }
}

/// The columns the header of a terminal `width` wide has for them: three
/// blank ones go before, and one more before the count.
fn place_room(app: &App, width: u16) -> usize {
    let waits = waiting(app, &Theme::plain()).iter().map(Span::width).sum();
    let (_, room) = tabs_apart(usize::from(width), waits);
    room.saturating_sub(4)
}

/// The first of [`places`] that the header of a terminal `width` wide has
/// whole. Where it has none, [the page names its own](names_its_place), and
/// any other has it cut in the header.
pub(super) fn place(app: &App, width: u16) -> Option<String> {
    let room = place_room(app, width);
    places(app).into_iter().find(|place| wide(place) <= room)
}

/// Whether the page says itself what the header has no room for: the factory
/// over its list.
fn names_its_place(app: &App) -> bool {
    app.screen == Screen::Factory && app.factory.part == Part::Overview && !app.factory.open
}

/// The fewest columns that still tell one name from another.
const PLACE: usize = 8;
/// Blank columns kept between the footer's keys and its state.
const BETWEEN: usize = 2;

/// The footer, drawn after the page: keys on the left and, on the
/// right, always, how Forge's background service is doing: in full where
/// every key fits beside it but the one that hides the prompt, shorter
/// while the keys said nowhere else do, and in a word before those go. How
/// to send and how to move stay on a narrow terminal.
pub(super) fn footer(frame: &mut Frame<'_>, app: &App, t: &Theme, line: Rect) {
    let hints = match app.copied() {
        Some(1) => vec![("copied".into(), "1 line".into())],
        Some(rows) => vec![("copied".into(), format!("{rows} lines").into())],
        None => hints(app),
    };
    let looking = app.looking().filter(|_| app.copied().is_none());
    let note = looking.map(|looking| looks(app, looking));
    let width = usize::from(line.width);
    let needs = |hints: &[&Hint]| note.as_deref().map_or_else(|| hints_width(hints), wide);
    let room_beside = |state: &[Span<'_>]| {
        let state: usize = state.iter().map(Span::width).sum();
        width.saturating_sub(state + 2 * MARGIN + BETWEEN)
    };
    // Some keys go before the state says any less, and more of them before
    // it shrinks to a word; the rest can't.
    let without = |gone: &[Goes]| {
        let stays = |hint: &&Hint| !gone.contains(&goes(app, hint));
        needs(&hints.iter().filter(stays).collect::<Vec<_>>())
    };
    let all = without(&[Goes::AtOnce]);
    let unsaid = without(&[Goes::AtOnce, Goes::First]);
    let needed = [
        (Words::Full, all),
        (Words::Short, unsaid),
        (Words::Only, unsaid),
    ];
    let state = needed
        .into_iter()
        .map(|(words, keys)| (service(app, t, words), keys))
        .find(|(state, keys)| room_beside(state) >= *keys)
        .map_or_else(|| service(app, t, Words::Least), |(state, _)| state);
    let state_width: usize = state.iter().map(Span::width).sum();
    let mut spans = vec![Span::raw(" ".repeat(MARGIN))];
    let room = room_beside(&state);
    match note {
        Some(note) => spans.push(Span::styled(tail_cut(&note, room), t.text)),
        None => spans.extend(fit_hints(app, &hints, room, t)),
    }
    let used: usize = spans.iter().map(Span::width).sum();
    let gap = width.saturating_sub(used + state_width + MARGIN).max(1);
    spans.push(Span::raw(" ".repeat(gap)));
    spans.extend(state);
    frame.render_widget(Line::from(spans), line);
}

/// What's said, in the keys' place, of looking for a mention's message.
fn looks(app: &App, looking: Looking<'_>) -> String {
    let message = |sought: &Sought| {
        let bot = clean(&sought.bot);
        format!("{bot}'s message of {}", clock(sought.at_ms))
    };
    match looking {
        Looking::On(sought) => format!("looking for {}…", message(sought)),
        Looking::Missing(sought) => {
            format!(
                "{} isn't in {}",
                message(sought),
                chat_name(&sought.channel, &app.leads_chat())
            )
        }
    }
}

/// How much the footer's state says.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Words {
    /// `× Forge stopped · waiting for it…`
    Full,
    /// `● Forge is on · 1 bot working`
    Short,
    /// `● Forge is on`
    Only,
    /// `● on`: a glyph and a word, where the keys need the room.
    Least,
}

/// Whether the page lists the bots and shows the line of each that works, or
/// counts those that read for your `@all` in the chat's.
fn page_says_who_works(app: &App) -> bool {
    let said = app.spots.bots();
    let counts = app.spots.counts_readers();
    let here = app.here();
    let counted = |run: &RunSummary| counts && roll_call::is_of_one(run) && run.channel == *here;
    let mut at_work = app.runs.iter().filter(|r| r.status == RunStatus::Running);
    (counts || !said.is_empty()) && at_work.all(|run| said.contains(&run.bot) || counted(run))
}

/// Forge's background service (`forged`) in plain words: whether it's
/// running and, where the page doesn't say what each bot does, how many
/// are at work. What waits on you is the header's to say.
fn service(app: &App, t: &Theme, words: Words) -> Vec<Span<'static>> {
    let one = |text: &str, style| vec![Span::styled(text.to_string(), style)];
    let by = |full: &str, short: &str, least: &str, style| {
        one(
            match words {
                Words::Full => full,
                Words::Short | Words::Only => short,
                Words::Least => least,
            },
            style,
        )
    };
    match &app.connection {
        Connection::Connected { build, .. } => {
            let mut spans = match build {
                Build::This => by("● Forge is on", "● Forge is on", "● on", t.good),
                Build::Another => {
                    let another = "! another build of Forge runs";
                    by(another, another, "! another build", t.bad)
                }
            };
            if matches!(words, Words::Only | Words::Least) || page_says_who_works(app) {
                return spans;
            }
            let work = match app.running() {
                0 => "no bot working".to_string(),
                1 => "1 bot working".to_string(),
                n => format!("{n} bots working"),
            };
            spans.push(Span::styled(format!(" · {work}"), t.muted));
            spans
        }
        Connection::Connecting => by(
            "○ starting Forge…",
            "○ starting Forge…",
            "○ starting…",
            t.muted,
        ),
        Connection::Lost => by(
            "× Forge stopped · waiting for it…",
            "× Forge is off · waiting for it…",
            "× off",
            t.bad,
        ),
        Connection::AnotherVersion => by(
            "! another version of Forge runs · open it again",
            "! another version of Forge runs",
            "! open it again",
            t.bad,
        ),
        Connection::NoFactory => one("○ no factory yet", t.muted),
        Connection::Refused(_) => one("× no factory open", t.bad),
    }
}

/// How wide `hints` are side by side.
fn hints_width(hints: &[&Hint]) -> usize {
    let text: usize = hints.iter().map(|(k, l)| wide(k) + 1 + wide(l)).sum();
    text + 3 * hints.len().saturating_sub(1)
}

/// The hints that fit in `room` columns, from the left: each key in the
/// text color, what it does muted. If they don't all fit, the ones said
/// elsewhere go first, as [`goes`] has it, then an ask's answers, which its
/// card has, then the last ones.
fn fit_hints(app: &App, hints: &[Hint], room: usize, t: &Theme) -> Vec<Span<'static>> {
    let mut kept: Vec<&Hint> = hints.iter().collect();
    for when in [Goes::AtOnce, Goes::First, Goes::Next] {
        while hints_width(&kept) > room
            && let Some(spare) = kept.iter().rposition(|hint| goes(app, hint) == when)
        {
            kept.remove(spare);
        }
    }
    if hints_width(&kept) > room {
        kept.retain(|hint| goes(app, hint) != Goes::OnTheCard);
    }
    let mut spans = Vec::new();
    let mut used = 0;
    for (key, label) in kept {
        let gap = if spans.is_empty() { 0 } else { 3 };
        let needed = gap + wide(key) + 1 + wide(label);
        if used + needed > room {
            break;
        }
        used += needed;
        spans.push(Span::raw(" ".repeat(gap)));
        spans.push(Span::styled(key.to_string(), t.strong));
        spans.push(Span::styled(format!(" {label}"), t.muted));
    }
    spans
}

/// A thin rule across `area`'s first line.
pub(super) fn hrule(frame: &mut Frame<'_>, t: &Theme, area: Rect) {
    let line = Rect {
        height: area.height.min(1),
        ..area
    };
    frame.render_widget(
        Span::styled("─".repeat(usize::from(line.width)), t.rule),
        line,
    );
}

/// Whether the edge of a pane is held with the mouse, to drag it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Grip {
    Free,
    Held,
}

/// The edge of a list beside the page, in `area`'s first column: only space,
/// with the row picked lit up to it. Without color it's a line, joined to
/// the rules it meets above and below. It's lit while it's held.
pub(super) fn edge(frame: &mut Frame<'_>, t: &Theme, area: Rect, grip: Grip) {
    let buffer = frame.buffer_mut();
    let mut line = false;
    for y in area.y..area.bottom() {
        let beside = area.x.checked_sub(1).map(|x| Position::new(x, y));
        let beside = beside.and_then(|at| buffer.cell(at)).map(|cell| cell.bg);
        let background = beside.unwrap_or(Color::Reset);
        line |= background == Color::Reset;
        if let Some(cell) = buffer.cell_mut(Position::new(area.x, y)) {
            let style = match grip {
                Grip::Free => Style::new().fg(background).bg(background),
                Grip::Held => Theme::solid(t.accent),
            };
            cell.set_symbol("│").set_style(style);
        }
    }
    let ends = [(area.y.checked_sub(1), "┬"), (Some(area.bottom()), "┴")];
    for (y, joint) in ends.into_iter().filter(|_| line) {
        let cell = y.and_then(|y| buffer.cell_mut(Position::new(area.x, y)));
        if let Some(cell) = cell.filter(|c| c.symbol() == "─") {
            cell.set_symbol(joint);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, buffer, flat, screen};
    use super::*;
    use crate::tui::app::{Effect, Msg};
    use crate::tui::keys::tests::run;
    use forge_proto::{BotInfo, BotStatus};

    #[test]
    fn the_header_marks_the_screen_the_arrows_move_while_you_navigate() {
        let mut app = app();
        let typing = screen(&app, 100, 24);
        assert!(
            typing.starts_with("   forge   chat  board  files  factory"),
            "{typing}"
        );
        app.focus = Focus::Navigating;
        let text = screen(&app, 100, 24);
        assert!(
            text.starts_with("   forge  ‹chat› board  files  factory"),
            "{text}"
        );
        assert!(
            text.contains("› ✹ Travis"),
            "the open chat is marked: {text}"
        );
        assert!(
            text.lines()
                .last()
                .unwrap()
                .starts_with("   ←/→ screens   ↑/↓ projects, bots, waiting   ⏎ or type to write  "),
            "{text}"
        );
        app.screen = Screen::Factory;
        let text = screen(&app, 100, 24);
        assert!(
            text.starts_with("   forge   chat  board  files ‹factory›"),
            "nothing else moves: {text}"
        );
        assert!(text.lines().nth(1).unwrap().contains("─━━━━━━━─"), "{text}");
        let plain = buffer(&app, &Theme::plain(), 100, 24);
        assert!(
            plain[(31, 0)]
                .modifier
                .contains(ratatui::style::Modifier::REVERSED),
            "without color the tab is reversed"
        );
    }

    /// The sidebar names what's picked beside the chat, and the row over the
    /// columns on the board. A card's page has neither, and its card may be
    /// of another project than what's picked.
    #[test]
    fn the_header_names_a_project_only_where_the_page_doesnt() {
        use crate::tui::board::{BoardMsg, tests::board};
        use crate::tui::projects::tests::{listed, project, shop};
        let mut app = app();
        app.screen = Screen::Board;
        let one = screen(&app, 120, 32);
        assert!(one.lines().next().unwrap().ends_with("acme / shop"));
        app.update(listed(vec![shop(&[]), project("web", &[])]));
        let mut cards = board();
        for card in &mut cards.cards {
            card.project = "web".into();
        }
        app.update(Msg::Board(BoardMsg::Loaded(cards.clone())));
        let header = |app: &_| screen(app, 120, 32).lines().next().unwrap().to_string();
        for (page, names) in [
            (Screen::Chat, "waiting   acme"),
            (Screen::Board, "waiting   acme"),
            (Screen::Files, "waiting   acme / shop"),
        ] {
            app.screen = page;
            assert!(header(&app).ends_with(names), "{}", header(&app));
        }
        app.open_card(61);
        assert!(header(&app).ends_with("acme / web"), "{}", header(&app));
        // The project alone where both don't fit, and cut where it doesn't
        // either.
        for card in &mut cards.cards {
            card.project = "reddit-signals".into();
        }
        app.update(Msg::Board(BoardMsg::Loaded(cards)));
        for (width, names) in [
            (120, "acme / reddit-signals"),
            (85, "waiting   reddit-signals"),
            (80, "waiting   reddit-sign…"),
        ] {
            let shown = screen(&app, width, 24);
            let header = shown.lines().next().expect("a header");
            assert!(header.ends_with(names), "{width}: {header}");
        }
        app.close_card();
        // Any other page is the factory's, cut where there's no room for it
        // unless the page says it itself.
        let headers = |app: &mut App, width| {
            [Screen::Factory, Screen::Chat, Screen::Files].map(|page| {
                app.show(page, Focus::Within);
                let shown = screen(app, width, 24);
                let header = shown.lines().next().expect("a header");
                let (_, place) = header.split_once("waiting").expect("a count");
                place.trim().to_string()
            })
        };
        app.projects.list[0].name = "reddit-signals".into();
        assert_eq!(headers(&mut app, 80), ["acme"; 3]);
        if let Connection::Connected { factory, .. } = &mut app.connection {
            *factory = "reddit-signals".into();
        }
        let cut = "reddit-sign…";
        assert_eq!(headers(&mut app, 80), ["", cut, cut]);
        assert_eq!(headers(&mut app, 60), ["", "", ""]);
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
            assert!(header.contains("files  factory"), "{header}");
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
        app.update(Msg::NoFactory(crate::tui::new_factory::tests::in_shop()));
        let text = screen(&app, 80, 24);
        let footer = text.lines().last().unwrap();
        assert!(footer.ends_with("○ no factory yet"), "{footer}");
    }

    /// The footer says so for as long as it runs, the chat once what to do.
    #[test]
    fn another_build_of_forged_is_said_until_it_is_gone() {
        let mut app = app();
        let how = "`forge daemon install` starts this one's";
        app.update(Msg::AnotherBuild(how.into()));
        app.update(Msg::AnotherBuild(how.into()));
        let text = screen(&app, 80, 24);
        let said = text.matches("this one's").count();
        assert_eq!(said, 1, "{text}");
        let footer = text.lines().last().unwrap();
        assert!(
            footer.ends_with("! another build of Forge runs"),
            "{footer}"
        );
        let small = screen(&app, 60, 20);
        let footer = small.lines().last().unwrap();
        assert!(footer.contains("! another build"), "{footer}");
        app.update(Msg::Disconnected);
        app.update(Msg::Connected {
            daemon: "0.1.0".into(),
            factory: "acme".into(),
        });
        let text = screen(&app, 80, 24);
        assert!(text.contains("● Forge is on"), "{text}");
    }

    /// It isn't off, and waiting for it won't help: you open forge again.
    #[test]
    fn a_forged_of_another_version_says_to_open_forge_again() {
        let mut app = app();
        app.update(Msg::Disconnected);
        app.update(Msg::AnotherVersion);
        app.update(Msg::AnotherVersion);
        let text = flat(&screen(&app, 80, 24));
        let said = text.matches("/quit, then open `forge` again").count();
        assert_eq!(said, 1, "{text}");
        for (width, says) in [
            (164, "! another version of Forge runs · open it again"),
            (80, "! another version of Forge runs"),
            (60, "! open it again"),
        ] {
            let text = screen(&app, width, 24);
            let footer = text.lines().last().unwrap();
            assert!(footer.ends_with(says), "{footer}");
        }
        app.show(Screen::Board, Focus::Navigating);
        let text = flat(&screen(&app, 80, 24));
        assert!(
            text.contains("Another version of Forge runs now."),
            "{text}"
        );
        app.show(Screen::Chat, Focus::Typing);
        crate::tui::keys::tests::type_text(&mut app, "/quit");
        let enter = ratatui::crossterm::event::KeyCode::Enter;
        let effects = crate::tui::keys::tests::press(&mut app, enter);
        assert_eq!(effects, [Effect::Quit], "it closes without a forged to ask");
    }

    #[test]
    fn a_lost_daemon_is_shown_in_the_footer() {
        let mut app = app();
        app.update(Msg::Disconnected);
        for (width, says) in [
            (164, "× Forge stopped · waiting for it…"),
            (80, "× Forge stopped · waiting for it…"),
            (60, "× off"),
        ] {
            let text = screen(&app, width, 24);
            let footer = text.lines().last().unwrap();
            assert!(footer.ends_with(says), "{footer}");
            let keys = "   ⏎ send   esc screens, projects";
            assert!(footer.starts_with(keys), "{footer}");
        }
    }

    /// What waits on you is counted once above the page, where it's clicked.
    #[test]
    fn the_footer_leaves_what_waits_to_the_header() {
        use crate::tui::keys::asks::tests::{ask, show};
        let mut app = app();
        show(&mut app, vec![ask(7, "all", "cargo test", &["cargo test"])]);
        app.open_part(Part::Runs);
        let text = screen(&app, 164, 40);
        assert!(text.lines().next().unwrap().contains("◆ 1 waiting"));
        let footer = text.lines().last().unwrap();
        assert!(
            footer.ends_with("● Forge is on · no bot working"),
            "{footer}"
        );
    }

    /// How many bots work is said where the page doesn't show the line of
    /// each: not beside the sidebar or the factory's list, unless one that
    /// works is out of view there or its name leaves no room to say so. The
    /// factory's list has no line of a bot that isn't at work.
    #[test]
    fn the_footer_counts_the_bots_at_work_unless_the_page_shows_each() {
        let bot = |id: &str, status| BotInfo {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            status,
            run: None,
            card: None,
            notes: 0,
        };
        let mut app = app();
        // The bots, and a run of each that works.
        let there = |app: &mut App, bots: Vec<BotInfo>| {
            let at_work = bots.iter().filter(|b| b.status == BotStatus::Running);
            let runs = at_work.map(|b| RunSummary {
                bot: b.id.clone(),
                ..run(1, "all", RunStatus::Running)
            });
            app.update(Msg::Runs(runs.collect()));
            app.update(Msg::Bots(bots));
        };
        let counts = |app: &App, width, height| {
            let text = screen(app, width, height);
            text.lines().last().expect("a footer").contains(" working")
        };
        for (page, idle, at_work) in [
            (Screen::Chat, false, false),
            (Screen::Waiting, false, false),
            (Screen::Memory, false, false),
            (Screen::Factory, true, false),
            (Screen::Board, true, true),
            (Screen::Settings, true, true),
        ] {
            app.show(page, Focus::Within);
            for (status, said) in [(BotStatus::Idle, idle), (BotStatus::Running, at_work)] {
                there(&mut app, vec![bot("lead", status)]);
                assert_eq!(counts(&app, 164, 40), said, "{page:?} {status:?}");
            }
        }
        // Beside `bots`, each has a line that says nothing of its work.
        app.show(Screen::Factory, Focus::Within);
        app.pick_item_of_factory(crate::tui::factory::Item::Page(Part::Bots));
        app.update(Msg::Runs(Vec::new()));
        assert!(counts(&app, 164, 40), "what each is for");
        there(&mut app, vec![bot("lead", BotStatus::Running)]);
        app.show(Screen::Factory, Focus::Within);
        app.factory.open = true;
        assert!(!counts(&app, 164, 40), "the list beside what's picked");
        assert!(counts(&app, 109, 40), "what's picked has the page");
        // The last of many is below the sidebar's foot.
        app.show(Screen::Chat, Focus::Typing);
        let mut many: Vec<BotInfo> = (1..=30)
            .map(|n| bot(&format!("bot-{n}"), BotStatus::Idle))
            .collect();
        many[29].status = BotStatus::Running;
        there(&mut app, many.clone());
        assert!(counts(&app, 164, 30), "out of view");
        many.swap(0, 29);
        there(&mut app, many);
        assert!(!counts(&app, 164, 30), "in view");
        // One line for each, and no room for the words on it.
        let mut long = vec![bot("social-networking", BotStatus::Running)];
        long.extend((1..=30).map(|n| bot(&format!("bot-{n}"), BotStatus::Idle)));
        there(&mut app, long);
        assert!(!screen(&app, 100, 30).contains("social-networking working"));
        assert!(counts(&app, 100, 30), "its name alone");
    }
}
