//! Your limits on the factory's `used` (docs/design/usage-limits-screens.md);
//! the page where all is well is held to its
//! sketch by `usage`. To print them:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge your_limits_as_drawn -- --nocapture --test-threads 1
//! ```

use super::{buffer, rows};
use crate::tui::app::{App, Msg};
use crate::tui::factory::Item;
use crate::tui::theme::Theme;
use crate::tui::view::factory::tests::{limits, noon as now, on};
use crate::tui::view::tests::flat;
use forge_proto::{LimitsRead, ProviderLimits, RunStatus, UsageLimit, WaitReason};

/// A state: its name, what makes it of the page where all is well, and what
/// the rows say.
type State = (&'static str, fn(&mut App), &'static [&'static str]);

/// The smallest window, the usual one, and one with the sidebar.
pub(super) const SIZES: [(u16, u16); 3] = [(60, 20), (80, 24), (164, 44)];

const MINUTE: i64 = 60_000;

const NO_ANSWER: &str = "Claude Code didn't answer in time";

const STATES: &[State] = &[
    (
        "All well",
        |_| (),
        &["session 47% tomorrow 01:00", "week, Fable 41%"],
    ),
    (
        "One nearly used",
        |app| claude(app, |_, read| read.limits[0].percent = 93),
        &["session · ! nearly used 93% tomorrow 01:00"],
    ),
    (
        "One reached while a run waits",
        |app| {
            claude(app, |_, read| read.limits[0].percent = 100);
            let mut runs = app.runs.clone();
            let run = runs.iter_mut().find(|run| run.number == 152);
            let run = run.expect("listed");
            run.status = RunStatus::Waiting;
            run.wait_reason = Some(WaitReason::Provider);
            app.update(Msg::Runs(runs));
        },
        &[
            "session · ! reached 100% tomorrow 01:00",
            "Run #152 goes on by itself once the limit resets.",
        ],
    ),
    (
        "Not read yet",
        |app| app.factory.limits = None,
        &["Claude loading…"],
    ),
    (
        "Can't be read, never read before",
        |app| {
            let mut all = limits(today(), now());
            all.providers[0].read = None;
            all.providers[0].unread = Some(NO_ANSWER.into());
            app.update(Msg::Limits(Ok(all)));
        },
        &["× can't be read: Claude Code didn't answer in time"],
    ),
    (
        "Can't be read, with older numbers",
        |app| {
            claude(app, |claude, read| {
                claude.unread = Some(NO_ANSWER.into());
                read.at_ms = now() - 32 * MINUTE;
            });
        },
        &["session 47%", "× can't be read now: Claude Code didn't"],
    ),
    (
        "Old numbers, one limit reset since",
        |app| {
            claude(app, |_, read| {
                read.at_ms = now() - 187 * MINUTE;
                read.limits[0].resets_at_ms = Some(now() - MINUTE);
            });
        },
        &["session passed", "week 49%"],
    ),
    (
        "Numbers of yesterday",
        |app| claude(app, |_, read| read.at_ms = now() - 24 * 60 * MINUTE),
        &["yesterday ", "session 47%"],
    ),
    (
        "No limits",
        |app| claude(app, |_, read| read.limits.clear()),
        &["Claude gives no limits now."],
    ),
    (
        "Two providers",
        |app| {
            let mut all = limits(today(), now());
            let limit = |name: &str, percent| UsageLimit {
                name: name.into(),
                percent,
                resets_at_ms: Some(now() + 90 * MINUTE),
            };
            all.providers.push(ProviderLimits {
                name: "Codex".into(),
                read: Some(LimitsRead {
                    at_ms: now(),
                    limits: vec![limit("session", 12), limit("week", 91)],
                }),
                unread: None,
            });
            app.update(Msg::Limits(Ok(all)));
        },
        &["week, Fable 41%", "Codex used resets session 12%"],
    ),
];

fn today() -> jiff::civil::Date {
    jiff::Zoned::now().date()
}

/// Makes `change` to Claude's limits, read just now.
fn claude(app: &mut App, change: impl FnOnce(&mut ProviderLimits, &mut LimitsRead)) {
    let mut all = limits(today(), now());
    let provider = &mut all.providers[0];
    let mut read = provider.read.take().expect("read");
    change(provider, &mut read);
    provider.read = Some(read);
    app.update(Msg::Limits(Ok(all)));
}

/// `shown` with the weekday the weeks reset on, four days from now, as it's
/// sketched.
pub(super) fn on_a_tuesday(shown: Vec<String>) -> Vec<String> {
    let day = today().checked_add(jiff::Span::new().days(4));
    let day = day.expect("a day").strftime("%a").to_string();
    let resets = format!("{} 10:00", day.to_lowercase());
    let rows = shown.into_iter();
    rows.map(|row| row.replace(&resets, "tue 10:00")).collect()
}

/// Each state's page at each size, with color and without.
#[test]
fn your_limits_as_drawn() {
    for (name, state, says) in STATES {
        for size in SIZES {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = on(&Item::Usage, size);
                state(&mut app);
                let drawn = buffer(&app, &t, size.0, size.1);
                let shown = on_a_tuesday(rows(&drawn)).join("\n");
                println!("\n== {name}, {}×{}, {colors}\n\n{shown}", size.0, size.1);
                let page = flat(&shown);
                for said in *says {
                    assert!(page.contains(said), "{name}, {size:?}: no {said:?}: {page}");
                }
            }
        }
    }
}
