//! What was said on a card, as a run that works on it is given it (spec
//! §10.1), oldest first: all that you wrote and what bots commented, and of
//! each earlier run its last reply and how it ended, not its steps.
//!
//! Only your words stand as they are. A bot's are fenced as untrusted (spec
//! §16.1), and what a run wrote after reading untrusted content taints the
//! run that's given it.

use super::untrusted;
use crate::runs::trust;
use crate::tools::card_comments::hint;
use forge_core::redact::Redactor;
use forge_store::messages::{self, CardReply, Message};
use forge_store::runs::{self, Run};
use forge_store::{Connection, StoreError};
use std::collections::HashSet;

/// The most characters given besides the bot's own last words: as many as
/// your longest message has. The oldest are left out for the newer.
///
/// It counts what the run reads, once secrets are hidden: the heading, who
/// said each and what stands between them too.
const MOST: usize = 100_000;

/// The most characters of what a bot said at once.
const BOT_CHARS: usize = 10_000;

/// The most characters of the last thing the run's own bot said, which has
/// this room to itself.
const OWN_CHARS: usize = 100_000;

/// What stands between two things said.
const BETWEEN: &str = "\n\n";

/// What a text that was cut ends with.
const CUT: &str = " […]";

/// What was said on a card, for a run to read.
#[derive(Debug, Default)]
pub struct Said {
    /// Empty if nothing was.
    pub text: String,
    /// Why reading it taints the run.
    pub sources: Vec<String>,
}

/// What's said on card `number` to a run of `bot` that works on it. `asked`
/// is your message that starts the run, which is never left out. The runs of
/// the workflow run `within` don't count as earlier: its step is told what it
/// needs of them.
pub fn on_card(
    conn: &Connection,
    number: i64,
    within: Option<&str>,
    asked: Option<&str>,
    bot: &str,
    secrets: &Redactor,
) -> Result<Said, StoreError> {
    let mut told = Vec::new();
    messages::visit_card(conn, number, within, |message, reply| {
        told.push((message, reply));
        Ok(())
    })?;
    let replies = told.iter().filter(|(m, _)| m.reply.is_some());
    let spoke: HashSet<_> = replies.filter_map(|(m, _)| m.run_id.as_deref()).collect();
    let of_step = |run: &Run| within.is_some() && run.workflow_run.as_deref() == within;
    let mut silent = runs::of_card(conn, number)?;
    silent.retain(|run| {
        run.status.is_terminal() && !of_step(run) && !spoke.contains(run.id.as_str())
    });
    let telling = Telling {
        intro: "What was said on the card, oldest first",
        its_card: Some(number),
        bot,
        asked,
        secrets,
    };
    Ok(telling.of(&told, &silent))
}

/// What bots said on card `number` since `run` was queued: it waited for one
/// at work there, and its task was written before. What you wrote since is
/// for the run that follows it.
pub fn by_bots_since(
    conn: &Connection,
    number: i64,
    run: &Run,
    secrets: &Redactor,
) -> Result<Said, StoreError> {
    let mut since = Vec::new();
    let queued = format!("run:{}", run.number);
    messages::visit_card_since(conn, number, &queued, |message, reply| {
        since.push((message, reply));
        Ok(())
    })?;
    let telling = Telling {
        intro: "From Forge: bots said this on the card since, oldest first",
        its_card: run.card.filter(|card| *card == number),
        bot: &run.bot,
        asked: None,
        secrets,
    };
    Ok(telling.of(&since, &[]))
}

/// How a run of `bot` is told what was said on a card: what a run starts
/// from and what a waiting one catches up on are held to the same bounds
/// here.
struct Telling<'a> {
    intro: &'static str,
    /// The card, if it's the run's own: one that's only asked there can't
    /// read the rest of what was said on it.
    its_card: Option<i64>,
    bot: &'a str,
    asked: Option<&'a str>,
    secrets: &'a Redactor,
}

impl Telling<'_> {
    /// `told`, each with the run it's the last reply of, and the runs that
    /// were `silent`, in the order they came.
    fn of(&self, told: &[(Message, Option<CardReply>)], silent: &[Run]) -> Said {
        let mut newest = told.iter().rev().map(|(message, _)| message);
        let own = newest.find(|m| m.author_kind == "bot" && m.author == self.bot);
        let own = own.map(|m| m.id.as_str());
        let stays = |message: &Message| match Some(message.id.as_str()) {
            id if id == own => Stays::Own,
            id if id == self.asked => Stays::Asked,
            _ => Stays::IfRoom,
        };
        let others = told.iter().filter(|(m, _)| stays(m) == Stays::IfRoom);
        let room = self.room(others.count() + silent.len());
        let mut silent = silent.iter().peekable();
        let mut parts = Vec::new();
        for (message, reply) in told {
            let before = |run: &&Run| run.finished_at_ms <= Some(message.ts_ms);
            while let Some(run) = silent.next_if(before) {
                parts.push(Part::silent(run));
            }
            parts.push(self.part(message, reply.as_ref(), stays(message), room));
        }
        parts.extend(silent.map(Part::silent));
        self.within_bounds(parts)
    }

    /// What `message` says, cut to what its place among the others allows;
    /// `room` is what all of them but the bot's own last words have.
    fn part<'m>(
        &self,
        message: &'m Message,
        reply: Option<&CardReply>,
        stays: Stays,
        room: usize,
    ) -> Part<'m> {
        let attributed = |text: &str| match reply {
            Some(run) => last_words(run, text),
            None => written(&message.author, &message.author_kind, text),
        };
        let usual = if message.author_kind == "you" {
            MOST
        } else {
            BOT_CHARS
        };
        // Secrets go before anything is cut: no part of one is left at the
        // end. Only what was said is cleared: a bot can write the `.env` a
        // value is from, and it takes no label or fence of Forge's away.
        let said = self.secrets.redact(&message.text);
        let length = said.chars().count();
        let most = match stays {
            Stays::Own => OWN_CHARS,
            // It's never left out, so what stands around it counts here, and
            // how to read the rest only where it's cut.
            Stays::Asked => {
                let beside = |around: &[&str]| {
                    let around: usize = around.iter().map(|text| text.chars().count()).sum();
                    usual.min(room.saturating_sub(around))
                };
                let label = attributed("");
                let whole = beside(&[&label, BETWEEN]);
                if length > whole {
                    beside(&[&label, BETWEEN, CUT, &self.rest()])
                } else {
                    whole
                }
            }
            Stays::IfRoom => usual,
        };
        let mut text = cut(&said, most);
        if length > most {
            text.push_str(&self.rest());
        }
        Part {
            text: attributed(&text),
            message: Some(message),
            stays,
        }
    }

    /// `parts` without the oldest that are too much, under a heading that
    /// says so.
    fn within_bounds(&self, mut parts: Vec<Part<'_>>) -> Said {
        if parts.is_empty() {
            return Said::default();
        }
        let own = parts.iter().filter(|part| part.stays == Stays::Own);
        let own: usize = own.map(Part::chars).sum();
        let others = parts.iter().filter(|part| part.stays == Stays::IfRoom);
        let room = self.room(others.count());
        let left_out = leave_out(&mut parts, room + own);
        let mut text = self.heading(left_out);
        for part in &parts {
            text.push_str(BETWEEN);
            text.push_str(&part.text);
        }
        Said {
            text,
            sources: trust::of_messages(parts.iter().filter_map(|part| part.message)),
        }
    }

    /// The characters there are besides the bot's own last words, where
    /// `others` may be left out: what the longest heading leaves.
    fn room(&self, others: usize) -> usize {
        MOST.saturating_sub(self.heading(others).chars().count())
    }

    /// What stands above it all: that the `left_out` oldest aren't given, if
    /// any, and how to read them.
    fn heading(&self, left_out: usize) -> String {
        let intro = self.intro;
        let without = match left_out {
            0 => return format!("{intro}:"),
            1 => "without the oldest, which is too much to give you".to_string(),
            n => format!("without the {n} oldest, which are too much to give you"),
        };
        let how = self.how_to_read("\n", "the omitted comments");
        format!("{intro}, {without}:{how}")
    }

    /// Said where a text was cut: how to read the rest.
    fn rest(&self) -> String {
        self.how_to_read(" ", "the rest")
    }

    /// After `gap`, how the run reads `what` it isn't given; empty if it
    /// can't.
    fn how_to_read(&self, gap: &str, what: &str) -> String {
        self.its_card.map_or_else(String::new, |card| {
            format!("{gap}Read {what} with {}.", hint(card, 1))
        })
    }
}

/// Whether something said is given however much there is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stays {
    /// Only if the newer ones leave it room.
    IfRoom,
    /// Your message that starts the run stays, in the room all share.
    Asked,
    /// The last words of the run's own bot stay, in room of their own.
    Own,
}

/// One thing said on a card, or a run that said nothing.
struct Part<'m> {
    text: String,
    message: Option<&'m Message>,
    stays: Stays,
}

impl Part<'_> {
    fn silent(run: &Run) -> Self {
        Self {
            text: format!(
                "Run #{} of the bot `{}` {}, and said nothing.",
                run.number,
                run.bot,
                run.status.as_str()
            ),
            message: None,
            stays: Stays::IfRoom,
        }
    }

    /// Its characters, with what stands before it.
    fn chars(&self) -> usize {
        BETWEEN.len() + self.text.chars().count()
    }
}

/// Leave out the oldest `parts` until at most `most` characters are left,
/// but none that stays; how many that is.
fn leave_out(parts: &mut Vec<Part<'_>>, most: usize) -> usize {
    let all = parts.len();
    let stays = |part: &Part<'_>| part.stays != Stays::IfRoom;
    let mut taken: usize = parts.iter().filter(|p| stays(p)).map(Part::chars).sum();
    let mut from = all;
    for (at, part) in parts.iter().enumerate().rev() {
        if !stays(part) {
            taken += part.chars();
        }
        if taken > most {
            break;
        }
        from = at;
    }
    let mut at = 0;
    parts.retain(|part| {
        at += 1;
        at > from || stays(part)
    });
    all - parts.len()
}

/// How an earlier run ended, and what it said last.
fn last_words(run: &CardReply, text: &str) -> String {
    let how = if run.status.is_terminal() {
        run.status.as_str().to_string()
    } else {
        format!("is {}", run.status)
    };
    format!(
        "Run #{} of the bot `{}` {how}. This is what it said last. {}",
        run.number,
        run.bot,
        untrusted(text)
    )
}

/// A message, with who wrote it, fenced unless you did.
pub fn written(author: &str, author_kind: &str, text: &str) -> String {
    if author_kind == "you" {
        return format!("Written by you:\n{text}");
    }
    format!("Written by the bot `{author}`. {}", untrusted(text))
}

/// The first `most` characters of `text`, and that there were more.
pub fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}{CUT}", &text[..end]),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(text: &str, stays: Stays) -> Part<'static> {
        Part {
            text: text.into(),
            message: None,
            stays,
        }
    }

    #[test]
    fn the_oldest_are_left_out_first_but_never_the_message_that_asks() {
        use Stays::{Asked, IfRoom};
        let kept = |parts: &[(&str, Stays)], most| {
            let mut parts: Vec<_> = parts.iter().map(|(t, s)| part(t, *s)).collect();
            let left_out = leave_out(&mut parts, most);
            let texts: Vec<_> = parts.into_iter().map(|p| p.text).collect();
            (texts.join(" "), left_out)
        };
        // What stands before each counts: two characters.
        let some = [("aaaa", IfRoom), ("bbb", IfRoom), ("cc", IfRoom)];
        assert_eq!(kept(&some, 15), ("aaaa bbb cc".into(), 0));
        assert_eq!(kept(&some, 14), ("bbb cc".into(), 1));
        assert_eq!(kept(&some, 8), ("cc".into(), 2));
        assert_eq!(
            kept(&[("a", IfRoom), ("bbbb", IfRoom), ("c", IfRoom)], 7),
            ("c".into(), 2),
            "an older one isn't given in place of a newer"
        );
        assert_eq!(
            kept(&[("aaaa", Asked), ("bbb", IfRoom), ("cc", IfRoom)], 10),
            ("aaaa cc".into(), 1)
        );
        assert_eq!(
            kept(&[("aaaa", Asked), ("b", IfRoom)], 3),
            ("aaaa".into(), 1)
        );
    }

    fn message(id: &str, author_kind: &str, text: String) -> (Message, Option<CardReply>) {
        let message = Message {
            seq: 1,
            id: id.into(),
            channel: "#1".into(),
            author: if author_kind == "you" { "you" } else { id }.into(),
            author_kind: author_kind.into(),
            trust: author_kind.into(),
            text,
            run_id: None,
            reply: None,
            ts_ms: 0,
            visibility: forge_core::chat::Visibility::All,
            approval: None,
            tainted: false,
            news: None,
            limit_resets_at_ms: None,
        };
        (message, None)
    }

    fn telling(secrets: &Redactor) -> Telling<'_> {
        Telling {
            intro: "What was said on the card, oldest first",
            its_card: Some(1),
            bot: "developer",
            asked: Some("asked"),
            secrets,
        }
    }

    /// Many short comments are mostly labels and gaps, and those count: what
    /// the run reads is within the bound, not only what was said.
    #[test]
    fn all_that_a_run_reads_is_within_the_bound() {
        let secrets = Redactor::default();
        let mut told: Vec<_> = (0..20_000)
            .map(|_| message("note", "you", "界".into()))
            .collect();
        let said = telling(&secrets).of(&told, &[]);
        let chars = said.text.chars().count();
        assert!((MOST - 100..=MOST).contains(&chars), "{chars}");
        assert!(said.text.contains("Read the omitted comments with"));

        // The bot's own last words are given beside that, whole.
        told.insert(0, message("developer", "bot", "ä".repeat(OWN_CHARS)));
        let beside = telling(&secrets).of(&told, &[]);
        assert_eq!(beside.text.matches('ä').count(), OWN_CHARS);
        assert_eq!(
            beside.text.matches('界').count(),
            said.text.matches('界').count(),
            "they take no room from the others"
        );
    }

    /// Hiding secrets can make a text longer than your longest message.
    #[test]
    fn the_message_that_asks_is_cut_to_the_bound_once_secrets_are_hidden() {
        let secrets = Redactor::new(["dummy123".to_string()]);
        let told = [
            message("older", "you", "OLDER".into()),
            message("asked", "you", "dummy123".repeat(12_000)),
        ];
        let said = telling(&secrets).of(&told, &[]);
        let chars = said.text.chars().count();
        assert!((MOST - 200..=MOST).contains(&chars), "{chars}");
        assert!(!said.text.contains("dummy"));
        assert!(!said.text.contains("OLDER"));
        assert!(
            said.text
                .ends_with(" […] Read the rest with read_card_comments({\"card\":1,\"part\":1}).")
        );
    }

    /// It's cut where it would go over the bound, and not a character sooner.
    #[test]
    fn the_message_that_asks_is_whole_up_to_the_bound() {
        let secrets = Redactor::default();
        let around = "What was said on the card, oldest first:\n\nWritten by you:\n";
        let fits = MOST - around.chars().count();
        for (length, is_cut) in [(fits, false), (fits + 1, true)] {
            let told = [message("asked", "you", "界".repeat(length))];
            let said = telling(&secrets).of(&told, &[]).text;
            assert_eq!(said.contains("Read the rest with"), is_cut, "{length}");
            let given = said.matches('界').count();
            assert_eq!(given == length, !is_cut, "{given} of {length}");
            assert!(said.chars().count() <= MOST);
        }
    }

    /// A run asked on a card that isn't its own is refused its comments, so
    /// it isn't sent there for the rest.
    #[tokio::test]
    async fn only_a_run_of_the_card_is_told_how_to_read_the_rest() {
        use crate::testing::{card, forged_with_factory, new_run};
        use forge_store::messages::NewMessage;
        let (_home, _daemon, host) = forged_with_factory().await;
        let made = host.write(1, |tx| {
            card(tx)?;
            let asked = runs::insert(tx, new_run("asked", "developer", "#1"))?;
            for n in 0..12 {
                let new = NewMessage {
                    id: &format!("m{n}"),
                    channel: "#1",
                    author: "qa",
                    author_kind: "bot",
                    trust: "bot",
                    text: &"界".repeat(12_000),
                    run_id: None,
                    reply: None,
                    visibility: forge_core::chat::Visibility::All,
                    approval: None,
                };
                messages::insert(tx, new)?;
            }
            let its_own = Run {
                card: Some(1),
                ..asked.clone()
            };
            let secrets = Redactor::default();
            let told = |run: &Run| by_bots_since(tx.conn(), 1, run, &secrets);
            Ok([told(&asked)?.text, told(&its_own)?.text])
        });
        let [asked, its_own] = made.await.expect("told");
        for told in [&asked, &its_own] {
            assert!(told.contains("oldest, which are too much to give you:"));
            assert!(told.contains(CUT));
        }
        assert!(!asked.contains("read_card_comments"), "it's refused that");
        assert!(its_own.contains("Read the omitted comments with read_card_comments"));
        assert!(its_own.contains("Read the rest with read_card_comments"));
    }

    #[test]
    fn a_long_text_is_cut_between_characters() {
        assert_eq!(cut("äöü", 3), "äöü");
        assert_eq!(cut("äöü", 2), "äö […]");
    }
}
