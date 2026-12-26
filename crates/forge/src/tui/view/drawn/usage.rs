//! The usage page ("The usage page" in
//! docs/design/terminal-after-review-screens.md) beside its sketch, and what
//! the sketch only tells of. How your limits stand is `limits`'. To print it:
//!
//! ```sh
//! cargo test -p forge --locked --bin forge the_usage_page_as_drawn -- --nocapture --test-threads 1
//! ```

use super::limits::{SIZES, on_a_tuesday};
use super::{assert_holds, buffer, rows};
use crate::tui::app::{App, Msg};
use crate::tui::factory::Item;
use crate::tui::theme::Theme;
use crate::tui::view::factory::tests::{a_week_of, noon, on};
use forge::when::weekday;
use forge_proto::UsageSummary;

/// The day's budget used, at the end of a week `days` long.
fn spent(days: usize) -> UsageSummary {
    let mut all = a_week_of(days);
    all.today.tokens = all.daily_tokens;
    let today = all.week.last_mut().expect("today");
    today.used = all.today;
    all
}

fn told(app: &mut App, usage: UsageSummary) {
    app.update(Msg::Usage(Ok(usage)));
}

/// A state: its name, and what makes it of the page as sketched.
type State = (&'static str, fn(&mut App));

const STATES: [State; 7] = [
    ("As sketched", |_| ()),
    ("A full week", |app| told(app, a_week_of(7))),
    ("A Monday", |app| told(app, a_week_of(1))),
    ("The budget is used", |app| told(app, spent(3))),
    ("The budget is used on a Monday", |app| told(app, spent(1))),
    ("Not read yet", |app| app.factory.usage = None),
    ("Can't be read", |app| {
        let why = "forged closed the connection".into();
        app.update(Msg::Usage(Err(why)));
    }),
];

/// `shown` with its days as they're sketched: two were before today.
fn on_the_sketchs_days(shown: Vec<String>) -> Vec<String> {
    let before = |days: i64| weekday(noon() - days * 24 * 3_600_000);
    let [two, one] = [before(2), before(1)];
    let rows = on_a_tuesday(shown).into_iter();
    rows.map(|row| row.replace(&two, "wed dec 23").replace(&one, "thu dec 24"))
        .collect()
}

/// Each state at each size, with color and without. A routine switched
/// itself off here, unlike in the sketch, which the page says where the list
/// isn't beside it.
#[test]
fn the_usage_page_as_drawn() {
    for (name, state) in STATES {
        for (size, sketch) in SIZES.into_iter().zip([SMALL, USUAL, BESIDE]) {
            for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                let mut app = on(&Item::Usage, size);
                state(&mut app);
                // With its budget used, usage is a line of `needs a look`.
                app.pick_item_of_factory(Item::Usage);
                app.factory.open = size.0 < 164;
                let shown = rows(&buffer(&app, &t, size.0, size.1));
                println!("\n== {name}, {}×{}, {colors}\n", size.0, size.1);
                println!("{}", shown.join("\n"));
                if name == "As sketched" {
                    let shown = on_the_sketchs_days(shown);
                    let from = if size.0 < 164 { 0 } else { 92 };
                    let page = shown.iter().map(|row| row.chars().skip(from).collect());
                    assert_holds(&page.collect::<Vec<_>>(), sketch, name);
                }
            }
        }
    }
}

/// 60×20, down to the footer. The sketch has a day no routine switched
/// itself off on, so it counts one line fewer.
const SMALL: &str = "   \
   Your limits · all your use counts, also outside Forge

   Claude                            used          resets
   session                            47%  tomorrow 01:00
   week                               49%       tue 10:00
   week, Fable                        41%       tue 10:00

   Used in this factory            tokens     of 2M a day
   wed dec 23                        1.3M             65%
   thu dec 24                        1.2M             60%
   today                             412k             21%

   needed you   3 asks today, answered in 4 min on
   … 3 more lines · pgdn
────────────────────────────────────────────────────────────";

/// 80×24.
const USUAL: &str = "   \
   Your limits · all your use counts, also outside Forge

   Claude                                                used          resets
   session                                                47%  tomorrow 01:00
   week                                                   49%       tue 10:00
   week, Fable                                            41%       tue 10:00

   Used in this factory                                tokens     of 2M a day
   wed dec 23                                            1.3M             65%
   thu dec 24                                            1.2M             60%
   today                                                 412k             21%

   needed you   3 asks today, answered in 4 min on average
   went wrong   2 runs failed · 1 routine switched itself off




────────────────────────────────────────────────────────────────────────────────";

/// 164×44, beside the list, which says what today used.
const BESIDE: &str = "\
Your limits · all your use counts, also outside Forge

Claude                                           used          resets
session                                           47%  tomorrow 01:00
week                                              49%       tue 10:00
week, Fable                                       41%       tue 10:00

Used in this factory                           tokens     of 2M a day
wed dec 23                                       1.3M             65%
thu dec 24                                       1.2M             60%

needed you   3 asks today, answered in 4 min on average
went wrong   2 runs failed
";
