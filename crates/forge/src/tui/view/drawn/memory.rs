//! A bot's memory (docs/design/memory.md), beside the drawing's rows. To
//! print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge a_bots_memory_as_drawn -- --nocapture --test-threads 1
//! ```

use super::assert_holds;
use super::sidebar::acme::acme;
use super::sidebar::print;
use crate::tui::app::{App, Focus, Msg};
use crate::tui::memory::tests::{listed_with, memory, of_project};
use crate::tui::project::tests::{BIG, SMALL, SMALLEST};
use crate::tui::view::factory::tests::local;
use forge_proto::{MemoryGone, MemoryInfo, MemoryWent, MemoryWhose};
use jiff::civil::date;

type State = (&'static str, fn() -> App);

const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

const LIT: &str = "A memory lit";
const GONE: &str = "One that's gone lit";
const MARKED: &str = "A marked one lit";
const CUT: &str = "One that its row cuts";
const NOT_KNOWN: &str = "Before reasons and projects were kept";
const DROPPED: &str = "Dropped in a chat";
const MADE_ROOM: &str = "Yours, for every project, that made room";
const DELETED: &str = "Yours that you deleted";
const EMPTY: &str = "None yet";

const STATES: &[State] = &[
    (LIT, || lit(kept(), vec![npm()], 1)),
    ("The same, from the header", || {
        let mut app = lit(kept(), vec![npm()], 1);
        app.put_keys(Focus::Navigating);
        app
    }),
    (GONE, || lit(kept(), vec![npm(), orders()], 6)),
    (MARKED, || lit(kept(), vec![npm()], 4)),
    (CUT, || {
        let mut all = kept();
        all[4].text = "Test cards go to the sandbox, which answers 503 at times. Wait a minute \
                       and try the same card again, at most three times."
            .into();
        lit(all, Vec::new(), 5)
    }),
    (NOT_KNOWN, || {
        let mut all = kept();
        all.push(MemoryInfo {
            whose: MemoryWhose::NotKnown,
            why: None,
            place: Some("#71".into()),
            ..memory(9, "The codes for logging in last ten minutes.")
        });
        lit(all, Vec::new(), 9)
    }),
    (DROPPED, || lit(kept(), vec![npm(), orders()], 7)),
    (MADE_ROOM, || {
        let mut gone = went(yours(10), MemoryWent::MadeRoom, 1);
        gone.whose = MemoryWhose::EveryProject;
        lit(kept(), vec![gone], 10)
    }),
    (DELETED, || {
        lit(kept(), vec![went(yours(10), MemoryWent::Deleted, 1)], 10)
    }),
    ("Many, the last lit", || {
        let many = (20..60).map(|id| of_project("shop", id, &format!("Note number {id}.")));
        lit(many.collect(), vec![npm()], 6)
    }),
    (EMPTY, || opened(Vec::new(), Vec::new())),
    ("Loading", at_the_page),
    ("One that can't be read", || {
        let mut app = at_the_page();
        app.update(Msg::Memories {
            bot: "developer".into(),
            answer: Err("the database is locked".into()),
        });
        app
    }),
];

/// Noon on the day of the drawing, whose rows name days.
fn noon() -> i64 {
    local(date(2026, 12, 30).at(12, 0, 0, 0))
}

fn at_the_page() -> App {
    let mut app = acme();
    app.now_ms = noon();
    app.open_memory("developer");
    app
}

fn opened(memories: Vec<MemoryInfo>, gone: Vec<MemoryInfo>) -> App {
    let mut app = at_the_page();
    app.update(listed_with(memories, gone));
    app
}

fn lit(memories: Vec<MemoryInfo>, gone: Vec<MemoryInfo>, id: i64) -> App {
    let mut app = opened(memories, gone);
    app.memory.selected = Some(id);
    assert_eq!(app.memory_lit().map(|m| m.id), Some(id));
    app
}

/// The drawing's memories that stand, each by its place as its id.
fn kept() -> Vec<MemoryInfo> {
    let read_file = MemoryInfo {
        tags: vec!["tools".into(), "read-file".into()],
        why: Some("each sed stopped you until you allowed it".into()),
        place: Some("#84".into()),
        last_used_at_ms: Some(noon() - 43 * MINUTE),
        ..memory(1, "Read parts of files with read_file, never with sed.")
    };
    let say = MemoryInfo {
        tainted: false,
        ..yours(2)
    };
    let postgres = "The import's tests need Postgres up: start it first.";
    let header = MemoryInfo {
        tainted: true,
        why: Some("the page on the bank's format says so".into()),
        place: Some("#83".into()),
        ..of_project("shop", 4, "The bank's CSV has two header rows.")
    };
    let cards = "Test cards go to the sandbox, which answers 503 at times.";
    vec![
        read_file,
        say,
        of_project("shop", 3, postgres),
        header,
        of_project("checkout", 5, cards),
    ]
}

/// One you wrote when you still could, so nothing says why.
fn yours(id: i64) -> MemoryInfo {
    MemoryInfo {
        by_you: true,
        why: None,
        place: None,
        ..memory(id, "Say which tests you ran, and with which command.")
    }
}

/// `memory`, gone `days` ago on #88.
fn went(memory: MemoryInfo, how: MemoryWent, days: i64) -> MemoryInfo {
    let gone = MemoryGone {
        at_ms: noon() - days * DAY,
        how,
        why: None,
        place: Some("#88".into()),
        now: None,
    };
    MemoryInfo {
        gone: Some(gone),
        ..memory
    }
}

/// The drawing's, that another took the place of.
fn npm() -> MemoryInfo {
    let npm = MemoryInfo {
        tags: vec!["npm".into()],
        why: Some("the lockfile was npm's".into()),
        place: Some("#72".into()),
        last_used_at_ms: Some(noon() - 18 * DAY - 140 * MINUTE),
        ..of_project("shop", 6, "Use npm for the shop's scripts.")
    };
    let mut npm = went(npm, MemoryWent::Replaced, 1);
    if let Some(gone) = &mut npm.gone {
        gone.why = Some("the lockfile is pnpm's now".into());
        gone.now = Some("Use pnpm for the shop's scripts.".into());
    }
    npm
}

fn orders() -> MemoryInfo {
    let orders = of_project("shop", 7, "Orders export in one go.");
    let mut orders = went(orders, MemoryWent::Dropped, 18);
    if let Some(gone) = &mut orders.gone {
        gone.why = Some("the endpoint streams them".into());
        gone.place = Some("shop".into());
    }
    orders
}

#[test]
fn a_bots_memory_as_drawn() {
    for (name, state) in STATES {
        for size in [SMALLEST, SMALL, BIG] {
            let drawn = print(name, &mut state(), size);
            let of_this = SKETCHES.iter().filter(|sketch| sketch.0 == *name);
            for (_, _, sketch) in of_this.filter(|sketch| sketch.1 == size.0) {
                for shown in &drawn {
                    assert_holds(shown, sketch, name);
                }
            }
        }
    }
    for (sketched, ..) in SKETCHES {
        assert!(
            STATES.iter().any(|(name, _)| name == sketched),
            "{sketched}"
        );
    }
}

/// Whether a click on a card's number under the list opens it.
#[test]
fn a_click_on_the_card_a_memory_names_opens_it() {
    use crate::tui::app::Screen;
    use crate::tui::mouse::tests::click_on;
    for (id, card) in [(1, "#84"), (6, "#72"), (6, "#88")] {
        let mut app = lit(kept(), vec![npm()], id);
        app.update(Msg::Resized {
            width: 80,
            height: 24,
        });
        let under = match card {
            "#88" => "#88: the lockfile".to_string(),
            _ => format!("{card}: "),
        };
        click_on(&mut app, &under);
        assert_eq!(app.screen, Screen::Card, "{card}");
        assert_eq!(format!("#{}", app.card_page().expect("a card")), card);
    }
}

/// The drawing's rows of a state, in a terminal this wide, and those of what
/// it doesn't draw.
const SKETCHES: &[(&str, u16, &str)] = &[
    (
        LIT,
        80,
        "   every project
 › Read parts of files with read_file, never with sed.
   Say which tests you ran, and with which command.                     yours

   shop
   The import's tests need Postgres up: start it first.
   ! The bank's CSV has two header rows.

   checkout
   Test cards go to the sandbox, which answers 503 at times.

   gone lately
   Use npm for the shop's scripts.                       replaced · yesterday

   learned on #84: each sed stopped you until you allowed it
   tools, read-file · last used 11:17",
    ),
    (
        LIT,
        80,
        "   ↑/↓ memory   ⏎ open #84   tab ask   esc back                 ● Forge is on",
    ),
    (
        LIT,
        164,
        "   projects                  │ › Read parts of files with read_file, never with sed.
    ◆  shop         asks you │   Say which tests you ran, and with which command.                                                                           yours",
    ),
    (
        LIT,
        164,
        "   ↑/↓ memory   ⏎ open #84   tab ask   esc projects and bots                                                                                        ● Forge is on",
    ),
    (
        GONE,
        60,
        "   checkout
   Test cards go to the sandbox, which answers 503 at ti…

   gone lately
 › Use npm for the shop's scripts.   replaced · yesterday
   Orders export in one go.              dropped · dec 12
   ↑ 3 more

   now: Use pnpm for the shop's scripts.
   replaced on #88: the lockfile is pnpm's now
   from shop · learned on #72: the lockfile was npm's
   npm · last used dec 12 09:40",
    ),
    (
        GONE,
        60,
        "   ↑/↓ memory   ⏎ open #72   tab ask   esc back      ● on",
    ),
    (
        MARKED,
        80,
        "   ! Saved after its run read untrusted content; a run that reads it counts
   as having read it too.
   learned on #83: the page on the bank's format says so",
    ),
    (
        DROPPED,
        80,
        "   dropped in shop's chat: the endpoint streams them
   from shop · learned in the factory's chat: the suite failed",
    ),
];
