//! Spec §20 criterion 17, what a screen holds: each app of the key modes'
//! fixtures, and apps of this test's own with more in each list, form and
//! ask than 24 rows hold, drawn at 80×24 and at 80 columns by enough rows
//! that nothing is cut. A row only the tall drawing has is fine when its
//! pane says at 24 rows that it holds more, or when a movement key the
//! footer shows brings it into view. What a screen hides otherwise is
//! listed in [`HIDDEN`], and the test fails once an entry no longer holds.

use super::tests::{FIXTURES, Fixture, keys, on, runs};
use crate::tui::app::{App, Focus, Msg, Part, Screen};
use crate::tui::keys::hints;
use crate::tui::keys::tests::{press, run, with_bots};
use crate::tui::knowledge::KnowledgeMsg;
use crate::tui::knowledge::tests::{knowledge, of_the_project};
use crate::tui::places::View;
use crate::tui::project::tests::forty;
use crate::tui::settings::lines::tests::{on_factory, project};
use crate::tui::settings::tests::on_settings;
use crate::tui::theme::Theme;
use crate::tui::view::tests::{buffer, composer_area};
use forge_proto::ArtifactInfo;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

const WIDTH: u16 = 80;
const SHORT: u16 = 24;
/// Taller than anything the fixtures hold.
const TALL: u16 = 400;
/// The most times a key is pressed while looking for a row.
const PRESSES: usize = 250;

/// Which of a fixture's two drawings an entry of [`HIDDEN`] is about.
#[derive(Clone, Copy)]
enum Details {
    On,
    Both,
}

impl Details {
    fn covers(self, on: bool) -> bool {
        match self {
            Self::On => on,
            Self::Both => true,
        }
    }
}

/// What a screen hides at 80×24 without a word today, by fixture, and why
/// in a few words. Each is for the person to decide on; none is to be
/// fixed by changing this test.
const HIDDEN: &[(&str, Details, &str)] = &[
    (
        "typing, a long ! output above",
        Details::On,
        "the chat's older rows scroll out at its top unsaid; pgup scrolls back, unnamed",
    ),
    (
        "a chat of 40 messages",
        Details::Both,
        "the chat's older rows scroll out at its top unsaid; pgup scrolls back, unnamed",
    ),
    (
        "typing a secret's value",
        Details::Both,
        "the settings above the secret scroll out unsaid while its value is typed",
    ),
    (
        "under the settings, a message",
        Details::Both,
        "the rest of the settings stay out of view while you write under them; esc gives \
         ↑/↓ back",
    ),
];

/// What a screen says when it holds more than it shows, besides a count
/// and `more` (`12 more`, `↓ 3 more rows`, `… 5 more lines · pgdn`).
const SAYS_MORE: &[&str] = &[
    "earlier step",
    "later step",
    "line above",
    "lines above",
    "· pgdn",
    "· pgup",
    "what it asks for is above",
    "⋯",
];

/// Whether `row` says its pane holds more than it shows: in words, or by
/// `…` on a row of its own where a part is cut short.
fn says_more(row: &str) -> bool {
    let counted = row
        .match_indices(" more")
        .any(|(at, _)| row[..at].ends_with(|c: char| c.is_ascii_digit()));
    counted || row == "…" || SAYS_MORE.iter().any(|s| row.contains(s))
}

/// Movement keys: what moves the selection or scrolls. `←/→` only where
/// it doesn't change the screen.
const MOVES: &[&str] = &["↑/↓", "←/→", "pgup/pgdn", "↓"];

/// A drawing's body cut into its panes, and its footer: side by side at
/// the dividers the header's rule marks, one above another at a rule
/// across the pane, whose words are the pane's under it. The prompt under
/// all of them is the last one, from edge to edge. Each pane is its
/// rows' text without the selection's marks. What's asked over the page is
/// one pane, and all there is: the page under it comes back with the key
/// that ends it. So is a list, over a screen, of what you could write.
fn panes(app: &App, height: u16) -> (Vec<Vec<String>>, String) {
    let drawn = buffer(app, &Theme::plain(), WIDTH, height);
    let rows: Vec<Vec<String>> = drawn
        .content()
        .chunks(usize::from(WIDTH))
        .map(|row| row.iter().map(|c| c.symbol().to_string()).collect())
        .collect();
    // The line under the open view covers the mark of one that starts there:
    // it runs down to the mark at its end, as the edge of a message doesn't.
    let ends = |at: usize| {
        let mut down = rows[2..].iter().map(|row| row[at].as_str());
        rows[2][at] == "│" && down.find(|cell| *cell != "│") == Some("┴")
    };
    let starts = |at: &usize| rows[1][*at] == "┬" || (rows[1][*at] == "━" && ends(*at));
    let dividers: Vec<usize> = (0..usize::from(WIDTH)).filter(starts).collect();
    // For each column, its panes from the top.
    let mut columns: Vec<Vec<Vec<String>>> = vec![vec![Vec::new()]; dividers.len() + 1];
    let footer = rows.last().map(|r| r.concat()).unwrap_or_default();
    if app.dialog.is_some() || app.completion().is_some() {
        let over = app.spots.last_pane().expect("its box");
        let across = usize::from(over.left())..usize::from(over.right());
        let down = usize::from(over.top())..usize::from(over.bottom());
        let text = rows[down]
            .iter()
            .map(|row| normal(&row[across.clone()].concat()));
        return (vec![text.filter(|row| !row.is_empty()).collect()], footer);
    }
    let prompt = composer_area(app, WIDTH, height).map(|area| usize::from(area.y) - 1);
    let (body, prompt) = match prompt {
        Some(rule) => (&rows[2..rule], &rows[rule..rows.len() - 2]),
        None => (&rows[2..rows.len() - 2], &rows[..0]),
    };
    if app.screen == Screen::Project {
        // Its columns scroll each by itself: what's beside a card isn't its.
        let parts = |row: &Vec<String>| {
            let row = row.concat().replace('›', " ");
            let parts = row.split("  ").map(normal);
            parts.filter(|part| !part.is_empty()).collect::<Vec<_>>()
        };
        let prompt = prompt.iter().flat_map(parts).collect();
        return (vec![body.iter().flat_map(parts).collect(), prompt], footer);
    }
    for row in body {
        let mut from = 0;
        for (column, to) in dividers.iter().chain([&row.len()]).enumerate() {
            let cells = &row[from..*to];
            let panes = &mut columns[column];
            // A rule may have words on it; no other row reaches both edges
            // of its pane with one.
            let ends = [cells.first(), cells.last()];
            if ends.iter().all(|c| c.is_some_and(|c| c == "─")) {
                panes.push(Vec::new());
            }
            let text = normal(&cells.concat());
            if !text.is_empty() {
                panes.last_mut().expect("a pane").push(text);
            }
            from = to + 1;
        }
    }
    let mut panes = columns.concat();
    if !prompt.is_empty() {
        let text = prompt.iter().map(|row| normal(&row.concat()));
        panes.push(text.filter(|row| !row.is_empty()).collect());
    }
    (panes, footer)
}

/// A row's words, without the selection's marks, the cursor, your bar or
/// rules.
fn normal(row: &str) -> String {
    let words: Vec<&str> = row
        .split(|c: char| c.is_whitespace() || "›‹▍▌│".contains(c))
        .filter(|w| !w.is_empty() && !w.chars().all(|c| "─━┄═".contains(c)))
        .collect();
    words.join(" ")
}

/// `fixture`'s app in a terminal `height` rows tall, its screen's details
/// on or off.
fn app(fixture: fn() -> App, on: bool, height: u16) -> App {
    let mut app = fixture();
    app.update(Msg::Resized {
        width: WIDTH,
        height,
    });
    if on != app.details.shown() {
        app.switch_details();
    }
    app
}

/// The movement keys the 80×24 footer of `app` shows.
fn moves(app: &App, footer: &str) -> Vec<KeyEvent> {
    hints::hints(app)
        .into_iter()
        .filter(|hint| {
            MOVES.contains(&hint.key.as_ref())
                && footer.contains(&format!("{} {}", hint.key, hint.does))
                && hint.does != "screens"
        })
        .flat_map(|hint| keys(&hint.key).0)
        .collect()
}

/// What `fixture`'s app, its details on or off, hides at 80×24 without a
/// word: by pane, the rows only the tall drawing has, in panes that don't
/// say they hold more, that no movement key brings into view.
fn hidden(fixture: fn() -> App, on: bool) -> Vec<(usize, String)> {
    let (tall, _) = panes(&app(fixture, on, TALL), TALL);
    let short_app = app(fixture, on, SHORT);
    let (short, footer) = panes(&short_app, SHORT);
    if tall.len() != short.len() {
        return vec![(0, "the panes differ from the tall drawing's".into())];
    }
    let says = |pane: &[String]| pane.iter().any(|r| says_more(r));
    let missing = |seen: &[Vec<String>]| -> Vec<(usize, String)> {
        tall.iter()
            .enumerate()
            .filter(|(pane, _)| !says(&short[*pane]))
            .flat_map(|(pane, rows)| {
                rows.iter()
                    .filter(move |row| !seen[pane].iter().any(|s| s.contains(row.as_str())))
                    .map(move |row| (pane, row.clone()))
            })
            .collect()
    };
    let mut seen = short.clone();
    // Each key pressed to its end, then each one back to its end.
    let keys = moves(&short_app, &footer);
    for (first, then) in keys.iter().flat_map(|a| keys.iter().map(move |b| (a, b))) {
        if missing(&seen).is_empty() {
            break;
        }
        let mut moved = app(fixture, on, SHORT);
        for key in [first, then] {
            pressed(&mut moved, *key, &mut seen);
        }
    }
    missing(&seen)
}

/// Presses `key` until nothing changes, adding each pane's rows drawn on
/// the way to `seen`.
fn pressed(app: &mut App, key: KeyEvent, seen: &mut [Vec<String>]) {
    let mut last = format!("{app:?}");
    for _ in 0..PRESSES {
        app.key(key);
        let (now, _) = panes(app, SHORT);
        let state = format!("{app:?}");
        if state == last || now.len() != seen.len() {
            return;
        }
        for (pane, rows) in now.into_iter().enumerate() {
            seen[pane].extend(rows);
        }
        last = state;
    }
}

fn said(on: bool) -> &'static str {
    if on { "details on" } else { "details off" }
}

#[test]
fn at_80_by_24_no_screen_hides_something_without_saying_so() {
    let mut wrong = Vec::new();
    // A fixture that fits proves nothing.
    for (name, fixture) in TALL_FIXTURES {
        for on in [false, true] {
            let (tall, _) = panes(&app(*fixture, on, TALL), TALL);
            let (short, _) = panes(&app(*fixture, on, SHORT), SHORT);
            let cut = tall.iter().zip(&short).any(|(t, s)| {
                t.iter()
                    .any(|row| !s.iter().any(|r| r.contains(row.as_str())))
            });
            if !cut {
                wrong.push(format!("{name}, {}: all of it fits in 24 rows", said(on)));
            }
        }
    }
    let all: Vec<&Fixture> = FIXTURES.iter().chain(TALL_FIXTURES).collect();
    for (name, fixture) in &all {
        for on in [false, true] {
            let rows = hidden(*fixture, on);
            let listed = HIDDEN
                .iter()
                .any(|(n, details, _)| n == name && details.covers(on));
            match (rows.first(), listed) {
                (Some((pane, row)), false) => wrong.push(format!(
                    "{name}, {}: {} rows of pane {pane} unsaid, the first: {row}",
                    said(on),
                    rows.len()
                )),
                (None, true) => wrong.push(format!(
                    "{name}, {}: in HIDDEN, but nothing is hidden now; take it off",
                    said(on)
                )),
                _ => {}
            }
        }
    }
    for (name, _, _) in HIDDEN {
        if !all.iter().any(|(n, _)| n == name) {
            wrong.push(format!("{name}: in HIDDEN, but no fixture has that name"));
        }
    }
    assert!(wrong.is_empty(), "at 80×24:\n{}", wrong.join("\n"));
}

/// The prompt's rule says when there's more below: it still parts the
/// messages from the prompt, so a scrolled chat has the same panes.
#[test]
fn a_chat_scrolled_up_has_the_panes_it_had() {
    let mut app = app(long_chat, false, SHORT);
    let (before, _) = panes(&app, SHORT);
    press(&mut app, KeyCode::PageUp);
    let (after, _) = panes(&app, SHORT);
    let text = crate::tui::view::tests::screen(&app, WIDTH, SHORT);
    assert!(text.contains("↓ newer messages"), "{text}");
    assert_eq!(after.len(), before.len(), "{text}");
}

/// Screens whose list has rows no key stops on, each with its keys on the
/// first line.
const WALKED: &[Fixture] = &[
    ("settings, nothing listed yet", on_settings),
    ("settings, a few of each part", on_factory),
    ("settings with 12 of each part", full_settings),
    // The first routine's view starts at it, below its part's text.
    ("settings, 30 routines", || {
        let mut app = on_factory();
        let list = app.routines.list.as_mut().expect("routines listed");
        let first = list.routines[0].clone();
        let named = |n| forge_proto::RoutineInfo {
            name: format!("review-{n}"),
            ..first.clone()
        };
        list.routines = (1..=30).map(named).collect();
        app
    }),
    // The project has text to bring into view above it and below it.
    ("settings, one project listed and 12 bots", || {
        let mut app = on_settings();
        app.update(Msg::Projects(Ok(vec![project("shop", true)])));
        let first = app.bots[0].clone();
        let named = |n| forge_proto::BotInfo {
            id: format!("bot-{n}"),
            ..first.clone()
        };
        app.bots = (1..=12).map(named).collect();
        app
    }),
    ("40 documents", many_documents),
    ("40 files of a project", many_project_files),
    ("40 documents, every one pinned", || {
        let mut app = many_documents();
        for document in app.knowledge.list.as_mut().expect("documents listed") {
            document.pinned = true;
        }
        app
    }),
    ("3 documents, every one pinned", || {
        let mut listed = knowledge();
        for document in &mut listed {
            document.pinned = true;
        }
        documents(listed)
    }),
    ("one document, by folder", || {
        let mut listed = knowledge();
        listed.truncate(1);
        let mut app = documents(listed);
        app.knowledge.folders = true;
        app
    }),
    ("5 documents, by folder", || {
        let mut app = documents(with_the_projects());
        app.knowledge.folders = true;
        app
    }),
    ("5 documents", || documents(with_the_projects())),
];

/// The factory's three documents and the main project's two.
fn with_the_projects() -> Vec<ArtifactInfo> {
    let mut listed = knowledge();
    listed.extend(of_the_project("shop"));
    listed
}

/// The test above is content with a row any of the footer's keys brings
/// into view in either direction; here `↓` alone does, and `↑` alone.
#[test]
fn walking_settings_and_documents_either_way_shows_every_row_of_the_list() {
    for (name, fixture) in WALKED {
        for on in [false, true] {
            let (tall, _) = panes(&app(*fixture, on, TALL), TALL);
            let mut walked = app(*fixture, on, SHORT);
            for code in [KeyCode::Down, KeyCode::Up] {
                let mut seen = Vec::new();
                let mut last = String::new();
                for _ in 0..PRESSES {
                    let at = format!("{name}, {}, {code:?}", said(on));
                    // Settings reads past its selected line to show rows
                    // no line stands on; nothing acts on it meanwhile.
                    let reading = walked.settings.read.is_some();
                    assert!(
                        marks_a_line(&walked) || reading,
                        "{at}: the selected line is cut"
                    );
                    seen.extend(panes(&walked, SHORT).0.swap_remove(0));
                    last = format!("{walked:?}");
                    // Up from the first line leaves the list.
                    walked.key(KeyEvent::from(code));
                    if walked.focus() != Focus::Within || format!("{walked:?}") == last {
                        break;
                    }
                }
                let ended = walked.focus() != Focus::Within || format!("{walked:?}") == last;
                assert!(ended, "{name}: more lines than {PRESSES}");
                let missed: Vec<&String> = tall[0]
                    .iter()
                    .filter(|row| !seen.iter().any(|s: &String| s.contains(row.as_str())))
                    .collect();
                assert!(
                    missed.is_empty(),
                    "{name}, {}, {code:?}: never drawn: {missed:?}",
                    said(on)
                );
            }
        }
    }
}

/// Whether the selected line's mark is drawn in the body at 80×24.
fn marks_a_line(app: &App) -> bool {
    let drawn = buffer(app, &Theme::plain(), WIDTH, SHORT);
    let body = usize::from(WIDTH) * 2..usize::from(WIDTH) * usize::from(SHORT - 2);
    drawn.content()[body].iter().any(|c| c.symbol() == "›")
}

/// Apps of this test's own, each with more than 24 rows hold.
const TALL_FIXTURES: &[Fixture] = &[
    ("a chat of 40 messages", long_chat),
    ("a project of 40 cards", || {
        let mut app = forty();
        crate::tui::project::tests::on(&mut app, 79);
        app
    }),
    ("40 cards of a bot", much_work),
    ("a project of 40 long titles", full_board),
    ("a card with a long description and 30 comments", long_card),
    ("40 runs, one of 40 steps", many_runs),
    ("30 routines", many_routines),
    ("a log of 60 events", long_log),
    ("40 documents", many_documents),
    ("40 files of a project", many_project_files),
    ("40 memories", many_memories),
    ("settings with 12 of each part", full_settings),
    ("waiting, 30 asks", many_asks),
    ("an ask with a long command", long_command),
    ("first launch, 30 bots", many_starters),
];

/// A long line: what a bot or you wrote, wrapped over several rows.
fn long(n: usize) -> String {
    format!("item {n} says {}", "a few other words ".repeat(8))
}

fn long_chat() -> App {
    use crate::tui::app::tests::{message, posted};
    let mut app = with_bots();
    for seq in 1..=40 {
        let said = message(seq, "all", "developer", "bot", &format!("message {seq}"));
        app.update(posted(seq, &said));
    }
    app
}

/// `n` cards, most in the backlog, as on a busy board.
fn cards(n: u64) -> Vec<forge_proto::CardInfo> {
    use crate::tui::board::tests::card;
    use forge_proto::CardColumn;
    let columns = [
        CardColumn::Backlog,
        CardColumn::Ready,
        CardColumn::InProgress,
        CardColumn::Review,
        CardColumn::Done,
    ];
    (1..=n)
        .map(|n| {
            let column = match n {
                ..=25 => CardColumn::Backlog,
                _ => columns[usize::try_from(n).unwrap() % columns.len()],
            };
            card(n, column, &format!("card {n}: {}", long(0)))
        })
        .collect()
}

fn full_board() -> App {
    use crate::tui::board::BoardMsg;
    use crate::tui::keys::project::tests::on_board;
    let mut app = on_board();
    app.update(Msg::Board(BoardMsg::Loaded(forge_proto::BoardInfo {
        project: "shop".into(),
        columns: crate::tui::board::tests::five(),
        cards: cards(40),
    })));
    app
}

/// What a bot with all of those cards works on.
fn much_work() -> App {
    let mut app = full_board();
    let mut board = app.board.info.clone().expect("a full one");
    // Its page has the cards of every project.
    board.project = forge_proto::ALL.into();
    app.go_to_bot("developer", View::Work);
    app.update(Msg::Board(crate::tui::board::BoardMsg::Loaded(board)));
    app
}

fn long_card() -> App {
    use crate::tui::board::BoardMsg;
    use forge_proto::{CardDetail, EventRecord};
    let mut app = full_board();
    press(&mut app, KeyCode::Enter);
    let mut card = app.board.current().cloned().expect("a card on the board");
    card.description = (1..=30).map(long).collect::<Vec<_>>().join("\n");
    let texts: Vec<String> = (1..=30).map(long).collect();
    let said: Vec<_> = texts
        .iter()
        .map(|text| ("qa", "bot", text.as_str()))
        .collect();
    crate::tui::board::tests::written_on(&mut app, card.number, &said);
    let event = |seq| EventRecord {
        seq,
        factory: "acme".into(),
        ts_ms: 0,
        kind: "card.moved".into(),
        subject: format!("card:{}", card.number),
        data: serde_json::json!({ "column": "ready", "by": "you" }),
    };
    app.update(Msg::Board(BoardMsg::Opened(Box::new(CardDetail {
        columns: Vec::new(),
        card: card.clone(),
        description_by: card.created_by.clone(),
        activity: (1..=30).map(event).collect(),
        works: None,
    }))));
    app
}

fn many_runs() -> App {
    use crate::tui::view::tests::{detail, step};
    use forge_proto::{RunStatus, StepKind, StepStatus};
    let mut app = runs(Part::Runs);
    let all: Vec<_> = (1..=40)
        .rev()
        .map(|n| run(n, "all", RunStatus::Completed))
        .collect();
    app.update(Msg::Runs(all.clone()));
    let mut d = detail(&all[0]);
    d.steps = (1..=40)
        .map(|n| {
            let summary = format!("read_file src/{n}.rs");
            step(
                n,
                StepKind::ToolCall,
                Some("read_file"),
                &summary,
                StepStatus::Finished,
            )
        })
        .collect();
    app.update(Msg::Run(Box::new(d)));
    app
}

fn many_routines() -> App {
    use crate::tui::routines::RoutinesMsg;
    use forge_proto::{RoutineAction, RoutineInfo, RoutineList, RoutineSwitch};
    let mut app = runs(Part::Overview);
    let routine = |n| RoutineInfo {
        name: format!("review-{n}"),
        on: forge_proto::TriggerKind::Commit,
        when: "on a commit to main".into(),
        project: None,
        action: RoutineAction::Bot {
            bot: "reviewer".into(),
        },
        instruction: long(n),
        guards: vec!["once for each event".into()],
        switch: RoutineSwitch::On,
        last: None,
        next_ms: None,
    };
    app.update(Msg::Routines(RoutinesMsg::Listed(RoutineList {
        host: Some("erik-mbp".into()),
        here: true,
        this_mac: Some("erik-mbp".into()),
        paused_at_ms: None,
        routines: (1..=30).map(routine).collect(),
    })));
    app
}

fn long_log() -> App {
    let mut app = runs(Part::Log);
    // A minute apart, so no two rows read the same.
    let event = |seq| forge_proto::EventRecord {
        seq,
        factory: "acme".into(),
        ts_ms: seq * 60_000,
        kind: "run.queued".into(),
        subject: String::new(),
        data: serde_json::json!({}),
    };
    app.update(Msg::Log {
        search: String::new(),
        events: (1..=60).map(event).collect(),
    });
    app
}

/// The Knowledge screen with `listed`, its keys in the list.
fn documents(listed: Vec<ArtifactInfo>) -> App {
    let mut app = on(Screen::Knowledge, Focus::Within);
    app.update(Msg::Knowledge(KnowledgeMsg::Listed(listed)));
    app
}

/// 40 documents, the selected one's text longer than the screen.
fn many_documents() -> App {
    use forge_proto::ArtifactKind;
    let document = |id| ArtifactInfo {
        id,
        kind: if id % 2 == 0 {
            ArtifactKind::Decision
        } else {
            ArtifactKind::Brief
        },
        title: format!("document {id}"),
        path: format!("knowledge/briefs/document-{id}.md"),
        pinned: false,
        by: Some("Onur".into()),
        run: Some(id),
        at_ms: Some(1_765_022_400_000),
    };
    let mut app = documents((1..=40).map(document).collect());
    let text: Vec<String> = (1..=60).map(long).collect();
    let id = app.knowledge.current().expect("a document selected").id;
    app.update(Msg::Knowledge(KnowledgeMsg::Shown {
        id,
        text: Ok(text.join("\n")),
    }));
    app
}

/// The same of a project, with details on over a text longer than the screen.
fn many_project_files() -> App {
    use crate::tui::project_files::tests::{four, listed, open, sends};
    let mut app = forty();
    let first = four().remove(0);
    let file = |number| forge_proto::FileInfo {
        number,
        name: format!("file-{number}.md"),
        ..first.clone()
    };
    listed(&mut app, (1..=40).map(file).collect());
    app.switch_details();
    open(&mut app);
    let text: Vec<String> = (1..=60).map(long).collect();
    sends(&mut app, &text.join("\n"));
    app
}

fn many_memories() -> App {
    use crate::tui::memory::tests::{listed, memory};
    let mut app = with_bots();
    app.go_to_bot("developer", View::Memory);
    let all = (1..=40).map(|id| memory(id, &long(usize::try_from(id).unwrap())));
    app.update(listed(all.collect()));
    app
}

/// Settings with 12 projects, routines, secrets and servers each.
fn full_settings() -> App {
    use crate::tui::routines::RoutinesMsg;
    use crate::tui::secrets::SecretsMsg;
    use crate::tui::secrets::tests::{secret, server};
    use crate::tui::settings::lines::tests::routine;
    use forge_proto::{McpConnect, RoutineList, RoutineSwitch};
    let mut app = on_factory();
    let projects = (1..=12).map(|n| project(&format!("project-{n}"), n == 1));
    app.update(Msg::Projects(Ok(projects.collect())));
    let routines = (1..=12).map(|n| routine(&format!("review-{n}"), RoutineSwitch::On));
    app.update(Msg::Routines(RoutinesMsg::Listed(RoutineList {
        host: Some("erik-mbp".into()),
        here: true,
        this_mac: Some("erik-mbp".into()),
        paused_at_ms: None,
        routines: routines.collect(),
    })));
    let secrets = (1..=12).map(|n| secret(&format!("SECRET_{n}"), n % 2 == 0));
    let servers = (1..=12).map(|n| server(&format!("server-{n}"), McpConnect::Token));
    app.update(Msg::Secrets(SecretsMsg::Listed(
        secrets.collect(),
        servers.collect(),
    )));
    app
}

fn many_asks() -> App {
    use crate::tui::keys::asks::tests::{ask, settle};
    let mut app = with_bots();
    let asks = (1..=30).map(|id| ask(id, "shop", &format!("cargo test --test t{id}"), &[]));
    app.update(Msg::Asks(asks.collect()));
    app.open_waiting();
    settle(&mut app);
    app
}

fn long_command() -> App {
    use crate::tui::keys::asks::tests::{ask, show};
    let mut app = with_bots();
    app.open("shop");
    let line: Vec<String> = (1..=40)
        .map(|n| format!("cargo test --test t{n}"))
        .collect();
    show(
        &mut app,
        vec![ask(7, "shop", &line.join(" && "), &["cargo test …"])],
    );
    app
}

/// First launch's list with 30 starter bots.
fn many_starters() -> App {
    use crate::tui::first_launch::tests::picking;
    let mut app = picking();
    let form = app.launch.as_mut().expect("first launch's form");
    let first = form.picks[0].clone();
    form.picks = (1..=30)
        .map(|n| {
            let mut pick = first.clone();
            pick.bot.id = format!("bot-{n}");
            pick.bot.name = format!("bot-{n}");
            pick
        })
        .collect();
    app
}
