//! The factory page's routines (spec §10.4, mockup
//! `read-only/Factory`): what's said of each on its line, what's about all
//! of them, and the picked one's trigger and recent events, with its file,
//! what its run may do and its guards.

use super::panes::Shown;
use super::rows::Row;
use super::text::{cell, tail_cut, wrap};
use super::{MARGIN, Theme};
use crate::tui::app::App;
use crate::tui::routines::{RoutinesTab, Said};
use crate::tui::spots::Target;
use forge::columns::wide;
use forge::routines::{RESUME, came_of, near, none_start};
use forge::text::{clean, one_line};
use forge_proto::{RoutineAction, RoutineInfo, RoutineList, RoutineSwitch};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

#[cfg(test)]
pub(super) mod results;

/// The column a detail's values start in.
const LABEL: usize = 9;

/// `text` in rows `width` wide after `indent` blank columns.
fn wrapped(indent: u16, text: &str, width: usize, style: Style) -> Vec<Row> {
    let lines = wrap(text, width).into_iter();
    lines.map(|l| Row::text(indent, l, style)).collect()
}

/// What came of what you asked, in words, and how they're lit.
pub(super) fn came_of_it(said: &Said, t: &Theme) -> (String, Style) {
    match said {
        Said::Did(note) => (clean(note), t.muted),
        Said::Failed(why) => failure(why, t),
    }
}

/// Why something couldn't be done: told apart without color too.
pub(super) fn failure(why: &str, t: &Theme) -> (String, Style) {
    (format!("× {}", clean(why)), t.bad)
}

/// What's about all the routines: why they can't be listed, what came
/// of pausing them or letting them go on, and why none starts here, which
/// a pause just made has said already.
pub(super) fn about_all(tab: &RoutinesTab, t: &Theme, inner: usize) -> Vec<Row> {
    let unlisted = tab.unlisted().map(|why| failure(why, t));
    let came = tab.said_of_all().map(|said| came_of_it(said, t));
    let told = |list: &&RoutineList| list.paused_at_ms.is_some() && tab.says_paused();
    let list = tab.list.as_ref().filter(|list| !told(list));
    let none = list.and_then(|l| none_start(l, RESUME)).map(|why| {
        let text = format!("None starts anything here: {}.", clean(&why));
        (text, t.accent)
    });
    let all = [unlisted, came, none].into_iter().flatten();
    all.flat_map(|(text, style)| wrapped(MARGIN, &text, inner, style))
        .collect()
}

/// How a routine's switch is lit: on, off, or off after failing.
pub(super) fn switch_style(switch: RoutineSwitch, t: &Theme) -> Style {
    match switch {
        RoutineSwitch::On => t.good,
        RoutineSwitch::Off => t.muted,
        RoutineSwitch::Tripped => t.bad,
    }
}

/// How what's said of the listed routines is laid out.
pub(super) struct Columns<'a> {
    tab: &'a RoutinesTab,
    /// The columns for what starts one; none where that would cut most of
    /// them short, as the detail says it whole.
    when: Option<usize>,
    /// The columns for how one is now.
    state: usize,
    /// Whether that says when one that's on last started, too: where all
    /// of what starts them has room beside it, as the detail says both.
    lasts: bool,
    now_ms: i64,
}

impl<'a> Columns<'a> {
    /// Those for the routines of `tab` in `room` columns.
    pub fn of(tab: &'a RoutinesTab, room: usize, now_ms: i64) -> Self {
        /// What's enough to know most of them by.
        const ENOUGH: usize = 21;
        let shown = tab.shown();
        let whens = shown.iter().map(|a| wide(&when(a)) + 2);
        let widest = whens.max().unwrap_or_default();
        let laid = |lasts| {
            let mut columns = Self {
                tab,
                when: None,
                state: room,
                lasts,
                now_ms,
            };
            let states = shown.iter().map(|a| wide(&columns.now(a)));
            columns.state = states.max().unwrap_or_default().min(room);
            let left = (room - columns.state).min(widest);
            columns.when = Some(left).filter(|left| *left >= widest.min(ENOUGH));
            columns
        };
        let whole = laid(true);
        if whole.when == Some(widest) {
            whole
        } else {
            laid(false)
        }
    }

    /// How a routine is now, in a few words: that it's off or paused, when
    /// it starts next, or that it's on.
    fn now(&self, a: &RoutineInfo) -> String {
        let word = self.tab.switch_word(a);
        if a.switch != RoutineSwitch::On || self.tab.paused() {
            return word.into();
        }
        match (a.next_ms, &a.last) {
            (Some(next), _) => format!("next {}", near(next, self.now_ms)),
            (None, Some(last)) if self.lasts => {
                format!("{word} · last {}", near(last.fired_at_ms, self.now_ms))
            }
            (None, _) => word.into(),
        }
    }

    /// What starts `a`, and how it is now.
    pub fn said(&self, a: &RoutineInfo, t: &Theme) -> Vec<Span<'static>> {
        let style = match a.switch {
            RoutineSwitch::On => t.text,
            RoutineSwitch::Off => t.muted,
            RoutineSwitch::Tripped => t.bad,
        };
        let when = self.when.map(|width| cell(&when(a), width));
        let when = when.map(|when| Span::styled(when, t.muted));
        let state = tail_cut(&self.now(a), self.state);
        when.into_iter()
            .chain([Span::styled(state, style)])
            .collect()
    }
}

fn when(a: &RoutineInfo) -> String {
    one_line(&clean(&a.when))
}

/// The selected routine: its file, when it starts its bot and to do
/// what, what its run may do, what holds it back and what last happened
/// to it, but for what its line in the list has `shown`: how it is now, that
/// always says.
pub(super) fn detail_rows(
    app: &App,
    a: &RoutineInfo,
    t: &Theme,
    area: Rect,
    shown: &Shown,
) -> Vec<Row> {
    let width = usize::from(area.width).max(LABEL + 10);
    // Its name as a part of its file's: the two are one.
    let (folder, ends) = ("routines/", ".toml");
    let room = width.saturating_sub(folder.len() + ends.len());
    let title = vec![
        Span::styled(folder, t.muted),
        Span::styled(tail_cut(&clean(&a.name), room), t.strong),
        Span::styled(ends, t.muted),
    ];
    let mut rows = vec![Row::new(0, title), Row::blank()];
    let mut say = |label: &str, text: &str| {
        for (i, line) in wrap(&clean(text), width - LABEL).into_iter().enumerate() {
            let label = if i == 0 { label } else { "" };
            rows.push(Row::new(
                0,
                vec![
                    Span::styled(cell(label, LABEL), t.muted),
                    Span::styled(line, t.text),
                ],
            ));
        }
    };
    if shown.is_empty() {
        say("now", app.routines.switch_word(a));
    }
    if !shown.says(&when(a)) {
        say("when", &a.when);
    }
    if let Some(project) = &a.project {
        say("project", project);
    }
    let may = match &a.action {
        RoutineAction::Bot { bot } => {
            say("bot", bot);
            if let Some(channel) = &a.channel {
                say("in", &format!("#{channel}"));
            }
            say("does", &a.instruction);
            // As forged decides (`Permissions::automated`): a run that has
            // a project, the event's or the routine's, works in a copy
            // of its commit, which it may not change; one that has none
            // has no files.
            "read a copy of its project, if it has one; comment, leave notes; never \
             edit, commit or push; anything else it asks you for, unless the bot's \
             `always` rules allow it"
        }
        RoutineAction::Workflow { workflow } => {
            say("starts", &format!("a run of the workflow {workflow}"));
            "what the workflow's file says each step does"
        }
    };
    say("may", may);
    for (i, guard) in a.guards.iter().enumerate() {
        say(if i == 0 { "guards" } else { "" }, guard);
    }
    let recent = recent_rows(app, t, width);
    fitted(rows, recent, usize::from(area.height), t)
}

/// `top` and then `recent` in `height` rows: what last happened gets what
/// `top` leaves, and at least its heading and the newest where `top` keeps
/// two rows over them; `top` is cut short with `…` if it doesn't fit.
pub(super) fn fitted(mut top: Vec<Row>, recent: Vec<Row>, height: usize, t: &Theme) -> Vec<Row> {
    const LEAST: usize = 3;
    let left = height.saturating_sub(top.len());
    let least = if height >= LEAST + 2 { LEAST } else { 0 };
    let recent_room = recent.len().min(left.max(least));
    let top_room = height.saturating_sub(recent_room);
    if top.len() > top_room {
        top.truncate(top_room.saturating_sub(1));
        top.push(Row::text(0, "…", t.muted));
    }
    top.extend(recent.into_iter().take(recent_room));
    top
}

/// What last happened to the selected routine, newest first.
fn recent_rows(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let mut rows = vec![Row::blank(), Row::text(0, "recent", t.muted)];
    let now = jiff::Timestamp::now().as_millisecond();
    match app.routines.happened() {
        None => rows.push(Row::text(0, "loading…", t.muted)),
        Some(Err(why)) => rows.extend(
            wrap(&format!("can't be read: {}", clean(why)), width)
                .into_iter()
                .map(|l| Row::text(0, l, t.bad)),
        ),
        Some(Ok([])) => rows.push(Row::text(0, "nothing yet", t.muted)),
        Some(Ok(fires)) => rows.extend(fires.iter().map(|fire| {
            let at = cell(&near(fire.fired_at_ms, now), 16);
            let came = one_line(&came_of(fire));
            let row = Row::new(
                0,
                vec![
                    Span::styled(at, t.muted),
                    Span::styled(tail_cut(&came, width.saturating_sub(16)), t.text),
                ],
            );
            match fire.run {
                Some(run) => row.on(Target::Run(run.number)),
                None => row,
            }
        })),
    }
    rows
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{App, Effect, Focus, Msg, Request, Screen};
    use crate::tui::keys::tests::hint_line;
    use crate::tui::routines::{RoutineCall, RoutinesMsg};
    use crate::tui::view::tests::{app, flat, screen};
    use forge_proto::{
        FireOutcome, FiredRun, RoutineAction, RoutineFire, RoutineInfo, RoutineList, RoutineSwitch,
        RunStatus, TriggerKind,
    };
    use ratatui::crossterm::event::{KeyCode, KeyEvent};

    fn routine(name: &str, on: TriggerKind, when: &str) -> RoutineInfo {
        RoutineInfo {
            name: name.into(),
            on,
            when: when.into(),
            project: None,
            action: RoutineAction::Bot {
                bot: "reviewer".into(),
            },
            channel: None,
            instruction: "Review the diff.".into(),
            guards: vec!["once for each event".into()],
            switch: RoutineSwitch::On,
            last: None,
            next_ms: None,
        }
    }

    fn listed(paused_at_ms: Option<i64>) -> RoutineList {
        let mut off = routine("board-summary", TriggerKind::Schedule, "45 17 * * 1-5");
        off.switch = RoutineSwitch::Tripped;
        RoutineList {
            host: Some("erik-mbp".into()),
            here: true,
            this_mac: Some("erik-mbp".into()),
            paused_at_ms,
            routines: vec![
                off,
                routine("review", TriggerKind::Commit, "on a commit to main"),
            ],
        }
    }

    fn on_routines(list: RoutineList) -> App {
        let mut app = app();
        app.show(Screen::Factory, Focus::Within);
        app.update(Msg::Routines(RoutinesMsg::Listed(list)));
        app.open_routines();
        app
    }

    /// The picked one's detail, which takes the list's place in a narrow
    /// window.
    fn opened(app: &mut App, width: u16, height: u16) -> String {
        app.update(Msg::Resized { width, height });
        app.factory.open = !crate::tui::view::beside(app);
        let text = screen(app, width, height);
        app.factory.open = false;
        text
    }

    fn press(app: &mut App, code: KeyCode) -> Vec<Effect> {
        app.key(KeyEvent::from(code))
    }

    fn calls(call: RoutineCall) -> Vec<Effect> {
        vec![Effect::Request(Request::Routines(call))]
    }

    #[test]
    fn routines_are_listed_with_what_starts_them_and_the_picked_ones_events() {
        let mut app = on_routines(listed(None));
        app.update(Msg::Routines(RoutinesMsg::Happened(
            "review".into(),
            vec![RoutineFire {
                event: "commit c41e7a2".into(),
                outcome: FireOutcome::Started,
                run: Some(FiredRun {
                    number: 17,
                    status: RunStatus::Completed,
                }),
                workflow_run: None,
                fired_at_ms: 0,
            }],
        )));
        let text = screen(&app, 164, 40);
        for said in ["routines", "45 17 * * 1-5", "off after failing"] {
            assert!(text.contains(said), "{said}: {text}");
        }
        let at = |what: &str| text.find(what).unwrap_or(usize::MAX);
        assert!(at("  review ") < at("  board-summary "), "{text}");
        assert!(!text.contains("None starts"), "{text}");
        for (width, height) in [(164, 40), (90, 34)] {
            let text = opened(&mut app, width, height);
            // The list beside it says that it's on, and when it starts.
            let beside = width == 164;
            let opened = text.contains("now      on");
            assert_eq!(opened, !beside, "{text}");
            assert_eq!(text.contains("when     on a commit"), !beside, "{text}");
            for said in [
                "routines/review.toml",
                "on a commit to main",
                "once for each event",
                "commit c41e7a2 · run #17 completed",
            ] {
                assert!(text.contains(said), "{said}: {text}");
            }
        }
    }

    /// A routine's name is its file's: it's drawn without the letters
    /// of an escape, in the list and beside it.
    #[test]
    fn a_routines_name_is_drawn_clean() {
        let mut list = listed(None);
        list.routines[1].name = "re\u{1b}[2Jview".into();
        let text = screen(&on_routines(list), 164, 40);
        assert!(text.contains("review "), "{text}");
        assert!(text.contains("routines/review.toml"), "{text}");
        assert!(!text.contains("[2J"), "{text}");
    }

    /// A routine whose runs answer in a channel says which.
    #[test]
    fn the_channel_a_routine_answers_in_is_shown() {
        let mut list = listed(None);
        for a in &mut list.routines {
            a.channel = Some("retro".into());
        }
        let text = screen(&on_routines(list), 164, 40);
        assert!(text.contains("#retro"), "{text}");
        assert!(!screen(&on_routines(listed(None)), 164, 40).contains("#retro"));
    }

    /// The answer for one selected before, late, doesn't take the place of
    /// the selected one's.
    #[test]
    fn a_late_answer_for_another_is_dropped() {
        let mut app = on_routines(listed(None));
        let fire = |event: &str| RoutineFire {
            event: event.into(),
            outcome: FireOutcome::Started,
            run: Some(FiredRun {
                number: 17,
                status: RunStatus::Completed,
            }),
            workflow_run: None,
            fired_at_ms: 0,
        };
        app.update(Msg::Routines(RoutinesMsg::Happened(
            "review".into(),
            vec![fire("commit c41e7a2")],
        )));
        app.update(Msg::Routines(RoutinesMsg::Happened(
            "board-summary".into(),
            vec![fire("due at 17:45")],
        )));
        let shown = app.routines.happened().expect("the selected one's");
        let shown = shown.expect("read");
        assert_eq!(shown[0].event, "commit c41e7a2");
    }

    /// At 80×24 what last happened is on screen, with seven routines
    /// listed; in the wide layout a routine's times are whole.
    #[test]
    fn what_last_happened_and_the_times_fit() {
        let now = jiff::Timestamp::now().as_millisecond();
        let yesterday = now - 24 * 3_600_000;
        let fire = RoutineFire {
            event: "commit c41e7a2".into(),
            outcome: FireOutcome::Started,
            run: Some(FiredRun {
                number: 17,
                status: RunStatus::Completed,
            }),
            workflow_run: None,
            fired_at_ms: yesterday,
        };
        // Tomorrow whatever the hour, so the row says `tomorrow …` and is as
        // long at 23:00 as at 09:00: `now` + 26 hours is two days ahead
        // from 22:00 on, and `mon 00:03` fits where `tomorrow …` doesn't.
        let here = jiff::Zoned::now();
        let tomorrow_noon = here
            .date()
            .tomorrow()
            .expect("tomorrow")
            .at(12, 0, 0, 0)
            .to_zoned(here.time_zone().clone())
            .expect("noon tomorrow here")
            .timestamp()
            .as_millisecond();
        let mut list = listed(None);
        for n in 0..5 {
            let name = format!("nightly-{n}");
            list.routines
                .push(routine(&name, TriggerKind::Schedule, "0 2 * * *"));
        }
        for a in &mut list.routines {
            a.last = Some(fire.clone());
            // As forged says: one switched off isn't due.
            if a.switch == RoutineSwitch::On {
                a.next_ms = Some(tomorrow_noon);
            }
            a.guards.push("at most 200000 tokens a day".into());
        }
        let mut app = on_routines(list);
        let mut fires = vec![fire.clone(); 20];
        fires[0].event = "commit 1d0e5ed".into();
        app.update(Msg::Routines(RoutinesMsg::Happened("review".into(), fires)));
        let text = opened(&mut app, 80, 26);
        assert!(text.contains("when     on a commit to main"), "{text}");
        assert!(text.contains("recent"), "{text}");
        assert!(
            text.contains("commit 1d0e5ed · run #17 completed"),
            "{text}"
        );
        app.update(Msg::Resized {
            width: 120,
            height: 30,
        });
        let text = screen(&app, 120, 30);
        let next = format!("next {}", forge::routines::near(tomorrow_noon, now));
        assert!(text.contains(&format!("review         {next} ")), "{text}");
        assert!(text.contains("board-summary  off after failing"), "{text}");
        let was = forge::routines::near(yesterday, now);
        assert!(text.contains(&format!("{was} commit 1d0e5ed")), "{text}");
    }

    /// What forged says to what you asked is on the page, where you asked:
    /// a refusal, or why the list can't be read.
    #[test]
    fn what_forged_says_is_on_the_page() {
        let mut app = app();
        app.show(Screen::Factory, Focus::Within);
        let failed = "forge: this factory can't be used: forge.toml is broken";
        let unlisted = || RoutinesMsg::Failed(RoutineCall::Load, failed.into());
        app.update(Msg::Routines(unlisted()));
        let text = screen(&app, 80, 24);
        assert!(text.contains("forge.toml is broken"), "{text}");
        assert!(!text.contains("Loading"), "{text}");
        // A key doesn't end it; being listed at last does, and when it
        // fails once listed, being listed again.
        press(&mut app, KeyCode::Down);
        assert!(screen(&app, 80, 24).contains("forge.toml is broken"));
        for _ in 0..2 {
            app.update(Msg::Routines(RoutinesMsg::Listed(listed(None))));
            assert!(!screen(&app, 80, 24).contains("forge.toml is broken"));
            app.update(Msg::Routines(unlisted()));
            assert!(screen(&app, 80, 24).contains("forge.toml is broken"));
        }
        // Nor does what you did next: it's said beside it.
        app.update(Msg::Routines(unlisted()));
        app.update(Msg::Routines(RoutinesMsg::Did(
            RoutineCall::PauseAll,
            "all paused".into(),
        )));
        let text = screen(&app, 80, 24);
        assert!(text.contains("forge.toml is broken"), "{text}");
        assert!(text.contains("all paused"), "{text}");
        press(&mut app, KeyCode::Down);
        let text = screen(&app, 80, 24);
        assert!(text.contains("forge.toml is broken"), "{text}");
        assert!(
            !text.contains("all paused") && !text.contains("Loading"),
            "{text}"
        );

        // Why what happened to one can't be read is said of it, under
        // "recent", not of the list; selecting another ends it.
        let mut app = on_routines(listed(None));
        let unread = "the event log can't be read";
        let call = RoutineCall::LoadHappened("review".into());
        app.update(Msg::Routines(RoutinesMsg::Failed(call, unread.into())));
        let text = opened(&mut app, 80, 24);
        let recent = text.find("recent").expect("recent shown");
        let at = text.find("can't be read").expect("said");
        assert!(at > recent, "{text}");
        press(&mut app, KeyCode::Down);
        assert!(!opened(&mut app, 80, 24).contains("can't be read"));

        let mut app = on_routines(listed(None));
        let refused = "forge: this Mac isn't the factory's routine host";
        let not_run = RoutinesMsg::Failed(RoutineCall::RunNow("review".into()), refused.into());
        app.update(Msg::Routines(not_run));
        let text = screen(&app, 80, 24);
        assert!(
            flat(&text).contains("× forge: this Mac isn't the factory's routine host"),
            "{text}"
        );
        assert!(text.contains("review"), "{text}");
        // Listed again or moved on from, it's still said; the next `space`
        // or `r` ends it.
        app.update(Msg::Routines(RoutinesMsg::Listed(listed(None))));
        assert!(flat(&screen(&app, 80, 24)).contains("routine host"));
        press(&mut app, KeyCode::Down);
        assert!(flat(&screen(&app, 80, 24)).contains("routine host"));
        press(&mut app, KeyCode::Char('r'));
        assert!(!flat(&screen(&app, 80, 24)).contains("routine host"));
    }

    /// Whatever its project, the event's or its own, a routine's run
    /// changes nothing: it works in a copy, or has no files.
    #[test]
    fn what_a_routines_run_may_do_is_said() {
        let mut list = listed(None);
        for project in [None, Some("shop".to_string())] {
            list.routines[1].project = project;
            let app = on_routines(list.clone());
            let text = screen(&app, 164, 40);
            assert!(text.contains("never edit,"), "{text}");
        }
    }

    /// A routine shows what it does and what came of it, and always
    /// its file, what its run may do, its guards and the lines of
    /// forge.toml that would make a Mac run them: `v` folds nothing here.
    #[test]
    fn a_routines_file_rules_and_guards_always_show() {
        let mut list = listed(None);
        list.here = false;
        list.host = None;
        let mut app = on_routines(list);
        app.update(Msg::Routines(RoutinesMsg::Happened(
            "review".into(),
            vec![RoutineFire {
                event: "commit c41e7a2".into(),
                outcome: FireOutcome::Started,
                run: Some(FiredRun {
                    number: 17,
                    status: RunStatus::Completed,
                }),
                workflow_run: None,
                fired_at_ms: 0,
            }],
        )));
        let stays = [
            "on a commit to main  on",
            "reviewer",
            "Review the diff.",
            "off after failing",
            "commit c41e7a2 · run #17 completed",
            "None starts anything here: no Mac runs them yet",
        ];
        let machinery = [
            "routines/review.toml",
            "commit or push; anything else it asks you for",
            "once for each event",
            "`[routines]`",
        ];
        let text = screen(&app, 164, 40);
        for said in stays.iter().chain(&machinery) {
            assert!(text.contains(said), "{said}: {text}");
        }
        press(&mut app, KeyCode::Char('v'));
        assert_eq!(screen(&app, 164, 40), text, "v changes nothing");
    }

    #[test]
    fn space_switches_the_selected_one_and_r_starts_it() {
        let mut app = on_routines(listed(None));
        let name = || "review".to_string();
        assert!(hint_line(&app).contains("space switch off"));
        assert_eq!(
            press(&mut app, KeyCode::Char(' ')),
            calls(RoutineCall::SwitchOff(name()))
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('r')),
            calls(RoutineCall::RunNow(name()))
        );
        let next = "board-summary".to_string();
        assert_eq!(
            press(&mut app, KeyCode::Down),
            calls(RoutineCall::LoadHappened(next.clone()))
        );
        assert!(hint_line(&app).contains("space switch on"));
        assert_eq!(
            press(&mut app, KeyCode::Char(' ')),
            calls(RoutineCall::SwitchOn(next))
        );
        press(&mut app, KeyCode::Up);
        assert!(hint_line(&app).contains("space switch off"));
    }

    #[test]
    fn why_none_starts_is_said_over_them() {
        let app = on_routines(listed(Some(5)));
        let text = screen(&app, 90, 30);
        assert!(text.contains("None starts anything here: paused"), "{text}");
        let mut app = on_routines(RoutineList {
            routines: Vec::new(),
            ..listed(None)
        });
        assert!(screen(&app, 90, 30).contains("No routines yet"));
        assert!(press(&mut app, KeyCode::Char(' ')).is_empty());
    }
}
