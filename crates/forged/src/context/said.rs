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
    let mut told = Vec::new();
    messages::visit_card(conn, number, within, |message, reply| {
        told.push((message, reply));
        Ok(())
    })?;
    let of_step = |run: &Run| within.is_some() && run.workflow_run.as_deref() == within;
    let spoke: HashSet<_> = told.iter().filter(|(m, _)| m.reply.is_some())
        .filter_map(|(m, _)| m.run_id.as_deref()).collect();
    let mut silent = runs::of_card(conn, number)?;
    silent.retain(|run| run.status.is_terminal() && !of_step(run) && !spoke.contains(run.id.as_str()));
    let mut silent = silent.iter().peekable();
    let own = told
        .iter()
        .rev()
        .find(|(message, _)| message.author_kind == "bot" && message.author == bot)
        .map(|(message, _)| message.id.as_str());
    let intro = "What was said on the card, oldest first";
    let envelope = prefix(intro, told.len() + silent.len(), number).chars().count();
    let mut parts = Vec::new();
    for (message, reply) in &told {
        let before = |run: &&Run| run.finished_at_ms <= Some(message.ts_ms);
        while let Some(run) = silent.next_if(before) {
            parts.push(Part::silent(run));
        }
        parts.push(Part::said(
            reply.as_ref(), message, own, asked, envelope, number, secrets,
        ));
    }
    parts.extend(silent.map(Part::silent));
    Ok(Said::bounded(intro, parts, number))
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
    messages::visit_card_since(conn, number, &format!("run:{}", run.number), |message, reply| {
        since.push((message, reply));
        Ok(())
    })?;
    let own = since.iter().rev()
        .find(|(m, _)| m.author_kind == "bot" && m.author == run.bot)
        .map(|(m, _)| m.id.as_str());
    let intro = "From Forge: bots said this on the card since, oldest first";
    let envelope = prefix(intro, since.len(), number).chars().count();
    let parts = since.iter().map(|(message, reply)| {
        Part::said(reply.as_ref(), message, own, None, envelope, number, secrets)
    }).collect();
    Ok(Said::bounded(intro, parts, number))
}

/// That the `left_out` oldest aren't given, if any.
fn without(left_out: usize) -> String {
    match left_out {
        0 => String::new(),
        1 => ", without the oldest, which is too much to give you".into(),
        n => format!(", without the {n} oldest, which are too much to give you"),
    }
}

/// The envelope too is charged to the ordinary budget, never outside it.
fn prefix(intro: &str, left_out: usize, number: i64) -> String {
    let mut text = format!("{intro}{}:", without(left_out));
    if left_out > 0 {
        let _ = write!(text, "\nRead the omitted comments with {}.", hint(number, 1));
    }
    text
}

impl Said {
    /// Both initial and queued history use the same post-redaction budget.
    /// Reserve the latest own report's rendered size, including its separator;
    /// charge everything else (heading, notices and separators too) to MOST.
    fn bounded(intro: &str, mut parts: Vec<Part<'_>>, number: i64) -> Self {
        if parts.is_empty() {
            return Self::default();
        }
        let reserved: usize = parts.iter().filter(|p| p.reserved).map(Part::chars).sum();
        // This envelope is at least as large as any final omission notice.
        let envelope = prefix(intro, parts.len(), number).chars().count();
        let left_out = leave_out(&mut parts, MOST + reserved - envelope);
        let mut text = prefix(intro, left_out, number);
        for part in &parts {
            text.push_str("\n\n");
            text.push_str(&part.text);
        }
        debug_assert!(text.chars().count() <= MOST + reserved);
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
    /// It stays, but only within its post-redaction bound.
    stays: bool,
    reserved: bool,
}

impl<'m> Part<'m> {
    /// `message`, the last reply of `run` if it's one's.
    fn said(
        run: Option<&CardReply>,
        message: &'m Message,
        own: Option<&str>,
        asked: Option<&str>,
        envelope: usize,
        number: i64,
        secrets: &Redactor,
    ) -> Self {
        let reserved = own == Some(message.id.as_str());
        let asking = asked == Some(message.id.as_str());
        let wrap = |text: &str| {
            let rendered = match run {
                Some(run) => last_words(run, text),
                None => written(&message.author, &message.author_kind, text),
            };
            secrets.redact(&rendered).into_owned()
        };
        let most = if reserved { OWN_CHARS } else if message.author_kind == "you" { MOST } else { BOT_CHARS };
        // A pinned starting message must fit beside the envelope, attribution,
        // separator and recovery notice, even when redaction expands it.
        let most = if asking && !reserved {
            let notice = format!(" […] Read the rest with {}.", hint(number, 1));
            most.min(MOST.saturating_sub(envelope + 2 + wrap("").chars().count() + notice.chars().count()))
        } else { most };
        // Clear the whole message before taking a prefix: even a secret
        // crossing the cut must leave no part of itself behind.
        let text = secrets.redact(&message.text);
        Self {
            text: wrap(&cut_comment(&text, most, number)),
            message: Some(message),
            stays: reserved || asking,
            reserved,
        }
    }

    fn chars(&self) -> usize {
        self.text.chars().count() + 2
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
            reserved: false,
        }
    }
}

/// Leave out the oldest `parts` until at most `most` characters are left,
/// but none that stays; how many that is.
fn leave_out(parts: &mut Vec<Part<'_>>, most: usize) -> usize {
    let all = parts.len();
    let chars = Part::chars;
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
            reserved: false,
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
        assert_eq!(kept(&some, 15), ("aaaa bbb cc".into(), 0));
        assert_eq!(kept(&some, 14), ("bbb cc".into(), 1));
        assert_eq!(kept(&some, 8), ("cc".into(), 2), "separators count too");
        assert_eq!(
            kept(&[("a", false), ("bbbb", false), ("c", false)], 7),
            ("c".into(), 2),
            "an older one isn't given in place of a newer"
        );
        assert_eq!(
            kept(&[("aaaa", true), ("bbb", false), ("cc", false)], 10),
            ("aaaa cc".into(), 1)
        );
        assert_eq!(kept(&[("aaaa", true), ("b", false)], 3), ("aaaa".into(), 1));
    }

    #[test]
    fn headings_notices_and_every_separator_share_the_rendered_budget() {
        for intro in ["What was said on the card, oldest first", "From Forge: bots said this on the card since, oldest first"] {
            let mut parts: Vec<_> = (0..40_000).map(|_| part("界", false)).collect();
            let mut own = part(&"ä".repeat(100_000), true);
            own.reserved = true;
            parts.insert(0, own);
            let shown = Said::bounded(intro, parts, 1);
            assert!(shown.text.chars().count() <= MOST + 100_002);
            assert_eq!(shown.text.matches('ä').count(), 100_000);
            assert!(shown.text.contains("Read the omitted comments with"));
            assert!(shown.text.ends_with('界'));
        }
    }

    #[test]
    fn a_long_text_is_cut_between_characters() {
        assert_eq!(cut("äöü", 3), "äöü");
        assert_eq!(cut("äöü", 2), "äö […]");
    }
}
