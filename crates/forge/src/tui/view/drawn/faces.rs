//! Bots' faces (spec §17.4): what loads beside one and what can't be read,
//! every shape in every hue on every ground, and what a face does in a row
//! that's lit. Unlike the other screens these are printed in their colors:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge drawn::faces -- --nocapture --test-threads 1
//! ```

use super::{assert_holds, buffer, rows};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Focus, Msg, Screen};
use crate::tui::board::BoardMsg;
use crate::tui::keys::tests::{run, type_text, with_bots};
use crate::tui::memory::tests::listed;
use crate::tui::messages::tests::{none_said, unread};
use crate::tui::mouse::tests::at;
use crate::tui::places::View;
use crate::tui::project::tests::{SMALL, SMALLEST};
use crate::tui::projects::tests::{listed as projects, shop};
use crate::tui::stands;
use crate::tui::theme::Theme;
use crate::tui::view::cursor::Cursor;
use crate::tui::view::rows::{Row, paint};
use crate::tui::view::tests::bot;
use crate::tui::view::{MARGIN, avatar, draw};
use forge::faces::Characters;
use forge_proto::{BoardInfo, BotStatus, Face, LEAD_CHAT, ProjectInfo, RunStatus, WaitReason};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::{Buffer, Cell};
use ratatui::crossterm::event::{MouseButton, MouseEventKind};
use ratatui::style::{Color, Modifier};
use ratatui::text::Span;
use std::fmt::Write as _;

const WHY: &str = "the database is busy";

/// A tick at which a face that looks around has its left eye closed.
const LOOKS_LEFT: usize = 2;

/// A page by its name, its size, and the rows of it that faces.md draws.
type State = (&'static str, (u16, u16), fn() -> App, &'static str);

const STATES: &[State] = &[
    (
        "A bot's work, loading",
        SMALLEST,
        work,
        "   🬪🬹🬘 developer\n   loading…",
    ),
    (
        "A bot's work, failed",
        SMALLEST,
        work_failed,
        "   🬣🬹🬘 developer\n   × can't be read: the database is busy",
    ),
    (
        "A bot's work, loading",
        SMALL,
        work,
        "   █▄▄▄ █  loading…\n    ▀▀▀▀",
    ),
    (
        "A bot's work, failed",
        SMALL,
        work_failed,
        "   █ ▄▄ █  × can't be read: the database is busy\n    ▀▀▀▀",
    ),
    (
        "A bot's memory, loading",
        SMALL,
        || on_page(View::Memory),
        "   🬪🬹🬘 loading…",
    ),
    (
        "A bot's memory, failed",
        SMALL,
        || {
            let mut app = on_page(View::Memory);
            app.update(Msg::Memories {
                bot: "developer".into(),
                answer: Err(WHY.into()),
            });
            app
        },
        "   × can't be read: the database is busy",
    ),
    (
        "The factory's chat, loading",
        SMALL,
        factorys_chat,
        "   🬻█🬶 loading…",
    ),
    (
        "The factory's chat, failed",
        SMALL,
        || {
            let mut app = factorys_chat();
            unread(&mut app, LEAD_CHAT, WHY);
            app
        },
        "       × what was said didn't load: the database is busy",
    ),
];

/// Forge is reached, lead leads and nobody works.
fn app() -> App {
    let mut app = with_bots();
    app.update(Msg::Connected {
        daemon: "0.1.0".into(),
        factory: "acme".into(),
    });
    app.update(projects(vec![ProjectInfo {
        answers: Some("lead".into()),
        ..shop(&["developer"])
    }]));
    app
}

/// The cards are read, and there are none.
fn no_cards(app: &mut App) {
    app.update(Msg::Board(BoardMsg::Loaded(BoardInfo {
        project: app.board.picked.clone(),
        columns: Vec::new(),
        cards: Vec::new(),
    })));
}

fn on_page(view: View) -> App {
    let mut app = app();
    app.go_to_bot("developer", view);
    app
}

fn work() -> App {
    let mut app = on_page(View::Work);
    app.board.info = None;
    app
}

fn work_failed() -> App {
    let mut app = work();
    app.update(Msg::Board(BoardMsg::Failed(WHY.into())));
    app
}

fn factorys_chat() -> App {
    let mut app = app();
    app.go_to_chat(LEAD_CHAT, Focus::Navigating);
    app
}

/// `drawn` as a terminal shows it, by its escape codes.
fn painted(drawn: &Buffer) -> String {
    let mut out = String::new();
    for row in drawn.content().chunks(usize::from(drawn.area.width)) {
        let mut before = String::from("0");
        for cell in row {
            let codes = codes(cell);
            if codes != before {
                write!(out, "\u{1b}[{codes}m").expect("a string takes it");
                before = codes;
            }
            out.push_str(cell.symbol());
        }
        out.push_str("\u{1b}[0m\n");
    }
    out
}

/// The numbers of `cell`'s style, on top of none.
fn codes(cell: &Cell) -> String {
    let mut codes = String::from("0");
    for (modifier, code) in [(Modifier::BOLD, ";1"), (Modifier::REVERSED, ";7")] {
        if cell.modifier.contains(modifier) {
            codes.push_str(code);
        }
    }
    for (color, layer) in [(cell.fg, 38), (cell.bg, 48)] {
        if let Color::Rgb(r, g, b) = color {
            write!(codes, ";{layer};2;{r};{g};{b}").expect("a string takes it");
        }
    }
    codes
}

#[test]
fn what_loads_beside_a_face_as_drawn() {
    for (name, size, state, sketch) in STATES {
        for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let mut app = state();
            app.settings.characters = Characters::Sextants;
            app.frame = LOOKS_LEFT;
            let (width, height) = *size;
            app.update(Msg::Resized { width, height });
            let drawn = buffer(&app, &t, width, height);
            let name = format!("{name}, {width}×{height}, {colors}");
            println!("\n== {name}\n\n{}", painted(&drawn));
            assert_holds(&rows(&drawn), sketch, &name);
            assert_eq!(app.animating(), name.contains("loading"), "{name}");
        }
    }
}

const SHAPES: u8 = 12;
/// The columns of a face and the blank one after it.
const APART: u16 = 4;

/// A bot for each shape in each hue.
fn of_every_face() -> App {
    let mut app = app();
    let hues = u8::try_from(Theme::BOT_HUES).expect("a few");
    let faces = (0..SHAPES).flat_map(|shape| (0..hues).map(move |hue| Face { shape, hue }));
    let bots = faces.map(|face| {
        let mut bot = bot(
            &format!("{}-{}", face.shape, face.hue),
            BotStatus::Idle,
            None,
        );
        bot.face = face;
        bot
    });
    app.update(Msg::Bots(bots.collect()));
    app
}

/// Every shape under each other and every hue beside each other, on the
/// canvas, then on a panel, then in lit rows.
fn every_face(app: &App, t: &Theme) -> Buffer {
    let hues = Theme::BOT_HUES;
    let width = MARGIN + u16::try_from(hues).expect("a few") * APART;
    let rows = |app: &App| -> Vec<Row> {
        let row = |shape| {
            let faces = (0..hues).map(|hue| avatar::still(app, t, &format!("{shape}-{hue}")));
            let spans = faces.flat_map(|face| [face, Span::raw(" ")]);
            Row::new(MARGIN, spans.collect())
        };
        (0..SHAPES).map(row).collect()
    };
    let on_panel = rows(app).into_iter().map(|row| row.over(width, t.panel));
    let on_panel: Vec<Row> = on_panel.collect();
    let all = [rows(app), on_panel, Cursor::Lit.rows(t, rows(app), width)].concat();
    let height = u16::try_from(all.len()).expect("a few rows");
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("a terminal");
    let paint_all = |frame: &mut ratatui::Frame<'_>| {
        let area = frame.area();
        frame.buffer_mut().set_style(area, t.canvas);
        paint(frame, area, &all);
    };
    terminal.draw(paint_all).expect("drawn");
    terminal.backend().buffer().clone()
}

/// Its cells have its bot's hue and the ground of the row, and are never
/// reversed: its gaps would be its pixels.
#[test]
fn every_face_in_every_hue_as_drawn() {
    let mut app = of_every_face();
    for (characters, of) in [
        (Characters::Sextants, "sextants"),
        (Characters::Quadrants, "quadrants"),
    ] {
        app.settings.characters = characters;
        for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
            let drawn = every_face(&app, &t);
            println!("\n== Every face, {of}, {colors}\n\n{}", painted(&drawn));
            for y in 0..drawn.area.height {
                let ground = [t.canvas, t.panel, t.picked][usize::from(y / u16::from(SHAPES))];
                for x in MARGIN..drawn.area.width {
                    let cell = &drawn[(x, y)];
                    let at = format!("{of}, {colors}, column {x}, row {y}");
                    let bg = ground.bg.unwrap_or_default();
                    assert_eq!(cell.bg, bg, "{at}");
                    let (hue, cell_of_it) = ((x - MARGIN) / APART, (x - MARGIN) % APART);
                    let is_face = cell_of_it < APART - 1;
                    if is_face {
                        let hue = t.bots[usize::from(hue)].fg.unwrap_or_default();
                        assert_eq!(cell.fg, hue, "{at}");
                    }
                    let lit = ground.add_modifier.contains(Modifier::REVERSED);
                    let reversed = cell.modifier.contains(Modifier::REVERSED);
                    assert_eq!(reversed, lit && !is_face, "{at}");
                }
            }
        }
    }
}

/// `app` with colors off as you see it, what the mouse has picked lit.
fn without_color(app: &mut App, (width, height): (u16, u16)) -> Buffer {
    app.settings.colors = false;
    app.update(Msg::Resized { width, height });
    let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("a terminal");
    terminal.draw(|frame| draw(frame, app)).expect("drawn");
    terminal.backend().buffer().clone()
}

/// Which cells are reversed in the row that has `words`: the one before
/// developer's face, the face's own, and the one after.
fn reversed_at_face(drawn: &Buffer, words: &str) -> [bool; 5] {
    println!("\n== {words}, NO_COLOR\n\n{}", painted(drawn));
    let shown = rows(drawn);
    let y = shown.iter().position(|row| row.contains(words));
    let y = y.unwrap_or_else(|| panic!("no {words}:\n{}", shown.join("\n")));
    let face = shown[y].find("▚▄▞").expect("its face");
    let face = shown[y][..face].chars().count();
    [0, 1, 2, 3, 4].map(|n| {
        let x = u16::try_from(face - 1 + n).expect("a column");
        let y = u16::try_from(y).expect("a row");
        drawn[(x, y)].modifier.contains(Modifier::REVERSED)
    })
}

const BUT_THE_FACE: [bool; 5] = [true, false, false, false, true];

#[test]
fn without_color_a_lit_row_is_reversed_but_for_its_face() {
    let mut app = on_page(View::Work);
    no_cards(&mut app);
    app.put_keys(Focus::Navigating);
    let shown = without_color(&mut app, (120, 32));
    let lit = reversed_at_face(&shown, " › ▚▄▞ developer");
    assert_eq!(lit, BUT_THE_FACE, "in the sidebar");

    let mut app = factorys_chat();
    app.put_keys(Focus::Typing);
    type_text(&mut app, "ask @dev");
    let shown = without_color(&mut app, SMALL);
    let lit = reversed_at_face(&shown, "▚▄▞ @developer");
    assert_eq!(lit, BUT_THE_FACE, "in the list of names");
}

/// What you pick with the mouse is lit whole, or it would seem that the face
/// isn't picked.
#[test]
fn without_color_text_picked_with_the_mouse_is_reversed_with_its_face() {
    let mut app = factorys_chat();
    let said = message(1, LEAD_CHAT, "developer", "bot", "Done.");
    app.update(posted(1, &said));
    let head = "▚▄▞ developer";
    let shown = rows(&without_color(&mut app, SMALL));
    let y = shown.iter().position(|row| row.contains(head));
    let y = u16::try_from(y.expect("its head")).expect("a row");
    let button = MouseButton::Left;
    app.mouse(at(MouseEventKind::Down(button), 0, y));
    app.mouse(at(MouseEventKind::Drag(button), SMALL.0 - 1, y));
    // Not resized again, which would end it.
    let mut terminal = Terminal::new(TestBackend::new(SMALL.0, SMALL.1)).expect("a terminal");
    terminal.draw(|frame| draw(frame, &app)).expect("drawn");
    let picked = reversed_at_face(terminal.backend().buffer(), head);
    assert_eq!(picked[1..], [true; 4]);
}

#[test]
fn a_bots_own_page_looks_around_while_it_works() {
    let mut app = on_page(View::Work);
    let (width, height) = SMALL;
    app.update(Msg::Resized { width, height });
    no_cards(&mut app);
    app.frame = LOOKS_LEFT;
    let holds = |app: &App, face: &str, when: &str| {
        let shown = rows(&buffer(app, &Theme::color(), width, height));
        let there = shown.iter().any(|row| row.starts_with(face));
        assert!(there, "{when}:\n{}", shown.join("\n"));
    };
    let (still, looks) = ("   █ ▄▄ █  ", "   █▄▄▄ █  ");
    holds(&app, still, "idle");
    works(&mut app);
    holds(&app, looks, "at work");
    app.update(Msg::Disconnected);
    holds(&app, still, "Forge isn't reached");
}

/// developer works in shop's chat on run 150, and 151 is queued behind it,
/// which is the one its status is of.
fn works(app: &mut App) {
    app.update(Msg::Runs(vec![
        run(151, "shop", RunStatus::Queued),
        run(150, "shop", RunStatus::Running),
    ]));
    let mut bots = app.bots.clone();
    let developer = bots.iter_mut().find(|bot| bot.id == "developer");
    let developer = developer.expect("developer");
    (developer.status, developer.run) = (BotStatus::Queued, Some(151));
    developer.standing = stands::bot(developer.status);
    app.update(Msg::Bots(bots));
}

/// Whether `app`, drawn with these characters, is drawn again by itself.
fn moves(app: &mut App, characters: Characters) -> bool {
    app.settings.characters = characters;
    buffer(app, &Theme::color(), SMALL.0, SMALL.1);
    app.animating()
}

#[test]
fn a_page_without_a_face_that_moves_is_still_while_a_bot_works() {
    for screen in [Screen::Settings, Screen::Knowledge, Screen::Waiting] {
        let mut app = app();
        works(&mut app);
        app.show(screen, Focus::Within);
        assert!(!moves(&mut app, Characters::Sextants), "{screen:?}");
    }
}

/// Also where a newer run of the bot is queued behind the one at work.
#[test]
fn a_chat_moves_while_a_bot_works_there_but_not_in_quadrants() {
    let mut app = app();
    works(&mut app);
    app.go_to_chat("shop", Focus::Navigating);
    let asked = message(1, "shop", "you", "you", "Fix the export.");
    app.update(posted(1, &asked));
    assert!(!moves(&mut app, Characters::Quadrants));
    assert!(moves(&mut app, Characters::Sextants));
    app.go_to_chat(LEAD_CHAT, Focus::Navigating);
    none_said(&mut app, LEAD_CHAT);
    assert!(!moves(&mut app, Characters::Sextants), "it's elsewhere");
    app.go_to_chat("shop", Focus::Navigating);
    app.update(Msg::Disconnected);
    assert!(!moves(&mut app, Characters::Sextants), "nobody knows");
}

#[test]
fn the_big_face_moves_in_quadrants_too() {
    let mut app = on_page(View::Work);
    no_cards(&mut app);
    for characters in [Characters::Quadrants, Characters::Sextants] {
        app.update(Msg::Runs(Vec::new()));
        assert!(!moves(&mut app, characters), "{characters:?}, idle");
        works(&mut app);
        assert!(moves(&mut app, characters), "{characters:?}, at work");
        let mut asks_a_bot = run(150, "shop", RunStatus::Waiting);
        stands::now(
            &mut asks_a_bot,
            RunStatus::Waiting,
            Some(WaitReason::Question),
        );
        app.update(Msg::Runs(vec![asks_a_bot]));
        assert!(moves(&mut app, characters), "{characters:?}, still at work");
    }
}

#[test]
fn a_page_is_still_once_what_it_loaded_is_there() {
    let loads = |mut app: App, there: &dyn Fn(&mut App)| {
        assert!(moves(&mut app, Characters::Sextants), "{:?}", app.screen);
        there(&mut app);
        assert!(!moves(&mut app, Characters::Sextants), "{:?}", app.screen);
    };
    loads(work(), &no_cards);
    loads(factorys_chat(), &|app| none_said(app, LEAD_CHAT));
    loads(on_page(View::Memory), &|app| {
        app.update(listed(Vec::new()));
    });
}

#[test]
fn what_loads_moves_no_face_that_isnt_drawn() {
    let mut chat = app();
    chat.go_to_chat("shop", Focus::Navigating);
    let shown = rows(&buffer(&chat, &Theme::color(), SMALL.0, SMALL.1));
    assert!(shown.iter().any(|row| row.trim() == "loading…"));
    assert!(!moves(&mut chat, Characters::Sextants), "it's no one bot's");

    let mut memory = on_page(View::Memory);
    let (width, height) = SMALL;
    memory.update(Msg::Resized { width, height });
    memory.put_keys(Focus::Places);
    let over_it = moves(&mut memory, Characters::Sextants);
    assert!(!over_it, "the places stand over it");
    memory.put_keys(Focus::Navigating);
    assert!(moves(&mut memory, Characters::Sextants));
}
