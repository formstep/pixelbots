//! Your limits as sketched, at 22:12 on the day they were drawn.

use super::*;
use crate::tui::after_limit::tests::{asks_you, goes_on};
use crate::tui::app::Msg;
use crate::tui::stands;
use crate::tui::view::factory::tests::{acme, limits, local};
use forge_proto::{LimitsRead, RunStatus, UsageLimits, WaitReason};
use jiff::civil::{Date, date};

/// As wide as the part is at 80 columns and at 60.
const WIDTH: usize = 74;
const SMALL: usize = 54;

const TODAY: Date = date(2026, 12, 25);

fn today(hour: i8, minute: i8) -> i64 {
    local(TODAY.at(hour, minute, 0, 0))
}

fn now() -> i64 {
    today(22, 12)
}

/// Claude's limits, read at `at_ms`, with `change` made to them.
fn claude(at_ms: i64, change: impl FnOnce(&mut ProviderLimits, &mut LimitsRead)) -> App {
    let mut all = limits(TODAY, at_ms);
    let provider = &mut all.providers[0];
    let mut read = provider.read.take().expect("read");
    change(provider, &mut read);
    provider.read = Some(read);
    told(Ok(all))
}

fn told(limits: Result<UsageLimits, String>) -> App {
    let mut app = acme();
    app.now_ms = now();
    app.factory.limits = None;
    app.update(goes_on());
    app.update(Msg::Limits(limits));
    app
}

/// Makes this many of the runs wait for Claude.
fn waits(app: &mut App, runs: usize) {
    for run in app.runs.iter_mut().skip(1).take(runs) {
        stands::now(run, RunStatus::Waiting, Some(WaitReason::Provider));
    }
}

fn drawn(app: &App, width: usize) -> String {
    let rows = rows(app, &Theme::plain(), width);
    let rows = rows.iter().map(|row| row.line.to_string());
    let rows: Vec<String> = rows.map(|row| row.trim_end().to_owned()).collect();
    rows.join("\n")
}

/// What stands under the title, 74 cells wide.
fn under_the_title(app: &App) -> String {
    let all = drawn(app, WIDTH);
    let title = "Your limits · all your use counts, also outside Forge\n\n";
    let under = all.strip_prefix(title);
    under
        .unwrap_or_else(|| panic!("no title: {all}"))
        .to_owned()
}

/// The words in `style` of all the rows.
fn styled(app: &App, style: impl Fn(&Theme) -> Style) -> Vec<String> {
    let t = Theme::color();
    let rows = rows(app, &t, WIDTH);
    let spans = rows.iter().flat_map(|row| &row.line.spans);
    let of_it = spans.filter(|span| span.style == style(&t));
    let words = of_it.map(|span| span.content.trim().to_owned());
    words.filter(|words| !words.is_empty()).collect()
}

#[test]
fn each_limit_says_whats_used_and_when_it_resets() {
    let app = claude(now(), |_, _| ());
    let sketch = "\
Claude                                                used          resets
session                                                47%  tomorrow 01:00
week                                                   49%       tue 10:00
week, Fable                                            41%       tue 10:00";
    assert_eq!(under_the_title(&app), sketch);
    assert_eq!(warning(&app), None);
    assert_eq!(styled(&app, |t| t.strong), ["Your limits", "Claude"]);
    assert!(styled(&app, |t| t.muted).contains(&"47%".into()));
    assert!(styled(&app, |t| t.accent).is_empty());
}

#[test]
fn from_90_percent_its_nearly_used_and_from_100_reached() {
    for (percent, says, warns) in [
        (0, "", None),
        (89, "", None),
        (90, " · ! nearly used", Some("! near a limit")),
        (99, " · ! nearly used", Some("! near a limit")),
        (100, " · ! reached", None),
        (130, " · ! reached", None),
    ] {
        let app = claude(now(), |_, read| read.limits[0].percent = percent);
        let rows = under_the_title(&app);
        let used = format!("{percent}%");
        let name = format!("session{says}");
        let row = format!("{name:<49}{used:>9}{:>16}", "tomorrow 01:00");
        assert_eq!(rows.lines().nth(1), Some(row.as_str()), "{rows}");
        assert_eq!(warning(&app), warns, "{percent}");
        let accent: Vec<String> = match says.strip_prefix(" · ") {
            Some(says) => vec![says.into(), used],
            None => Vec::new(),
        };
        assert_eq!(styled(&app, |t| t.accent), accent);
    }
}

/// The footer says that one is reached, and nothing else that another nearly
/// is.
#[test]
fn the_list_warns_of_a_limit_nearly_used_beside_one_reached() {
    let app = claude(now(), |_, read| {
        read.limits[0].percent = 100;
        read.limits[1].percent = 95;
    });
    assert_eq!(warning(&app), Some("! near a limit"));
}

#[test]
fn a_reached_limit_says_what_becomes_of_the_runs_that_wait() {
    let reached = |_: &mut ProviderLimits, read: &mut LimitsRead| read.limits[0].percent = 100;
    let mut app = claude(now(), reached);
    assert!(!under_the_title(&app).contains("once the limit"));
    waits(&mut app, 1);
    let sketch = "\
Claude                                                used          resets
session · ! reached                                   100%  tomorrow 01:00
week                                                   49%       tue 10:00
week, Fable                                            41%       tue 10:00
Run #152 goes on by itself once the limit resets.";
    assert_eq!(under_the_title(&app), sketch);
    waits(&mut app, 3);
    let three = "\n3 runs go on by themselves once the limit resets.";
    assert!(under_the_title(&app).ends_with(three));

    // As the switch is now, whatever it was when they stopped.
    app.update(asks_you());
    let three = "\nForge asks you about 3 runs once the limit resets.";
    assert!(under_the_title(&app).ends_with(three));
    let mut app = claude(now(), reached);
    app.update(asks_you());
    waits(&mut app, 1);
    let one = "\nForge asks you about run #152 once the limit resets.";
    assert!(under_the_title(&app).ends_with(one));
    app.update(Msg::MacSettings(Err("no answer".into())));
    let rows = under_the_title(&app);
    assert!(!rows.contains("once the limit"), "unknown: {rows}");

    // Claude can be busy for other reasons.
    let mut app = claude(now(), |_, read| read.limits[0].percent = 99);
    waits(&mut app, 1);
    assert!(!under_the_title(&app).contains("once the limit"));
}

#[test]
fn until_they_are_read_theyre_loading() {
    let mut app = acme();
    app.factory.limits = None;
    assert_eq!(under_the_title(&app), "Claude\nloading…");
    let mut all = limits(TODAY, now());
    all.providers[0].read = None;
    assert_eq!(under_the_title(&told(Ok(all))), "Claude\nloading…");
}

#[test]
fn why_they_cant_be_read_is_said_under_what_was_read_before() {
    let why = "Claude Code didn't answer in time";
    let mut never = limits(TODAY, now());
    never.providers[0].read = None;
    never.providers[0].unread = Some(why.into());
    let cant = format!("Claude\n× can't be read: {why}");
    let app = told(Ok(never));
    assert_eq!(under_the_title(&app), cant);
    assert_eq!(styled(&app, |t| t.bad), [&cant["Claude\n".len()..]]);
    // Nor by a forged that doesn't know the question.
    assert_eq!(under_the_title(&told(Err(why.into()))), cant);

    let app = claude(today(21, 40), |claude, _| claude.unread = Some(why.into()));
    let sketch = "\
Claude · as of 21:40                                  used          resets
session                                                47%  tomorrow 01:00
week                                                   49%       tue 10:00
week, Fable                                            41%       tue 10:00
× can't be read now: Claude Code didn't answer in time";
    assert_eq!(under_the_title(&app), sketch);
}

/// While forged is away what it said stays, and gets old.
#[test]
fn an_answer_that_never_came_takes_no_numbers_away() {
    let mut app = claude(now(), |_, _| ());
    let before = under_the_title(&app);
    app.update(Msg::Limits(Err("forged closed the connection".into())));
    assert_eq!(under_the_title(&app), before);
}

#[test]
fn a_limit_whose_reset_has_passed_counts_no_more() {
    let mut app = claude(today(19, 5), |_, read| {
        read.limits[0].percent = 100;
        read.limits[0].resets_at_ms = Some(today(22, 0));
    });
    waits(&mut app, 1);
    let sketch = "\
Claude · as of 19:05                                  used          resets
session                                                             passed
week                                                   49%       tue 10:00
week, Fable                                            41%       tue 10:00";
    assert_eq!(under_the_title(&app), sketch);
    assert_eq!(warning(&app), None);
}

#[test]
fn numbers_say_of_when_they_are_once_theyre_over_ten_minutes_old() {
    let head = |at_ms, width| {
        let app = claude(at_ms, |_, _| ());
        let head = drawn(&app, width)
            .lines()
            .nth(2)
            .expect("a head")
            .to_owned();
        head.split("  ").next().expect("a name").to_owned()
    };
    assert_eq!(head(today(22, 2), WIDTH), "Claude");
    assert_eq!(head(today(22, 1), WIDTH), "Claude · as of 22:01");
    let yesterday = local(date(2026, 12, 24).at(19, 5, 0, 0));
    assert_eq!(head(yesterday, WIDTH), "Claude · as of yesterday 19:05");
    assert_eq!(head(yesterday, SMALL), "Claude · yesterday 19:05");
}

#[test]
fn a_long_name_is_cut_before_what_it_warns_of() {
    let app = claude(now(), |_, read| {
        read.limits[0].name = "a kind of limit nobody here knows".into();
        read.limits[0].percent = 93;
        read.limits[0].resets_at_ms = None;
    });
    let rows = drawn(&app, SMALL);
    let row = rows.lines().nth(3).expect("its row");
    assert!(row.contains("… · ! nearly used"), "{row}");
    assert!(row.ends_with("  93%"), "no reset, no word of it: {row}");
    assert!(rows.lines().all(|row| wide(row) <= SMALL), "{rows}");
}

#[test]
fn claude_may_give_no_limits() {
    let app = claude(now(), |_, read| read.limits.clear());
    assert_eq!(under_the_title(&app), "Claude\nClaude gives no limits now.");
}

/// As drawn; there's only Claude to ask yet.
#[test]
fn a_second_provider_stands_under_the_first() {
    let mut all = limits(TODAY, now());
    let limit = |name: &str, percent, at| UsageLimit {
        name: name.into(),
        percent,
        resets_at_ms: Some(at),
    };
    let sunday = local(date(2026, 12, 27).at(8, 0, 0, 0));
    all.providers.push(ProviderLimits {
        name: "Codex".into(),
        read: Some(LimitsRead {
            at_ms: now(),
            limits: vec![
                limit("session", 12, today(23, 40)),
                limit("week", 80, sunday),
            ],
        }),
        unread: None,
    });
    let sketch = "\
week, Fable                                            41%       tue 10:00

Codex                                                 used          resets
session                                                12%           23:40
week                                                   80%       sun 08:00";
    let rows = under_the_title(&told(Ok(all)));
    assert!(rows.ends_with(sketch), "{rows}");
}
