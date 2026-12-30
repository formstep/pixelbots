//! A mention in Waiting: what it wants, the bot's message as the chat draws
//! it, then the rest of the ask. Where the message doesn't fit whole it's cut
//! from its end, and a line says how much is left and what shows it. Where
//! none of it fits, a line in its place says so.

use super::PAD;
use crate::tui::app::App;
use crate::tui::mentions::Stands;
use crate::tui::view::Theme;
use crate::tui::view::ask::{UnderItsName, card_less_a_row, under_its_name};
use crate::tui::view::chat::{MEASURE, written};
use crate::tui::view::rows::Row;
use crate::tui::view::text::{tail_cut, wrap};
use forge::text::{clean, place};
use forge::when::clock;
use forge_proto::ApprovalInfo;

/// The message an ask is about.
struct Quoted<'a> {
    bot: &'a str,
    text: &'a str,
    at_ms: i64,
    /// Where the rest of it is, in words.
    rest: String,
}

impl<'a> Quoted<'a> {
    /// The message `a` is about, if it's about one.
    fn of(app: &App, a: &'a ApprovalInfo) -> Option<Self> {
        let (mention, stands) = app.mention_in(a)?;
        let place = place(&mention.channel);
        Some(Self {
            bot: &mention.bot,
            text: &mention.text,
            at_ms: a.created_at_ms,
            rest: match stands {
                Stands::Message(_) => format!(": ⏎ opens it in {place}"),
                Stands::OnCard(card) => format!(": ⏎ opens card #{card}"),
                Stands::InChat => format!(", in {place} at {}", clock(a.created_at_ms)),
            },
        })
    }

    /// All of it as rows, its words `width` wide; none if it has none.
    fn rows(&self, app: &App, t: &Theme, width: u16) -> Vec<Row> {
        let text = clean(self.text);
        if text.trim().is_empty() {
            return Vec::new();
        }
        // Whose it is, the ask's first row says.
        let by = (&*clean(self.bot), self.at_ms);
        let whole = written(app, t, by, text.trim_end(), width.into());
        whole.into_iter().skip(1).collect()
    }
}

/// Ask `a` under the row that says whose it is, with the message it's about
/// if it's about one, in at most `most` rows `width` wide. Where no row of
/// the message fits, a line that says where it is stands in its place, if
/// the ask can spare it a row.
pub(super) fn with_its_message(
    app: &App,
    t: &Theme,
    a: &ApprovalInfo,
    width: u16,
    most: usize,
) -> Vec<Row> {
    let asked = under_its_name(app, a, t, width, most);
    let Some(said) = Quoted::of(app, a) else {
        return asked.rows;
    };
    let text = width.saturating_sub(PAD * 3).clamp(10, MEASURE);
    let whole = said.rows(app, t, text);
    if whole.is_empty() {
        return asked.rows;
    }
    let left = most.saturating_sub(asked.rows.len());
    if whole.len() <= left {
        return told(asked, whole);
    }
    let says = |rows| {
        let s = if rows == 1 { "" } else { "s" };
        let more = format!("⋯ {rows} more line{s}{}", said.rest);
        let lines = wrap(&more, text.into()).into_iter();
        lines.map(|line| Row::text(PAD, line, t.accent)).collect()
    };
    if let Some(start) = cut(&whole, left, says) {
        return told(asked, start);
    }
    let Some(less) = card_less_a_row(app, a, t, width, most) else {
        return asked.rows;
    };
    let line = tail_cut(&format!("⋯ its message{}", said.rest), text.into());
    told(less, vec![Row::text(PAD, line, t.accent)])
}

/// The ask with the rows of what was `said` after what it wants.
fn told(asked: UnderItsName, said: Vec<Row>) -> Vec<Row> {
    let UnderItsName { mut rows, titled } = asked;
    rows.splice(titled..titled, said);
    rows
}

/// The start of `whole`, too long for `most` rows, in as many: at its end,
/// and never right after a blank one or one that counts what's before the
/// next, those that `says` how many are left out. `None` where not even its
/// first row fits.
fn cut(whole: &[Row], most: usize, says: impl Fn(usize) -> Vec<Row>) -> Option<Vec<Row>> {
    let all = whole.len();
    let kept = most.checked_sub(says(all).len()).filter(|kept| *kept > 0)?;
    let mut rows = whole[..kept].to_vec();
    while rows.last().is_some_and(|row| is_blank(row) || counts(row)) {
        rows.pop();
    }
    let more = says(all - rows.len());
    rows.extend(more);
    Some(rows)
}

/// Whether a row of a message says nothing: its edge doesn't count.
fn is_blank(row: &Row) -> bool {
    let mut said = row.line.spans.iter().flat_map(|span| span.content.chars());
    said.all(|c| c == '│' || c.is_whitespace())
}

/// Whether a row says how many lines are left out before the next. A bot's
/// row begins with its edge, so none of its words can.
fn counts(row: &Row) -> bool {
    row.line.to_string().trim_start().starts_with('⋯')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::keys::asks::tests::{mention_ask, show, written_in};
    use crate::tui::keys::tests::with_bots;
    use forge::text::LEADS_CHAT;
    use forge_proto::Ask;

    const WIDTH: u16 = 54;

    fn words(rows: &[Row]) -> Vec<String> {
        let text = |row: &Row| row.line.spans.iter().map(|s| &*s.content).collect();
        rows.iter().map(text).collect()
    }

    /// Ask `a` with its message, and the ask alone, in `most` rows.
    fn drawn(a: &ApprovalInfo, width: u16, most: usize) -> [Vec<String>; 2] {
        let mut app = with_bots();
        show(&mut app, vec![a.clone()]);
        app.open_waiting();
        let t = Theme::color();
        let both = with_its_message(&app, &t, a, width, most);
        let alone = under_its_name(&app, a, &t, width, most).rows;
        [both, alone].map(|rows| words(&rows))
    }

    /// A mention that says `text` in `place`, in `message`.
    fn mention(place: &str, message: Option<&str>, text: &str) -> ApprovalInfo {
        let mut asked = written_in(mention_ask(8), place, message);
        if let Ask::Mention(m) = &mut asked.ask {
            m.text = text.into();
        }
        asked
    }

    /// `rows` without those that `whole`, the ask alone, doesn't have.
    fn of_the_ask(rows: &[String], whole: &[String]) -> Vec<String> {
        let its = rows.iter().filter(|row| whole.contains(row));
        its.cloned().collect()
    }

    #[test]
    fn a_line_says_where_the_message_is_when_none_of_it_fits() {
        let long = "a line\n".repeat(30);
        let at = clock(0);
        for (asked, line) in [
            (
                mention("#61", Some("m10"), &long),
                "⋯ its message: ⏎ opens card #61".to_string(),
            ),
            (
                mention("all", Some("m10"), &long),
                format!("⋯ its message: ⏎ opens it in {LEADS_CHAT}"),
            ),
            (
                mention("all", None, &long),
                format!("⋯ its message, in {LEADS_CHAT} at {at}"),
            ),
        ] {
            let [_, whole] = drawn(&asked, WIDTH, 100);
            let all = whole.len();
            for most in 0..=all + 20 {
                let [rows, alone] = drawn(&asked, WIDTH, most);
                assert!(rows.len() <= most, "{most}: {rows:#?}");
                let begun = rows.iter().any(|row| row.contains("│ a line"));
                let counted = rows.iter().any(|row| row.contains("more lines: ⏎ "));
                assert!(begun || !counted, "{most}: {rows:#?}");
                let says = rows.iter().position(|row| row.trim() == line);
                assert!(says.is_none_or(|at| at == 1), "{most}: {rows:#?}");
                if most > all {
                    assert_ne!(says.is_some(), begun, "{most}: {rows:#?}");
                    assert_eq!(of_the_ask(&rows, &whole), whole, "{most}");
                } else {
                    // The ask has no row to spare.
                    assert_eq!(rows, alone, "{most}");
                }
            }
        }
    }

    #[test]
    fn a_message_without_words_has_no_line() {
        let asked = mention("all", Some("m10"), " \n\u{1b}[2J ");
        for most in 0..=12 {
            let [rows, _] = drawn(&asked, WIDTH, most);
            assert!(!rows.join("\n").contains("its message"), "{rows:#?}");
        }
    }

    #[test]
    fn a_message_that_fits_stands_whole_right_after_what_the_ask_wants() {
        let asked = mention("all", Some("m10"), "Done.\n\nIt works.");
        let [rows, alone] = drawn(&asked, WIDTH, 100);
        assert_eq!(rows[0], alone[0]);
        assert_eq!(
            rows[1..4],
            ["  │ Done.", "  │ ", "  │ It works."],
            "{rows:#?}"
        );
        assert_eq!(rows[4..], alone[1..]);
    }

    #[test]
    fn a_long_place_is_cut_to_one_row() {
        let asked = mention(&"long-name-".repeat(8), Some("m10"), &"a line\n".repeat(30));
        let [_, whole] = drawn(&asked, 44, 100);
        let [rows, _] = drawn(&asked, 44, whole.len() + 1);
        assert!(
            rows[1].trim().starts_with("⋯ its message: ⏎ opens it in"),
            "{rows:#?}"
        );
        assert!(rows[1].ends_with('…'), "{rows:#?}");
        assert_eq!(rows.len(), whole.len() + 1);
    }
}
