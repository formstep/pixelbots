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
use forge_store::messages::{self, Message};
use forge_store::runs::{self, Run};
use forge_store::{Connection, StoreError};
use std::fmt::Write as _;

/// The most characters given: as many as your longest message has. The
/// oldest are left out for the newer.
const MOST: usize = 100_000;

/// The most characters of what a bot said at once.
const BOT_CHARS: usize = 10_000;

/// The last thing this bot wrote is reserved separately from the ordinary
/// history budget. Both bounds count redacted Unicode scalar values.
const OWN_CHARS: usize = 100_000;

/// What was said on a card, for a run to read.
#[derive(Debug, Default)]
pub struct Said {
    /// Empty if nothing was.
    pub text: String,
    /// Why reading it taints the run.
    pub sources: Vec<String>,
}

/// What's said on card `number` to a run that works on it. `asked` is your
/// message that starts the run, which is never left out. The runs of the
/// workflow run `within` don't count as earlier: its step is told what it
/// needs of them.
pub fn on_card(
    conn: &Connection,
    number: i64,
    within: Option<&str>,
    asked: Option<&str>,
    bot: &str,
    secrets: &Redactor,
) -> Result<Said, StoreError> {
    let told = visible(conn, number, within)?;
    let of_step = |run: &Run| within.is_some() && run.workflow_run.as_deref() == within;
    let spoke = |run: &Run| {
        told.iter()
            .any(|m| m.reply.is_some() && m.run_id.as_ref() == Some(&run.id))
    };
    let mut silent = runs::of_card(conn, number)?;
    silent.retain(|run| run.status.is_terminal() && !of_step(run) && !spoke(run));
    let mut silent = silent.iter().peekable();
    let own = told
        .iter()
        .rev()
        .find(|message| message.author_kind == "bot" && message.author == bot)
        .map(|message| message.id.as_str());
    let mut reserved = 0;
    let mut parts = Vec::new();
    for message in &told {
        let before = |run: &&Run| run.finished_at_ms <= Some(message.ts_ms);
        while let Some(run) = silent.next_if(before) {
            parts.push(Part::silent(run));
        }
        let run = replied(conn, message)?;
        let is_own = own == Some(message.id.as_str());
        let most = if is_own { OWN_CHARS } else { BOT_CHARS };
        let part = Part {
            stays: is_own || asked == Some(message.id.as_str()),
            ..Part::said(run.as_ref(), message, most, number, secrets)
        };
        if is_own {
            reserved = part.text.chars().count();
        }
        parts.push(part);
    }
    parts.extend(silent.map(Part::silent));
    let left_out = leave_out(&mut parts, MOST + reserved);
    if parts.is_empty() && left_out == 0 {
        return Ok(Said::default());
    }
    let without = without(left_out);
    let intro = format!("What was said on the card, oldest first{without}:");
    Ok(Said::of(intro, &parts, number, left_out))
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
    let since = messages::bots_since(conn, number, &format!("run:{}", run.number))?;
    let own = since
        .iter()
        .rev()
        .find(|m| m.author_kind == "bot" && m.author == run.bot);
    let mut reserved = 0;
    let mut parts = Vec::new();
    for message in &since {
        let is_own = own.is_some_and(|own| own.id == message.id);
        let most = if is_own { OWN_CHARS } else { BOT_CHARS };
        let mut part = Part::said(
            replied(conn, message)?.as_ref(),
            message,
            most,
            number,
            secrets,
        );
        if is_own {
            part.stays = true;
            reserved = part.text.chars().count();
        }
        parts.push(part);
    }
    let left_out = leave_out(&mut parts, MOST + reserved);
    if parts.is_empty() && left_out == 0 {
        return Ok(Said::default());
    }
    let without = without(left_out);
    let intro = format!("From Forge: bots said this on the card since, oldest first{without}:");
    Ok(Said::of(intro, &parts, number, left_out))
}

/// The shared visibility rule for both the opening and the paged reader:
/// bot-visible comments and last replies, except this workflow's replies.
/// Its steps receive only the workflow context selected for them, never
/// the other steps' reports through this conversation.
pub fn visible(
    conn: &Connection,
    number: i64,
    within: Option<&str>,
) -> Result<Vec<Message>, StoreError> {
    let mut visible = Vec::new();
    for message in messages::told_of_card(conn, number)? {
        let run = replied(conn, &message)?;
        let same_workflow = within.is_some()
            && run
                .as_ref()
                .is_some_and(|run| run.workflow_run.as_deref() == within);
        if !same_workflow {
            visible.push(message);
        }
    }
    Ok(visible)
}

/// That the `left_out` oldest aren't given, if any.
fn without(left_out: usize) -> String {
    match left_out {
        0 => String::new(),
        1 => ", without the oldest, which is too much to give you".into(),
        n => format!(", without the {n} oldest, which are too much to give you"),
    }
}

/// The run whose reply `message` is, if it's one.
fn replied(conn: &Connection, message: &Message) -> Result<Option<Run>, StoreError> {
    let run = message.run_id.as_deref();
    let run = run.filter(|_| message.reply.is_some());
    Ok(run.map(|id| runs::get(conn, id)).transpose()?.flatten())
}

impl Said {
    fn of(intro: String, parts: &[Part<'_>], number: i64, left_out: usize) -> Self {
        let mut text = intro;
        if left_out > 0 {
            let _ = write!(
                text,
                "\nRead the omitted comments with {}.",
                hint(number, 1)
            );
        }
        for part in parts {
            text.push_str("\n\n");
            text.push_str(&part.text);
        }
        Self {
            text,
            sources: trust::of_messages(parts.iter().filter_map(|part| part.message)),
        }
    }
}

/// One thing said on a card, or a run that said nothing.
struct Part<'m> {
    text: String,
    message: Option<&'m Message>,
    /// It's given however much there is.
    stays: bool,
}

impl<'m> Part<'m> {
    /// `message`, the last reply of `run` if it's one's.
    fn said(
        run: Option<&Run>,
        message: &'m Message,
        most: usize,
        number: i64,
        secrets: &Redactor,
    ) -> Self {
        // Clear the whole message before taking a prefix: even a secret
        // crossing the cut must leave no part of itself behind.
        let text = secrets.redact(&message.text);
        let text = if message.author_kind == "you" {
            text.into_owned()
        } else {
            cut_comment(&text, most, number)
        };
        Self {
            text: match run {
                Some(run) => last_words(run, &text),
                None => written(&message.author, &message.author_kind, &text),
            },
            message: Some(message),
            stays: false,
        }
    }

    fn silent(run: &Run) -> Self {
        Self {
            text: format!(
                "Run #{} of the bot `{}` {}, and said nothing.",
                run.number,
                run.bot,
                run.status.as_str()
            ),
            message: None,
            stays: false,
        }
    }
}

/// Leave out the oldest `parts` until at most `most` characters are left,
/// but none that stays; how many that is.
fn leave_out(parts: &mut Vec<Part<'_>>, most: usize) -> usize {
    let all = parts.len();
    let chars = |part: &Part<'_>| part.text.chars().count();
    let mut taken: usize = parts.iter().filter(|part| part.stays).map(chars).sum();
    let mut from = all;
    for (at, part) in parts.iter().enumerate().rev() {
        if !part.stays {
            taken += chars(part);
        }
        if taken > most {
            break;
        }
        from = at;
    }
    let mut at = 0;
    parts.retain(|part| {
        at += 1;
        at > from || part.stays
    });
    all - parts.len()
}

/// How an earlier run ended, and what it said last.
fn last_words(run: &Run, text: &str) -> String {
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

/// A shortened comment always names a way back to the full conversation.
fn cut_comment(text: &str, most: usize, number: i64) -> String {
    let mut shown = cut(text, most);
    if text.chars().count() > most {
        let _ = write!(shown, " Read the rest with {}.", hint(number, 1));
    }
    shown
}

/// The first `most` characters of `text`, and that there were more.
pub fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{} […]", &text[..end]),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(text: &str, stays: bool) -> Part<'static> {
        Part {
            text: text.into(),
            message: None,
            stays,
        }
    }

    #[test]
    fn the_oldest_are_left_out_first_but_never_the_message_that_asks() {
        let kept = |parts: &[(&str, bool)], most| {
            let mut parts: Vec<_> = parts.iter().map(|(t, s)| part(t, *s)).collect();
            let left_out = leave_out(&mut parts, most);
            let texts: Vec<_> = parts.into_iter().map(|p| p.text).collect();
            (texts.join(" "), left_out)
        };
        let some = [("aaaa", false), ("bbb", false), ("cc", false)];
        assert_eq!(kept(&some, 9), ("aaaa bbb cc".into(), 0));
        assert_eq!(kept(&some, 8), ("bbb cc".into(), 1));
        assert_eq!(
            kept(&[("a", false), ("bbbb", false), ("c", false)], 3),
            ("c".into(), 2),
            "an older one isn't given in place of a newer"
        );
        assert_eq!(
            kept(&[("aaaa", true), ("bbb", false), ("cc", false)], 6),
            ("aaaa cc".into(), 1)
        );
        assert_eq!(kept(&[("aaaa", true), ("b", false)], 3), ("aaaa".into(), 1));
    }

    #[test]
    fn a_long_text_is_cut_between_characters() {
        assert_eq!(cut("äöü", 3), "äöü");
        assert_eq!(cut("äöü", 2), "äö […]");
    }
}
