//! A finished card's work on its way into your branch
//! (docs/design/card-copies-screens.md, parts 2 to 4), the rows of the
//! sketches among them.

use super::done::{copied, in_a_copy, in_waiting, on_its_card};
use super::{assert_holds, in_80_columns, rows};
use crate::tui::app::tests::{message, posted};
use crate::tui::app::{App, Msg};
use crate::tui::board::BoardMsg;
use crate::tui::board::tests::{card, running, shop_board as board};
use crate::tui::card_page::tests::{BIG, SMALL, at, change, ended_twice, resize, worked};
use crate::tui::keys::tests::press;
use crate::tui::stands;
use crate::tui::theme::Theme;
use crate::tui::view::tests::buffer;
use forge_proto::{
    CameIn, CardColumn, CardComing, CardNews, CardWorks, ComesIn, ComingNow, CopyToCome,
    DidntComeIn, DoneAsk, DoneBranch, DoneChanged, EditedFile, LineCount, NotInWhy, RunStatus,
    Standing, Trouble, YourFiles,
};
use ratatui::crossterm::event::KeyCode;

type State = (&'static str, fn() -> App);

const STATES: &[State] = &[
    ("Before it starts", before_it_starts),
    ("Comes in", || coming(checking())),
    ("Comes in, in the prompt", || {
        let mut app = coming(checking());
        press(&mut app, KeyCode::Tab);
        app
    }),
    ("Comes in after another", || coming(ComingNow::After(79))),
    ("Comes in once a bot is through", || coming(once(false))),
    ("Comes in once you've answered", || coming(once(true))),
    ("In", came_in),
    ("Conflicts, and its bot works on", || works_on(conflicts())),
    (
        "A check failed, and its bot works on",
        || works_on(failed()),
    ),
    ("A check failed, with details", || {
        let mut app = works_on(failed());
        app.switch_details();
        app
    }),
    ("Twice in a row", || {
        said(asks(|d| missed(d, failed(), true)), failed(), true)
    }),
    ("Twice in a row, in Waiting", || {
        in_waiting(|d| {
            in_a_copy(d);
            missed(d, failed(), true);
        })
    }),
    ("Not committed, nobody has decided", || {
        not_committed(
            "both sides changed logo.png, which Git can't merge, and nobody has decided what \
             becomes of it",
        )
    }),
    ("Not committed, off its branch", || {
        not_committed("its copy isn't on forge/card-80 any more")
    }),
    ("Not tested", || asks(|d| way(d).checks.clear())),
    ("You're on another branch", || {
        asks(|d| way(d).yours = YourFiles::OnBranch("fix-login".into()))
    }),
    ("main has moved on", || {
        asks(|d| {
            way(d).ahead = 4;
            let files = branch(d).files.as_mut().expect("files");
            files[1].both = true;
        })
    }),
    ("Asked again after a yes", || {
        asks(|d| {
            d.changed = Some(DoneChanged::Commit);
            d.agreed_at_ms = Some(at(14, 40));
            branch(d).new = vec![file("crates/export/src/date.rs", 12, 9)];
        })
    }),
    ("It changed nothing", || {
        asks(|d| {
            d.starts.clear();
            branch(d).files = Some(Vec::new());
        })
    }),
    ("By a pull request", || {
        asks(|d| {
            let branch = branch(d);
            (branch.comes_in, branch.by_pull_request) = (None, true);
        })
    }),
    ("A file of yours is in the way", || asks(in_the_way)),
    ("main is gone", || asks(|d| way(d).gone = true)),
    ("The folder isn't linked", || {
        asks(|d| way(d).unlinked = true)
    }),
    ("A check didn't start", || {
        asks(|d| {
            missed(
                d,
                NotInWhy::Other(Trouble {
                    said: "`cargo tset` couldn't start".into(),
                    to_do: Some(
                        "Change it with `forge folder change shop --check \"…\"`, or try again \
                         with `y`."
                            .into(),
                    ),
                    ..Trouble::default()
                }),
                false,
            );
        })
    }),
    ("Git refused", || {
        asks(|d| {
            missed(
                d,
                NotInWhy::Other(Trouble {
                    said: "Git refused to merge it".into(),
                    printed: Some("error: one\nerror: two\nerror: three\nfatal: four".into()),
                    ..Trouble::default()
                }),
                false,
            );
        })
    }),
    ("No branch checked out", || {
        let mut app = ready();
        change(&mut app, |card| {
            card.on_no_branch = Some("~/git/shop".into());
        });
        app
    }),
    ("On the board", on_the_board),
];

/// #80's page, which asks whether it's done as `how` says.
fn asks(how: fn(&mut DoneAsk)) -> App {
    let mut app = on_its_card(in_a_copy);
    let mut ask = app.asks.whether_done(80).expect("the ask").clone();
    if let forge_proto::Ask::Done(done) = &mut ask.ask {
        how(done);
    }
    crate::tui::keys::asks::tests::show(&mut app, vec![ask]);
    copied(app)
}

fn branch(d: &mut DoneAsk) -> &mut DoneBranch {
    d.branch.as_mut().expect("its branch")
}

fn way(d: &mut DoneAsk) -> &mut ComesIn {
    branch(d).comes_in.as_mut().expect("how it comes in")
}

fn file(path: &str, added: u32, removed: u32) -> EditedFile {
    EditedFile {
        path: path.into(),
        lines: Some(LineCount { added, removed }),
        deleted: false,
    }
}

pub(super) fn not_in(why: NotInWhy, again: bool) -> DidntComeIn {
    DidntComeIn {
        onto: "main".into(),
        why,
        at_ms: at(14, 12),
        again,
        to_do: None,
    }
}

fn missed(d: &mut DoneAsk, why: NotInWhy, again: bool) {
    d.missed = Some(not_in(why, again));
}

fn in_the_way(d: &mut DoneAsk) {
    let files = vec!["crates/export/src/csv.rs".to_string()];
    way(d).in_the_way.clone_from(&files);
    missed(d, NotInWhy::InTheWay { files }, false);
}

fn conflicts() -> NotInWhy {
    NotInWhy::Conflicts {
        files: vec!["src/orders.rs".into()],
    }
}

pub(super) fn failed() -> NotInWhy {
    let mut printed: Vec<String> = (1..=12).map(|n| format!("test {n} ... ok")).collect();
    printed.extend(
        [
            "test filter::keeps_the_totals ... FAILED",
            "assertion failed: left 3, right 4, at tests/filter.rs:41",
            "test result: FAILED. 41 passed; 1 failed",
        ]
        .map(String::from),
    );
    NotInWhy::Check {
        command: "cargo test".into(),
        ran_out_ms: None,
        printed: printed.join("\n"),
    }
}

fn checking() -> ComingNow {
    ComingNow::Checking("cargo test".into())
}

fn once(asks: bool) -> ComingNow {
    ComingNow::Once {
        bots: vec!["qa".into()],
        asks,
    }
}

fn coming(now: ComingNow) -> App {
    let mut app = ended_twice();
    change(&mut app, |card| {
        card.coming = Some(CardComing {
            onto: "main".into(),
            folder: "~/git/shop".into(),
            files: YourFiles::Along,
            now,
        });
    });
    copied(app)
}

/// Forge said on #80 that its work didn't come in.
fn said(app: App, why: NotInWhy, again: bool) -> App {
    news(app, CardNews::DidntComeIn(not_in(why, again)))
}

/// What its last run left can't be committed, so nothing asks "done?".
fn not_committed(why: &str) -> App {
    let why = why.into();
    copied(news(ended_twice(), CardNews::NotCommitted { why }))
}

pub(super) fn news(mut app: App, news: CardNews) -> App {
    let mut said = message(20, "#80", "forge", "forge", "What came of it.");
    said.ts_ms = at(14, 12);
    said.news = Some(news);
    app.update(posted(20, &said));
    app
}

fn works_on(why: NotInWhy) -> App {
    let mut app = said(ended_twice(), why, false);
    change(&mut app, |card| {
        let run = card.run.as_mut().expect("its run");
        (run.number, run.status) = (3, RunStatus::Running);
    });
    app.update(Msg::Runs(vec![
        worked(3, 80, RunStatus::Running, [at(14, 13); 2]),
        worked(2, 80, RunStatus::Completed, [at(13, 11), at(13, 35)]),
        worked(1, 80, RunStatus::Completed, [at(11, 48), at(11, 53)]),
    ]));
    copied(app)
}

fn came_in() -> App {
    let mut app = news(
        ended_twice(),
        CardNews::CameIn(CameIn {
            onto: "main".into(),
            merge: Some("3f6f845aa1".into()),
            checks: vec!["cargo test".into()],
            folder: "~/git/shop".into(),
            files: YourFiles::Along,
        }),
    );
    change(&mut app, |card| card.column = CardColumn::Done);
    let mut app = copied(app);
    let mut detail = app.board.detail.clone().expect("the card's details");
    if let Some(CardWorks::Copy(copy)) = &mut detail.works {
        copy.folder = None;
        copy.is_in = true;
        copy.merged = Some("3f6f845aa1".into());
    }
    app.update(Msg::Board(BoardMsg::Opened(Box::new(detail))));
    app
}

/// #80 in Ready, with nothing done on it.
fn ready() -> App {
    let mut app = ended_twice();
    change(&mut app, |card| {
        card.column = CardColumn::Ready;
        card.run = None;
    });
    app
}

fn before_it_starts() -> App {
    let mut app = ready();
    let mut detail = app.board.detail.clone().expect("the card's details");
    detail.works = Some(CardWorks::GetsCopy(CopyToCome {
        onto: "main".into(),
        left_out: 2,
        brings: Vec::new(),
    }));
    app.update(Msg::Board(BoardMsg::Opened(Box::new(detail))));
    app
}

/// What each says under its title there.
fn on_the_board() -> App {
    let mut app = asks(|d| missed(d, failed(), true));
    app.back_to_project();
    let coming = |number, title, now| {
        let mut card = card(number, CardColumn::InProgress, title);
        card.coming = Some(CardComing {
            onto: "main".into(),
            folder: "~/git/shop".into(),
            files: YourFiles::Along,
            now,
        });
        card
    };
    let mut held = card(84, CardColumn::Ready, "Export button");
    held.on_no_branch = Some("~/git/shop".into());
    let mut shown = board();
    shown.project = app.current.clone();
    shown.cards = stands::cards(vec![
        held,
        // Its bot is at work on it meanwhile.
        running(
            card(80, CardColumn::InProgress, "Export endpoint"),
            3,
            RunStatus::Running,
        ),
        coming(81, "Semicolons", checking()),
        coming(82, "Filter the export", ComingNow::After(81)),
    ]);
    shown.cards[1].standing = Some(Standing::DidntComeIn);
    app.update(Msg::Board(BoardMsg::Loaded(shown)));
    app.board.pick(84);
    app
}

#[test]
fn work_on_its_way_in_as_drawn() {
    for (name, state) in STATES {
        for size in [SMALL, BIG] {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = state();
                resize(&mut app, size);
                let shown = rows(&buffer(&app, &t, size.0, size.1));
                println!("\n== {name}, {}×{}, {colors}\n", size.0, size.1);
                println!("{}", shown.join("\n"));
            }
        }
        let shown = in_80_columns(&mut state(), &Theme::color());
        for (_, sketch) in SKETCHES.iter().filter(|(state, _)| state == name) {
            assert_holds(&shown, sketch, name);
        }
    }
    let mut app = coming(checking());
    resize(&mut app, SMALL);
    let shown = rows(&buffer(&app, &Theme::color(), SMALL.0, SMALL.1));
    assert_holds(&shown, COMING_PROMPT, "its prompt");
    for (name, _) in SKETCHES {
        assert!(STATES.iter().any(|(state, _)| state == name), "{name}");
    }
}

/// Under the page of a card that comes in, at 80×24.
const COMING_PROMPT: &str =
    " ❯ Leave a note: developer reads it if it comes back · @ a bot to ask it
────────────────────────────────────────────────────────────────────────────────
   ↑/↓ scroll   tab write   ^c take back   v details   esc back          ● on";

/// The sketches' rows, in 80 columns.
const SKETCHES: &[(&str, &str)] = &[
    (
        "Before it starts",
        "   gets a copy of main · without 2 files you changed, and what Git ignores",
    ),
    ("Comes in", "   forge/card-80 · 3 files +156 -5"),
    (
        "Comes in",
        "       · 2 earlier messages · 2 edits · 8 reads · 2 commands
       ● comes in… · `cargo test` runs on it and main together
         main and your files in ~/git/shop are as they were",
    ),
    (
        "Not committed, nobody has decided",
        "       · 2 earlier messages · 2 edits · 8 reads · 2 commands
       ! not committed 14:12 · both sides changed logo.png, which Git
         can't merge, and nobody has decided what becomes of it",
    ),
    (
        "Not committed, off its branch",
        "       · 2 earlier messages · 2 edits · 8 reads · 2 commands
       ! not committed 14:12 · its copy isn't on forge/card-80 any more",
    ),
    (
        "Comes in after another",
        "       ● comes in after #79
         main and your files in ~/git/shop are as they were",
    ),
    (
        "Comes in once a bot is through",
        "       ● comes in once qa is through · it works in the card's copy",
    ),
    ("In", "   merged into main as 3f6f845 · 3 files +156 -5"),
    (
        "In",
        "       · 2 earlier messages · 2 edits · 8 reads · 2 commands
       ✓ done 14:12 · `cargo test` passed ·
         your files in ~/git/shop have it",
    ),
    (
        "Conflicts, and its bot works on",
        "       · 2 earlier messages · 2 edits · 8 reads · 2 commands
       ! didn't come in 14:12 · conflicts with main ·
         nothing of yours has changed
     │ src/orders.rs",
    ),
    (
        "A check failed, and its bot works on",
        "       ! didn't come in 14:12 · `cargo test` failed ·
         nothing of yours has changed
       ⋯ 12 lines before these · v
     │ test filter::keeps_the_totals ... FAILED
     │ assertion failed: left 3, right 4, at tests/filter.rs:41
     │ test result: FAILED. 41 passed; 1 failed",
    ),
    (
        "Twice in a row",
        "     ◆ Try again?
     ! It didn't come in, twice: `cargo test` failed again at 14:12.
     Nothing of yours has changed.
       y  try again, and merge it into main if `cargo test` passes
          your files in ~/git/shop change with it
          then starts developer on #83
       n  not yet, say what to do
     changed  crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2",
    ),
    (
        "Twice in a row, in Waiting",
        "       Try again?
       ! It didn't come in, twice: `cargo test` failed again at 14:12.
       Nothing of yours has changed.
         y  try again, and merge it into main if `cargo test` passes
            your files in ~/git/shop change with it
            then starts developer on #83
         n  not yet, say what to do

       │ Dates follow the shop's country now, and so do decimal commas. The
       │ tests cover four countries. `cargo test -p export` passes.
       3 files changed",
    ),
    (
        "Not tested",
        "       y  yes, merge it into main
          your files in ~/git/shop change with it
          then starts developer on #83
       n  not yet, say what's missing
     changed  crates/export/src/csv.rs  +84 -3
              crates/export/src/date.rs  +31 -0
              crates/export/tests/csv.rs  +41 -2
     not tested",
    ),
    (
        "You're on another branch",
        "       y  yes, merge it into main if `cargo test` passes
          ~/git/shop is on fix-login: your files stay as they are",
    ),
    (
        "main has moved on",
        "     changed  crates/export/src/date.rs  +31 -0 · main changed it too
              crates/export/src/csv.rs  +84 -3
              crates/export/tests/csv.rs  +41 -2
     main's 4 newer commits are merged with it first",
    ),
    (
        "Asked again after a yes",
        "     ◆ Is it done?
     ! 1 file has changed since your yes at 14:40.
       y  yes, merge it into main if `cargo test` passes",
    ),
    (
        "Asked again after a yes",
        "     new      crates/export/src/date.rs  +12 -9
     changed  crates/export/src/csv.rs  +84 -3",
    ),
    (
        "It changed nothing",
        "       y  yes
       n  not yet, say what's missing
     changed  no files",
    ),
    (
        "By a pull request",
        "       y  yes, but nothing is merged into main: that takes a pull request
          Forge doesn't open one yet: forge/card-80 stays for you
          then starts developer on #83",
    ),
    (
        "A file of yours is in the way",
        "     ◆ Is it done?
     ! It didn't come in at 14:12. Nothing of yours has changed.
     ! crates/export/src/csv.rs has changes of yours that aren't committed.
     Until you commit or stash them, `y` brings nothing in.
       y  yes, merge it into main if `cargo test` passes",
    ),
    (
        "main is gone",
        "     ! The branch main is gone, so there's nowhere to bring it.
       n  not yet, say what's missing",
    ),
    (
        "The folder isn't linked",
        "     ! The folder ~/git/shop isn't linked any more, so there's nowhere to
     bring it.
       n  not yet, say what's missing",
    ),
    (
        "A check didn't start",
        "     ! `cargo tset` couldn't start.
     Change it with `forge folder change shop --check \"…\"`, or try again
     with `y`.
       y  yes, merge it into main if `cargo test` passes",
    ),
    (
        "Git refused",
        "     ! Git refused to merge it.
       ⋯ 1 line before these · v
     │ error: two
     │ error: three
     │ fatal: four
       y  yes, merge it into main if `cargo test` passes",
    ),
    (
        "On the board",
        " › #84 Export button                       #80 Export endpoint
   ▚▄▞ ! can't start                       ▚▄▞ ◆ didn't come in
                                           #81 Semicolons
                                           ▚▄▞ ● comes in…
                                           #82 Filter the export
                                           ▚▄▞ ● in after #81",
    ),
    (
        "No branch checked out",
        "   ! can't start: ~/git/shop is on no branch · starts once it's on one",
    ),
];
