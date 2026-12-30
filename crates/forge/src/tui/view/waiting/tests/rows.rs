//! The row each ask has while another one is open: who, on which card and
//! what it asks, whatever kind it is and however little room there is.

use super::*;
use crate::tui::keys::asks::tests::budget_ask;
use crate::tui::not_done::tests::{but, done_ask};
use crate::tui::theme::Theme;
use crate::tui::view::drawn::{asks::every_kind, file_ask};
use crate::tui::view::tests::buffer;
use forge_proto::{DidntComeIn, NotInWhy};

/// What each kind asks in its row, by its page's name in `drawn::asks`.
const WORDS: [(&str, &str); 14] = [
    ("ask-card", "make a card?"),
    ("ask-comment", "comment on a card?"),
    ("ask-tool", "call a tool?"),
    ("ask-move", "! move a card?"),
    ("ask-edit", "change a card?"),
    ("ask-proposal", "accept a rule?"),
    ("ask-skill", "! accept a skill?"),
    ("ask-term", "accept a term?"),
    ("ask-mcp", "offer its tools?"),
    ("ask-trust", "trust a file?"),
    ("ask-run-start", "! start developer?"),
    ("ask-budget", "go on?"),
    ("ask-gate", "pass it?"),
    ("ask-question", "! asks you"),
];

const SIZES: [(u16, u16); 6] = [
    (40, CARD_HEIGHT),
    (60, 20),
    (80, 24),
    (120, 32),
    (120, 60),
    (164, 44),
];

/// `asked`, whose work didn't come in, once more if `again`.
fn missed(asked: ApprovalInfo, again: bool) -> ApprovalInfo {
    but(asked, |done| {
        done.missed = Some(DidntComeIn {
            onto: "main".into(),
            why: NotInWhy::Conflicts {
                files: vec!["src/orders.rs".into()],
            },
            at_ms: 1,
            again,
            to_do: None,
        });
    })
}

/// Every ask there is with the words of its row, each on a card of its own:
/// the first on #101, the oldest.
fn of_every_kind() -> Vec<(ApprovalInfo, &'static str)> {
    let mut asks: Vec<_> = every_kind().into_iter().map(|(_, asked)| asked).collect();
    let mut words: Vec<_> = WORDS.iter().map(|(_, words)| *words).collect();
    let others = [
        (ask(1, "shop", "cargo test", &[]), "run a command?"),
        (file_ask(), "write a file?"),
        (mention_ask(1), "mentions you"),
        (done_ask(1), "done?"),
        (missed(done_ask(1), false), "× done?"),
        (missed(done_ask(1), true), "× try again?"),
    ];
    for (asked, says) in others {
        asks.push(asked);
        words.push(says);
    }
    for (asked, n) in asks.iter_mut().zip(1..) {
        asked.id = n;
        asked.created_at_ms = i64::try_from(n).expect("few");
        let card = format!("#{}", 100 + n);
        if let Ask::Mention(mention) = &mut asked.ask {
            mention.channel.clone_from(&card);
        }
        asked.channel = Some(card);
    }
    asks.into_iter().zip(words).collect()
}

/// The page's rows of `app`, right of the sidebar, without the edge an open
/// one has.
fn rows(app: &mut App, (width, height): (u16, u16), t: &Theme) -> Vec<String> {
    app.update(Msg::Resized { width, height });
    let drawn = buffer(app, t, width, height);
    let rows = drawn.content().chunks(width.into()).map(|row| {
        let row: String = row.iter().map(ratatui::buffer::Cell::symbol).collect();
        let row = row.split_once('│').map_or(row.as_str(), |(_, page)| page);
        row.trim_end().to_owned()
    });
    rows.collect()
}

#[test]
fn every_kind_is_named_in_the_table() {
    let kinds = every_kind().into_iter().map(|(name, _)| name);
    assert!(kinds.eq(WORDS.iter().map(|(name, _)| *name)));
}

/// One, two and ten asks and every kind of them, at every size, with colors
/// and without, whichever is open: each stands there once or is counted,
/// and its row ends with what it asks.
#[test]
fn every_other_ask_is_a_row_that_ends_with_what_it_asks() {
    let all = of_every_kind();
    for many in [1, 2, 10, all.len()] {
        let some = &all[..many];
        let mut app = waiting(some.iter().map(|(asked, _)| asked.clone()).collect(), &[]);
        for open in 0..many {
            for size in SIZES {
                for t in [Theme::color(), Theme::plain()] {
                    let shown = rows(&mut app, size, &t);
                    let at = format!("{open} of {many}, {size:?}:\n{}", shown.join("\n"));
                    let mut there = 0;
                    for ((_, words), n) in some.iter().zip(0..) {
                        let card = format!(" · #{}", 101 + n);
                        let its: Vec<_> = shown.iter().filter(|row| row.contains(&card)).collect();
                        assert!(its.len() <= 1, "{card} twice, {at}");
                        there += its.len();
                        if n == open {
                            assert!(its[0].contains(" › "), "{at}");
                            assert!(!its[0].ends_with(words), "{at}");
                        } else if let Some(row) = its.first() {
                            assert!(row.ends_with(&format!("  {words}")), "{row:?}, {at}");
                        }
                    }
                    let counted = shown.iter().filter_map(|row| {
                        let row = row.trim();
                        let row = row.strip_prefix(['↑', '↓'])?.strip_suffix(" more")?;
                        row.trim().parse::<usize>().ok()
                    });
                    assert_eq!(there + counted.sum::<usize>(), many, "{at}");
                }
            }
            press(&mut app, KeyCode::Down);
        }
    }
}

/// A card's title gives way to what's asked, its number and the bot don't.
#[test]
fn a_long_title_gives_way_to_every_word_at_the_right() {
    let title = "Every tool's step in words, as on the terminal, also in German 🇩🇪";
    for (mut asked, words) in of_every_kind() {
        asked.run = Some(7);
        let card = asked.channel.clone().expect("its card");
        let mut works = run(7, &card, RunStatus::Waiting);
        works.card_title = Some(title.into());
        let mut app = waiting(vec![ask(99, "shop", "ls", &[]), asked], &[]);
        app.update(Msg::Runs(vec![works]));
        for width in 60..=164 {
            let shown = rows(&mut app, (width, 40), &Theme::plain());
            let row = shown.iter().find(|row| row.contains(&format!("{card} ")));
            let row = row.unwrap_or_else(|| panic!("{width}: {}", shown.join("\n")));
            let whole = row.contains(title);
            assert!(whole || row.contains('…'), "{width}: {row:?}");
            assert!(row.ends_with(&format!("  {words}")), "{width}: {row:?}");
        }
    }
}

/// That its run read from outside is a run's to say, whatever it asks.
#[test]
fn a_row_warns_of_a_run_that_read_from_outside() {
    let mut app = waiting(tests_to_run(2), &[]);
    let mut tainted = run(1, "shop", RunStatus::Waiting);
    tainted.tainted = true;
    app.update(Msg::Runs(vec![tainted]));
    let t = Theme::color();
    let shown = rows(&mut app, (80, 24), &t);
    let row = shown
        .iter()
        .position(|row| row.ends_with("  ! run a command?"));
    let row = row.unwrap_or_else(|| panic!("{}", shown.join("\n")));
    let drawn = buffer(&app, &t, 80, 24);
    let cells = &drawn.content()[row * 80..(row + 1) * 80];
    let sign = cells.iter().find(|cell| cell.symbol() == "!");
    assert_eq!(sign.map(|cell| cell.fg), t.bad.fg);
}

/// Opened, an ask still warns of its run: in words on its card if that has
/// them, else with the sign its row had.
#[test]
fn an_open_ask_keeps_the_warning_its_row_had() {
    let mut says_so = done_ask(1);
    says_so = but(says_so, |done| done.tainted = true);
    says_so.run = Some(1);
    for (asked, signs) in [(budget_ask(1, "shop"), true), (says_so, false)] {
        let mut app = waiting(vec![asked], &[]);
        let head = |app: &mut App| {
            let shown = rows(app, (80, 24), &Theme::plain());
            let head = shown.into_iter().find(|row| row.contains(" › "));
            head.expect("the open one")
        };
        assert!(!head(&mut app).ends_with('!'));
        let mut tainted = run(1, "shop", RunStatus::Waiting);
        tainted.tainted = true;
        app.update(Msg::Runs(vec![tainted]));
        let head = head(&mut app);
        assert_eq!(head.ends_with("  !"), signs, "{head:?}");
    }
}

/// Until forged replies, the row of an ask you've answered asks nothing.
#[test]
fn an_answered_ask_doesnt_ask_again_in_its_row() {
    let mut app = waiting(tests_to_run(2), &[]);
    let once = Some((1, GrantScope::Once));
    assert_eq!(answered(&mut app, KeyCode::Char('1')), once);
    press(&mut app, KeyCode::Down);
    let shown = rows(&mut app, (80, 24), &Theme::color());
    let ends = |says: &str| shown.iter().filter(|row| row.ends_with(says)).count();
    assert_eq!((ends("  answering…"), ends("?")), (1, 0), "{shown:#?}");
}

/// An older ask comes in above the one you're answering, and goes again.
#[test]
fn the_open_ask_stays_open_while_you_answer_it() {
    let three = tests_to_run(3);
    let mut app = waiting(three[1..].to_vec(), &[]);
    let open = |app: &mut App| {
        let shown = drawn(app, 80, 24);
        assert!(shown.contains("$ cargo test 2"), "{shown}");
        assert_eq!(shown.matches("$ cargo test").count(), 1, "{shown}");
    };
    open(&mut app);
    assert_eq!(answered(&mut app, KeyCode::Char('n')), None);
    app.update(Msg::Asks(three.clone()));
    open(&mut app);
    for key in "not now".chars() {
        press(&mut app, KeyCode::Char(key));
    }
    app.update(Msg::Asks(three[1..].to_vec()));
    open(&mut app);
    app.update(Msg::Asks(three));
    let sent = press(&mut app, KeyCode::Enter);
    let [Effect::Request(Request::SayNo { no, .. })] = sent.as_slice() else {
        panic!("{sent:?}");
    };
    assert_eq!((no.to.id, no.words.as_str()), (2, "not now"));
}
