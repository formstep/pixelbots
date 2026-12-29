//! Whether a sentence of a reply may be told, and how much of it.
//!
//! Its Markdown was read and its lines were joined, so a secret may stand in
//! it with marks or blanks between its letters, or go on after the part
//! that's known. [`Redactor::told`] decides what to tell then. Finding
//! secrets in a text as it's written is the parent module's.

use super::{
    MARK, MIN_LITERAL, Redactor, SHAPES, Shape, alnum, pem_spans, shape_spans, tells_of_key, token,
    token_or_dot,
};
use crate::text::is_blank;
use std::borrow::Cow;

/// The shortest word that's taken for more of a key hidden before it.
const LONG_PART: usize = 8;

impl Redactor {
    /// `sentence`, whose Markdown was read, as it may be told: a secret
    /// that's spelled out is hidden where it stands. One that marks or
    /// blanks still stand in isn't known by its place, so then [`MARK`] is
    /// all that's told, and struck words can't read as if they stood. So it
    /// is where more of a hidden key may follow it.
    ///
    /// `reply` is what the sentence is from, as it was written: the
    /// sentence may have its secrets hidden already, and only the reply
    /// says whether a key was among them.
    ///
    /// It takes time linear in both, for as many values as there are.
    pub fn told<'t>(&self, sentence: &'t str, reply: &str) -> Cow<'t, str> {
        let clear = self.redact(sentence);
        let had_key = holds_key(reply) || holds_key(sentence);
        if (had_key && more_may_follow(&clear)) || self.holds_marked_secret(&clear) {
            return Cow::Borrowed(MARK);
        }
        clear
    }

    /// Whether `text`, a sentence whose Markdown was read, holds a secret
    /// that [`Self::redact`] may not know, as marks or blanks stand in it:
    /// `tok-**4f9a**`, or one over two lines. There's no saying which
    /// letters are the secret's, so all of the sentence is to be hidden.
    ///
    /// Known values are compared without marks and blanks on both sides, as
    /// a mark may be a letter of theirs. A found value with few letters left
    /// isn't: a bot that wrote `e*******` in a `.env` file would hide each
    /// sentence with an `e`. A key is known by its underscore, so for its
    /// shape those stay, or only the pairs that make words bold go.
    fn holds_marked_secret(&self, text: &str) -> bool {
        let tight = |s: &str| s.replace(|c| is_mark(c) || is_blank(c), "");
        let told = tight(text);
        let kept = self.kept.iter().map(|value| tight(value));
        let kept = kept.filter(|value| !value.is_empty());
        let found = self.found.iter().map(|value| tight(value));
        let found = found.filter(|value| value.chars().count() >= MIN_LITERAL);
        if kept.chain(found).any(|value| told.contains(&value)) {
            return true;
        }
        let bare = text.replace(|c| c != '_' && is_mark(c), "");
        let unbold = bare.replace("__", "");
        let holds = |text: &str| self.holds_secret(text) || holds_split_key(text);
        self.holds_secret(text) || holds(&bare) || holds(&unbold)
    }
}

/// What marks words up in Markdown, or keeps a mark as it's written.
fn is_mark(c: char) -> bool {
    matches!(c, '*' | '_' | '~' | '`' | '\\')
}

/// Whether `text` holds a key by its shape, whatever values are known.
fn holds_key(text: &str) -> bool {
    !shape_spans(text).is_empty() || !pem_spans(text).is_empty()
}

/// Whether a word that could be more of a key stands after the first
/// [`MARK`] of `clear`, a sentence that had a key in it: of one over many
/// lines, only the first may be long enough to be known. A commit's hash
/// can't be told from it.
fn more_may_follow(clear: &str) -> bool {
    let Some((_, after)) = clear.split_once(MARK) else {
        return false;
    };
    after
        .replace(|c| c != '_' && is_mark(c), "")
        .split(|c| !token_or_dot(c))
        .any(|word| word.len() >= LONG_PART && !reads_as_words(word))
}

/// Whether `word` is made of ordinary words, names and numbers: each of its
/// parts in lowercase, with a capital first, all capitals or all digits, as
/// in `Token-Based` and `2026-12-29`. A key's letters are mixed.
fn reads_as_words(word: &str) -> bool {
    word.split(|c| !alnum(c)).all(|part| {
        let all = |is: fn(&u8) -> bool| part.bytes().all(|b| is(&b));
        let tail_is_lower = part.bytes().skip(1).all(|b| b.is_ascii_lowercase());
        all(u8::is_ascii_digit)
            || all(u8::is_ascii_uppercase)
            || (all(u8::is_ascii_alphabetic) && tail_is_lower)
    })
}

/// Whether a key-shaped token is split over words of `text`: over two side
/// by side, whatever they look like, or over as many as look like parts of
/// it.
fn holds_split_key(text: &str) -> bool {
    let words: Vec<&str> = text.split(is_blank).filter(|w| !w.is_empty()).collect();
    let in_two = |pair: &[&str]| !shape_spans(&pair.concat()).is_empty();
    let from = |at: usize| {
        SHAPES
            .iter()
            .any(|s| goes_on(s, words[at], &words[at + 1..]))
    };
    words.windows(2).any(in_two) || (0..words.len()).any(from)
}

/// Whether a token of shape `s` that `first` ends in goes on over `rest`,
/// each word a part of it, until it's long enough to be one. Each part has
/// a letter or more, so no more than `s.min_body` of them are read.
///
/// `Bearer` is a word to read too, and a title may go on after it in
/// capitals: there, one of the parts has to be none of [`reads_as_words`].
fn goes_on(s: &Shape, first: &str, rest: &[&str]) -> bool {
    let Some(mut body) = open_body(s, first) else {
        return false;
    };
    let mut may_be_token = !s.prefix.ends_with(' ');
    for word in rest {
        let after = word.trim_start_matches(s.body);
        let part = &word[..word.len() - after.len()];
        if !tells_of_key(part) {
            return false;
        }
        body += part.len();
        may_be_token |= !reads_as_words(part);
        if body >= s.min_body || !after.is_empty() {
            return body >= s.min_body && may_be_token;
        }
    }
    false
}

/// How long the body is of the token of shape `s` that `word` ends in,
/// before its end maybe; `None` if there's none.
fn open_body(s: &Shape, word: &str) -> Option<usize> {
    // A blank it ends with is where the word does.
    let prefix = s.prefix.trim_end();
    let ends_word = prefix.len() < s.prefix.len();
    word.match_indices(prefix).find_map(|(at, _)| {
        let body = &word[at + prefix.len()..];
        let is_open = !word[..at].ends_with(token)
            && body.chars().all(s.body)
            && (body.is_empty() || !ends_word);
        is_open.then_some(body.len())
    })
}

#[cfg(test)]
mod tests;
