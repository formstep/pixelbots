//! The factory page's automations (spec §10.4, mockup
//! `read-only/Factory`): what's said of each on its line, what's about all
//! of them, and the picked one's trigger and recent events, with its file,
//! what its run may do and its guards.

use super::rows::Row;
use super::text::{cell, tail_cut, wrap};
use super::{MARGIN, Theme};
use crate::tui::app::App;
use crate::tui::automations::{AutomationsTab, Said};
use crate::tui::spots::Target;
use forge::automations::{came_of, near, none_start, switch};
use forge::columns::wide;
use forge::text::{clean, one_line};
use forge_proto::{AutomationAction, AutomationInfo, AutomationList, AutomationSwitch};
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

/// What's about all the automations: why they can't be listed, what came
/// of pausing them or letting them go on, and why none starts here, which
/// a pause just made has said already.
pub(super) fn about_all(tab: &AutomationsTab, t: &Theme, inner: usize) -> Vec<Row> {
    let unlisted = tab.unlisted().map(|why| failure(why, t));
    let came = tab.said_of_all().map(|said| came_of_it(said, t));
    let told = |list: &&AutomationList| list.paused_at_ms.is_some() && tab.says_paused();
    let list = tab.list.as_ref().filter(|list| !told(list));
    let none = list.and_then(none_start).map(|why| {
        let text = format!("None starts anything here: {}.", clean(&why));
        (text, t.accent)
    });
    let all = [unlisted, came, none].into_iter().flatten();
    all.flat_map(|(text, style)| wrapped(MARGIN, &text, inner, style))
        .collect()
}

/// How an automation's switch is lit: on, off, or off after failing.
pub(super) fn switch_style(switch: AutomationSwitch, t: &Theme) -> Style {
    match switch {
        AutomationSwitch::On => t.good,
        AutomationSwitch::Off => t.muted,
        AutomationSwitch::Tripped => t.bad,
    }
}

/// How an automation is now, in a few words: when it starts next, or when
/// it last did, or that it's off.
fn state(a: &AutomationInfo, now_ms: i64) -> String {
    let last = a.last.as_ref().map(|fire| near(fire.fired_at_ms, now_ms));
    match (a.switch, a.next_ms, last) {
        (AutomationSwitch::Tripped, ..) => "off after failing".into(),
        (AutomationSwitch::Off, ..) => "off".into(),
        (AutomationSwitch::On, Some(next), _) => format!("next {}", near(next, now_ms)),
        (AutomationSwitch::On, None, Some(last)) => format!("last {last}"),
        (AutomationSwitch::On, None, None) => "on".into(),
    }
}

/// How what's said of the listed automations is laid out.
pub(super) struct Columns {
    /// The columns for what starts one; none where that would cut most of
    /// them short, as the detail says it whole.
    when: Option<usize>,
    /// The columns for how one is now.
    state: usize,
    now_ms: i64,
}

impl Columns {
    /// Those for `shown` in `room` columns.
    pub fn of(shown: &[&AutomationInfo], room: usize, now_ms: i64) -> Self {
        /// What's enough to know most of them by.
        const ENOUGH: usize = 21;
        let states = shown.iter().map(|a| wide(&state(a, now_ms)));
        let state = states.max().unwrap_or_default().min(room);
        let whens = shown.iter().map(|a| wide(&when(a)) + 2);
        let widest = whens.max().unwrap_or_default();
        let left = (room - state).min(widest);
        Self {
            when: Some(left).filter(|left| *left >= widest.min(ENOUGH)),
            state,
            now_ms,
        }
    }

    /// What starts `a`, and how it is now.
    pub fn said(&self, a: &AutomationInfo, t: &Theme) -> Vec<Span<'static>> {
        let style = match a.switch {
            AutomationSwitch::On => t.text,
            AutomationSwitch::Off => t.muted,
            AutomationSwitch::Tripped => t.bad,
        };
        let when = self.when.map(|width| cell(&when(a), width));
        let when = when.map(|when| Span::styled(when, t.muted));
        let state = tail_cut(&state(a, self.now_ms), self.state);
        when.into_iter()
            .chain([Span::styled(state, style)])
            .collect()
    }
}

fn when(a: &AutomationInfo) -> String {
    one_line(&clean(&a.when))
}

/// The selected automation: its file, when it starts its bot and to do
/// what, what its run may do, what holds it back and what last happened
/// to it.
pub(super) fn detail_rows(app: &App, a: &AutomationInfo, t: &Theme, area: Rect) -> Vec<Row> {
    let width = usize::from(area.width).max(LABEL + 10);
    let name = clean(&a.name);
    let mut rows = vec![Row::text(0, format!("{name} · {}", switch(a)), t.strong)];
    rows.push(Row::text(
        0,
        tail_cut(&format!("defined in automations/{name}.toml"), width),
        t.muted,
    ));
    rows.push(Row::blank());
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
    say("when", &a.when);
    if let Some(project) = &a.project {
        say("project", project);
    }
    let may = match &a.action {
        AutomationAction::Bot { bot } => {
            say("bot", bot);
            if let Some(channel) = &a.channel {
                say("in", &format!("#{channel}"));
            }
            say("does", &a.instruction);
            // As forged decides (`Permissions::automated`): a run that has
            // a project, the event's or the automation's, works in a copy
            // of its commit, which it may not change; one that has none
            // has no files.
            "read a copy of its project, if it has one; comment, leave notes; never \
             edit, commit or push; anything else it asks you for, unless the bot's \
             `always` rules allow it"
        }
        AutomationAction::Workflow { workflow } => {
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

/// What last happened to the selected automation, newest first.
fn recent_rows(app: &App, t: &Theme, width: usize) -> Vec<Row> {
    let mut rows = vec![Row::blank(), Row::text(0, "recent", t.muted)];
    let now = jiff::Timestamp::now().as_millisecond();
    match app.automations.happened() {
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
    use crate::tui::automations::{AutomationCall, AutomationsMsg};
    use crate::tui::keys::tests::hint_line;
    use crate::tui::view::tests::{app, flat, screen};
    use forge_proto::{
        AutomationAction, AutomationFire, AutomationInfo, AutomationList, AutomationSwitch,
        FireOutcome, FiredRun, RunStatus, TriggerKind,
    };
    use ratatui::crossterm::event::{KeyCode, KeyEvent};

    fn automation(name: &str, on: TriggerKind, when: &str) -> AutomationInfo {
        AutomationInfo {
            name: name.into(),
            on,
            when: when.into(),
            project: None,
            action: AutomationAction::Bot {
                bot: "reviewer".into(),
            },
            channel: None,
            instruction: "Review the diff.".into(),
            guards: vec!["once for each event".into()],
            switch: AutomationSwitch::On,
            last: None,
            next_ms: None,
        }
    }

    fn listed(paused_at_ms: Option<i64>) -> AutomationList {
        let mut off = automation("board-summary", TriggerKind::Schedule, "45 17 * * 1-5");
        off.switch = AutomationSwitch::Tripped;
        AutomationList {
            host: Some("erik-mbp".into()),
            here: true,
            this_mac: Some("erik-mbp".into()),
            paused_at_ms,
            automations: vec![
                off,
                automation("review", TriggerKind::Commit, "on a commit to main"),
            ],
        }
    }

    fn on_automations(list: AutomationList) -> App {
        let mut app = app();
        app.show(Screen::Factory, Focus::Within);
        app.update(Msg::Automations(AutomationsMsg::Listed(list)));
        app.open_automations();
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

    fn calls(call: AutomationCall) -> Vec<Effect> {
        vec![Effect::Request(Request::Automations(call))]
    }

    #[test]
    fn automations_are_listed_with_what_starts_them_and_the_picked_ones_events() {
        let mut app = on_automations(listed(None));
        app.update(Msg::Automations(AutomationsMsg::Happened(
            "review".into(),
            vec![AutomationFire {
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
        for said in [
            "automations",
            "1 on · 1 off",
            "45 17 * * 1-5",
            "off after failing",
        ] {
            assert!(text.contains(said), "{said}: {text}");
        }
        let at = |what: &str| text.find(what).unwrap_or(usize::MAX);
        assert!(at("  review ") < at("  board-summary "), "{text}");
        assert!(!text.contains("None starts"), "{text}");
        for (width, height) in [(164, 40), (90, 34)] {
            let text = opened(&mut app, width, height);
            for said in [
                "review · on",
                "defined in automations/review.toml",
                "on a commit to main",
                "once for each event",
                "commit c41e7a2 · run #17 completed",
            ] {
                assert!(text.contains(said), "{said}: {text}");
            }
        }
    }

    /// An automation's name is its file's: it's drawn without the letters
    /// of an escape, in the list and beside it.
    #[test]
    fn an_automations_name_is_drawn_clean() {
        let mut list = listed(None);
        list.automations[1].name = "re\u{1b}[2Jview".into();
        let text = screen(&on_automations(list), 164, 40);
        assert!(text.contains("review "), "{text}");
        assert!(
            text.contains("defined in automations/review.toml"),
            "{text}"
        );
        assert!(!text.contains("[2J"), "{text}");
    }

    /// An automation whose runs answer in a channel says which.
    #[test]
    fn the_channel_an_automation_answers_in_is_shown() {
        let mut list = listed(None);
        for a in &mut list.automations {
            a.channel = Some("retro".into());
        }
        let text = screen(&on_automations(list), 164, 40);
        assert!(text.contains("#retro"), "{text}");
        assert!(!screen(&on_automations(listed(None)), 164, 40).contains("#retro"));
    }

    /// The answer for one selected before, late, doesn't take the place of
    /// the selected one's.
    #[test]
    fn a_late_answer_for_another_is_dropped() {
        let mut app = on_automations(listed(None));
        let fire = |event: &str| AutomationFire {
            event: event.into(),
            outcome: FireOutcome::Started,
            run: Some(FiredRun {
                number: 17,
                status: RunStatus::Completed,
            }),
            workflow_run: None,
            fired_at_ms: 0,
        };
        app.update(Msg::Automations(AutomationsMsg::Happened(
            "review".into(),
            vec![fire("commit c41e7a2")],
        )));
        app.update(Msg::Automations(AutomationsMsg::Happened(
            "board-summary".into(),
            vec![fire("due at 17:45")],
        )));
        let shown = app.automations.happened().expect("the selected one's");
        let shown = shown.expect("read");
        assert_eq!(shown[0].event, "commit c41e7a2");
    }

    /// At 80×24 what last happened is on screen, with seven automations
    /// listed; in the wide layout an automation's times are whole.
    #[test]
    fn what_last_happened_and_the_times_fit() {
        let now = jiff::Timestamp::now().as_millisecond();
        let yesterday = now - 24 * 3_600_000;
        let fire = AutomationFire {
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
            list.automations
                .push(automation(&name, TriggerKind::Schedule, "0 2 * * *"));
        }
        for a in &mut list.automations {
            a.last = Some(fire.clone());
            // As forged says: one switched off isn't due.
            if a.switch == AutomationSwitch::On {
                a.next_ms = Some(tomorrow_noon);
            }
            a.guards.push("at most 200000 tokens a day".into());
        }
        let mut app = on_automations(list);
        let mut fires = vec![fire.clone(); 20];
        fires[0].event = "commit 1d0e5ed".into();
        app.update(Msg::Automations(AutomationsMsg::Happened(
            "review".into(),
            fires,
        )));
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
        let next = format!("next {}", forge::automations::near(tomorrow_noon, now));
        assert!(text.contains(&format!("review         {next} ")), "{text}");
        assert!(text.contains("board-summary  off after failing"), "{text}");
        let was = forge::automations::near(yesterday, now);
        assert!(text.contains(&format!("{was} commit 1d0e5ed")), "{text}");
    }

    /// What forged says to what you asked is on the page, where you asked:
    /// a refusal, or why the list can't be read.
    #[test]
    fn what_forged_says_is_on_the_page() {
        let mut app = app();
        app.show(Screen::Factory, Focus::Within);
        let failed = "forge: this factory can't be used: forge.toml is broken";
        let unlisted = || AutomationsMsg::Failed(AutomationCall::Load, failed.into());
        app.update(Msg::Automations(unlisted()));
        let text = screen(&app, 80, 24);
        assert!(text.contains("forge.toml is broken"), "{text}");
        assert!(!text.contains("Loading"), "{text}");
        // A key doesn't end it; being listed at last does, and when it
        // fails once listed, being listed again.
        press(&mut app, KeyCode::Down);
        assert!(screen(&app, 80, 24).contains("forge.toml is broken"));
        for _ in 0..2 {
            app.update(Msg::Automations(AutomationsMsg::Listed(listed(None))));
            assert!(!screen(&app, 80, 24).contains("forge.toml is broken"));
            app.update(Msg::Automations(unlisted()));
            assert!(screen(&app, 80, 24).contains("forge.toml is broken"));
        }
        // Nor does what you did next: it's said beside it.
        app.update(Msg::Automations(unlisted()));
        app.update(Msg::Automations(AutomationsMsg::Did(
            AutomationCall::PauseAll,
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
        let mut app = on_automations(listed(None));
        let unread = "the event log can't be read";
        let call = AutomationCall::LoadHappened("review".into());
        app.update(Msg::Automations(AutomationsMsg::Failed(
            call,
            unread.into(),
        )));
        let text = opened(&mut app, 80, 24);
        let recent = text.find("recent").expect("recent shown");
        let at = text.find("can't be read").expect("said");
        assert!(at > recent, "{text}");
        press(&mut app, KeyCode::Down);
        assert!(!opened(&mut app, 80, 24).contains("can't be read"));

        let mut app = on_automations(listed(None));
        let refused = "forge: this Mac isn't the factory's automation host";
        let not_run =
            AutomationsMsg::Failed(AutomationCall::RunNow("review".into()), refused.into());
        app.update(Msg::Automations(not_run));
        let text = screen(&app, 80, 24);
        assert!(
            flat(&text).contains("× forge: this Mac isn't the factory's automation host"),
            "{text}"
        );
        assert!(text.contains("review"), "{text}");
        // Listed again or moved on from, it's still said; the next `space`
        // or `r` ends it.
        app.update(Msg::Automations(AutomationsMsg::Listed(listed(None))));
        assert!(flat(&screen(&app, 80, 24)).contains("automation host"));
        press(&mut app, KeyCode::Down);
        assert!(flat(&screen(&app, 80, 24)).contains("automation host"));
        press(&mut app, KeyCode::Char('r'));
        assert!(!flat(&screen(&app, 80, 24)).contains("automation host"));
    }

    /// Whatever its project, the event's or its own, an automation's run
    /// changes nothing: it works in a copy, or has no files.
    #[test]
    fn what_an_automations_run_may_do_is_said() {
        let mut list = listed(None);
        for project in [None, Some("shop".to_string())] {
            list.automations[1].project = project;
            let app = on_automations(list.clone());
            let text = screen(&app, 164, 40);
            assert!(text.contains("never edit,"), "{text}");
        }
    }

    /// An automation shows what it does and what came of it, and always
    /// its file, what its run may do, its guards and the lines of
    /// forge.toml that would make a Mac run them: `v` folds nothing here.
    #[test]
    fn an_automations_file_rules_and_guards_always_show() {
        let mut list = listed(None);
        list.here = false;
        list.host = None;
        let mut app = on_automations(list);
        app.update(Msg::Automations(AutomationsMsg::Happened(
            "review".into(),
            vec![AutomationFire {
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
            "review · on",
            "on a commit to main",
            "reviewer",
            "Review the diff.",
            "off after failing",
            "commit c41e7a2 · run #17 completed",
            "None starts anything here: no Mac runs them yet",
        ];
        let machinery = [
            "defined in automations/review.toml",
            "commit or push; anything else it asks you for",
            "once for each event",
            "`[automations]`",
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
        let mut app = on_automations(listed(None));
        let name = || "review".to_string();
        assert!(hint_line(&app).contains("space switch off"));
        assert_eq!(
            press(&mut app, KeyCode::Char(' ')),
            calls(AutomationCall::SwitchOff(name()))
        );
        assert_eq!(
            press(&mut app, KeyCode::Char('r')),
            calls(AutomationCall::RunNow(name()))
        );
        let next = "board-summary".to_string();
        assert_eq!(
            press(&mut app, KeyCode::Down),
            calls(AutomationCall::LoadHappened(next.clone()))
        );
        assert!(hint_line(&app).contains("space switch on"));
        assert_eq!(
            press(&mut app, KeyCode::Char(' ')),
            calls(AutomationCall::SwitchOn(next))
        );
        press(&mut app, KeyCode::Up);
        assert!(hint_line(&app).contains("space switch off"));
    }

    #[test]
    fn why_none_starts_is_said_over_them() {
        let app = on_automations(listed(Some(5)));
        let text = screen(&app, 90, 30);
        assert!(text.contains("None starts anything here: paused"), "{text}");
        let mut app = on_automations(AutomationList {
            automations: Vec::new(),
            ..listed(None)
        });
        assert!(screen(&app, 90, 30).contains("No automations yet"));
        assert!(press(&mut app, KeyCode::Char(' ')).is_empty());
    }
}
