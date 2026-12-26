//! A selected ask in Waiting that's about what a bot said, a mention or
//! whether a card is done: the bot's message as the chat draws it, then the
//! ask. Where the message doesn't fit whole it's cut from its end, and a line
//! says how much is left and what shows it. Where none of it fits, a line
//! right above the ask says so.

use super::PAD;
use crate::tui::app::App;
use crate::tui::mentions::Stands;
use crate::tui::not_done::whether_done;
use crate::tui::view::Theme;
use crate::tui::view::ask::{Room, card, card_less_a_row};
use crate::tui::view::chat::{MEASURE, news, shows_whole, written};
use crate::tui::view::rows::Row;
use crate::tui::view::text::{tail_cut, wrap};
use forge::text::{clean, place};
use forge::when::clock;
use forge_proto::{ApprovalInfo, CardNews, LastSaid};

/// The message an ask is about.
pub(super) struct Quoted<'a> {
    said: Said<'a>,
    at_ms: i64,
    /// Where the rest of it is, in words.
    rest: String,
}

enum Said<'a> {
    Bot {
        bot: &'a str,
        text: &'a str,
    },
    /// Forge, of the work of card `card`, that it didn't come in.
    Forge {
        card: u64,
        news: CardNews,
    },
}

impl Quoted<'_> {
    /// All of it as rows, its words `width` wide; none if it has none.
    fn rows(&self, app: &App, t: &Theme, width: u16) -> Vec<Row> {
        let width = width.into();
        match &self.said {
            Said::Bot { bot, text } => {
                let text = clean(text);
                if text.trim().is_empty() {
                    return Vec::new();
                }
                written(app, t, (&clean(bot), self.at_ms), text.trim_end(), width)
            }
            Said::Forge { card, news: it } => {
                let (level, rest) = shows_whole(app, *card);
                news(it, self.at_ms, t, width, (level, &rest))
            }
        }
    }

    /// What there's a line about where none of it fits.
    fn name(&self) -> &'static str {
        match self.said {
            Said::Bot { .. } => "its message",
            Said::Forge { .. } => "why it didn't",
        }
    }

    /// What of it isn't there, if `rows` of its rows are cut. Forge's are
    /// the last of more, so they aren't counted.
    fn left_out(&self, rows: usize) -> String {
        match self.said {
            Said::Bot { .. } => format!("{rows} more lines"),
            Said::Forge { .. } => "the rest".into(),
        }
    }
}

impl<'a> Quoted<'a> {
    /// The message `a` is about, if it's about one.
    pub(super) fn of(app: &App, a: &'a ApprovalInfo) -> Option<Self> {
        if let Some(done) = whether_done(a) {
            let card = done.card;
            let rest = format!(": o opens card #{card}");
            if let Some(missed) = done.missed.as_ref().filter(|missed| missed.again) {
                let news = CardNews::DidntComeIn(missed.clone());
                return Some(Self {
                    said: Said::Forge { card, news },
                    at_ms: missed.at_ms,
                    rest,
                });
            }
            let LastSaid {
                bot, text, at_ms, ..
            } = done.said.as_ref()?;
            return Some(Self {
                said: Said::Bot { bot, text },
                at_ms: *at_ms,
                rest,
            });
        }
        let (mention, stands) = app.mention_in(a)?;
        let place = place(&mention.channel, &app.leads_chat());
        Some(Self {
            said: Said::Bot {
                bot: &mention.bot,
                text: &mention.text,
            },
            at_ms: a.created_at_ms,
            rest: match stands {
                Stands::Message(_) => format!(": o opens it in {place}"),
                Stands::OnCard(card) => format!(": o opens card #{card}"),
                Stands::InChat => format!(", in {place} at {}", clock(a.created_at_ms)),
            },
        })
    }
}

/// What ask `a` is about, `said`, a blank row and the ask's card, in at most
/// `most` rows. The card gives up its blank rows where the message then fits
/// whole, or at all. Where no row of it does, a line that says where it is
/// stands on the card instead, if the card can spare it a row.
pub(super) fn under_its_message(
    app: &App,
    t: &Theme,
    (a, said): (&ApprovalInfo, &Quoted<'_>),
    width: u16,
    room: Room,
    most: usize,
) -> Vec<Row> {
    let asks = [room, Room::Tight].map(|room| card(app, a, t, width, room, most));
    let text = width.saturating_sub(PAD).clamp(10, MEASURE);
    let whole = said.rows(app, t, text);
    if whole.is_empty() {
        let [alone, _] = asks;
        return alone;
    }
    let left = |asked: &Vec<Row>| most.saturating_sub(asked.len() + 1);
    let says = |rows| {
        let more = format!("⋯ {}{}", said.left_out(rows), said.rest);
        let lines = wrap(&more, text.into()).into_iter();
        lines.map(|line| Row::text(PAD, line, t.accent)).collect()
    };
    let fits_whole = asks.iter().find(|asked| whole.len() <= left(asked));
    let shown = match fits_whole {
        Some(asked) => Some((whole, asked)),
        None => asks
            .iter()
            .find_map(|asked| Some((cut(&whole, left(asked), says)?, asked))),
    };
    if let Some((mut rows, asked)) = shown {
        rows.push(Row::blank());
        rows.extend_from_slice(asked);
        return rows;
    }
    let [alone, _] = asks;
    let Some(asked) = card_less_a_row(app, a, t, width, most) else {
        return alone;
    };
    let line = format!("⋯ {}{}", said.name(), said.rest);
    let line = tail_cut(&line, text.into());
    let mut rows = vec![Row::text(PAD, line, t.accent)];
    rows.extend(asked);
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
    use crate::tui::not_done::tests::{but, done_ask};
    use forge_proto::{Ask, EditedFile};

    const WIDTH: u16 = 50;

    fn words(rows: &[Row]) -> Vec<String> {
        let text = |row: &Row| row.line.spans.iter().map(|s| &*s.content).collect();
        rows.iter().map(text).collect()
    }

    /// The rows over ask `a` and its own, and the ask's alone, in `most`.
    fn drawn(a: &ApprovalInfo, width: u16, room: Room, most: usize) -> [Vec<String>; 2] {
        let mut app = with_bots();
        show(&mut app, vec![a.clone()]);
        app.open_waiting();
        let t = Theme::color();
        let said = Quoted::of(&app, a).expect("a message");
        let both = under_its_message(&app, &t, (a, &said), width, room, most);
        [both, card(&app, a, &t, width, room, most)].map(|rows| words(&rows))
    }

    /// A mention of 30 lines in `place`, in `message`.
    fn mention(place: &str, message: Option<&str>) -> ApprovalInfo {
        let mut asked = written_in(mention_ask(8), place, message);
        if let Ask::Mention(m) = &mut asked.ask {
            m.text = "a line\n".repeat(30);
        }
        asked
    }

    /// #80, which read from outside and edited five files.
    fn finished(said: &str) -> ApprovalInfo {
        but(done_ask(31), |d| {
            d.tainted = true;
            d.said.as_mut().expect("what it said").text = said.into();
            d.edited = (1..=5)
                .map(|n| EditedFile {
                    path: format!("file-{n}"),
                    lines: None,
                    deleted: false,
                })
                .collect();
        })
    }

    #[test]
    fn a_line_says_where_the_message_is_when_none_of_it_fits() {
        let at = clock(0);
        for (asked, line) in [
            (
                finished(&"a line\n".repeat(30)),
                "⋯ its message: o opens card #80".to_string(),
            ),
            (
                mention("#61", Some("m10")),
                "⋯ its message: o opens card #61".to_string(),
            ),
            (
                mention("all", Some("m10")),
                "⋯ its message: o opens it in lead's chat".to_string(),
            ),
            (
                mention("all", None),
                format!("⋯ its message, in lead's chat at {at}"),
            ),
        ] {
            let [_, whole] = drawn(&asked, WIDTH, Room::Tight, 100);
            let all = whole.len();
            for most in 0..=all + 20 {
                let [rows, alone] = drawn(&asked, WIDTH, Room::Tight, most);
                assert!(rows.len() <= most, "{most}: {rows:#?}");
                let head = rows.iter().any(|row| row.contains("✢ "));
                let counted = rows.iter().any(|row| row.contains("more lines: o "));
                assert!(head || !counted, "{most}: {rows:#?}");
                let says = rows.iter().position(|row| row.trim() == line);
                assert!(says.is_none_or(|at| at == 0), "{most}: {rows:#?}");
                if most > all {
                    assert_ne!(says.is_some(), head, "{most}: {rows:#?}");
                    assert!(rows.ends_with(&whole), "{most}: {rows:#?}");
                } else if most == all {
                    assert_eq!(rows, whole, "the ask stays whole");
                } else if says.is_some() {
                    // Only its box gives up a row, and the count says so.
                    let counts = |row: &&String| !row.contains("more line");
                    let kept = alone.iter().filter(counts).filter(|r| !r.contains("file-"));
                    for row in kept {
                        assert!(rows.contains(row), "{most}: {row:?} in {rows:#?}");
                    }
                    assert!(alone.iter().any(|row| row.contains("file-")), "{most}");
                } else {
                    assert_eq!(rows, alone, "{most}");
                }
            }
        }
    }

    #[test]
    fn a_message_without_words_has_no_line() {
        for most in 0..=12 {
            let [rows, _] = drawn(&finished(" \n\u{1b}[2J "), WIDTH, Room::Tight, most);
            assert!(!rows.join("\n").contains("its message"), "{rows:#?}");
        }
    }

    /// The blank rows of a roomy ask go where the message then fits whole,
    /// or at all; one too long either way leaves them.
    #[test]
    fn a_roomy_ask_goes_tight_for_its_message() {
        let long = finished(&"a line\n".repeat(30));
        let short = finished("Done.");
        let [_, roomy] = drawn(&long, WIDTH, Room::Roomy, 100);
        let [_, tight] = drawn(&long, WIDTH, Room::Tight, 100);
        let over = |asked, most| {
            let [mut rows, _] = drawn(asked, WIDTH, Room::Roomy, most);
            let ask = if rows.ends_with(&roomy) {
                &roomy
            } else {
                assert!(rows.ends_with(&tight), "{most}: {rows:#?}");
                &tight
            };
            rows.truncate(rows.len() - ask.len());
            (rows, ask == &roomy)
        };

        // Its head, its words and the blank row.
        let whole = 3;
        for most in [tight.len() + whole, roomy.len() + whole - 1] {
            let (rows, is_roomy) = over(&short, most);
            assert_eq!((rows.len(), is_roomy), (whole, false), "{rows:#?}");
            assert!(rows[1].contains("Done."), "{rows:#?}");
        }
        assert!(over(&short, roomy.len() + whole).1);

        let (rows, is_roomy) = over(&long, roomy.len());
        assert!(!is_roomy && rows[0].contains("✢ "), "{rows:#?}");
        assert!(rows[rows.len() - 2].contains("more lines: o "), "{rows:#?}");
        assert!(over(&long, roomy.len() + whole).1);

        let (rows, is_roomy) = over(&long, tight.len() + 1);
        assert_eq!(rows, ["  ⋯ its message: o opens card #80"]);
        assert!(!is_roomy);
    }

    #[test]
    fn a_long_place_is_cut_to_one_row() {
        let asked = mention(&"long-name-".repeat(8), Some("m10"));
        let [_, whole] = drawn(&asked, 40, Room::Tight, 100);
        let [rows, _] = drawn(&asked, 40, Room::Tight, whole.len() + 1);
        assert_eq!(rows[0].trim(), "⋯ its message: o opens it in #long-na…");
        assert_eq!(rows[1..], whole);
    }
}
