//! Redaction of secrets from text a bot or a person will see (spec §16.2).
//!
//! Command output and tool results pass through a [`Redactor`] before they
//! reach the model, the chat or the log. It removes two kinds of secrets:
//! values Forge knows (Keychain entries, `.env` values), matched literally,
//! and tokens in well-known key formats (`xai-…`, `ghp_…`, `AKIA…`, private
//! key blocks), matched by shape. This module only transforms text; finding
//! the known values is the daemon's job.

use crate::text::is_blank;
use std::borrow::Cow;
use std::ops::Range;

/// What a removed secret is replaced with.
pub const MARK: &str = "[redacted]";

/// Known values shorter than this are not redacted: they would match too
/// much ordinary text to be useful (`true`, `3000`, `dev`).
pub const MIN_LITERAL: usize = 8;

/// A token format: a prefix, the characters its body may contain and the
/// shortest body that counts.
struct Shape {
    prefix: &'static str,
    body: fn(char) -> bool,
    min_body: usize,
}

fn alnum(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

fn token(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

fn upper_alnum(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit()
}

/// Key formats of the services Forge and its bots commonly touch.
const SHAPES: &[Shape] = &[
    Shape {
        prefix: "xai-",
        body: alnum,
        min_body: 20,
    },
    Shape {
        prefix: "sk-",
        body: token,
        min_body: 20,
    },
    Shape {
        prefix: "ghp_",
        body: alnum,
        min_body: 30,
    },
    Shape {
        prefix: "gho_",
        body: alnum,
        min_body: 30,
    },
    Shape {
        prefix: "ghu_",
        body: alnum,
        min_body: 30,
    },
    Shape {
        prefix: "ghs_",
        body: alnum,
        min_body: 30,
    },
    Shape {
        prefix: "ghr_",
        body: alnum,
        min_body: 30,
    },
    Shape {
        prefix: "github_pat_",
        body: token,
        min_body: 40,
    },
    Shape {
        prefix: "glpat-",
        body: token,
        min_body: 20,
    },
    Shape {
        prefix: "AKIA",
        body: upper_alnum,
        min_body: 16,
    },
    Shape {
        prefix: "ASIA",
        body: upper_alnum,
        min_body: 16,
    },
    Shape {
        prefix: "xoxb-",
        body: token,
        min_body: 10,
    },
    Shape {
        prefix: "xoxp-",
        body: token,
        min_body: 10,
    },
    Shape {
        prefix: "xoxa-",
        body: token,
        min_body: 10,
    },
    Shape {
        prefix: "xoxr-",
        body: token,
        min_body: 10,
    },
    Shape {
        prefix: "xoxs-",
        body: token,
        min_body: 10,
    },
    Shape {
        prefix: "sntrys_",
        body: token,
        min_body: 20,
    },
    Shape {
        prefix: "AIza",
        body: token,
        min_body: 30,
    },
    Shape {
        prefix: "Bearer ",
        body: token_or_dot,
        min_body: 16,
    },
];

fn token_or_dot(c: char) -> bool {
    token(c) || c == '.' || c == '=' || c == '+' || c == '/'
}

const PEM_BEGIN: &str = "-----BEGIN ";
const PEM_END: &str = "-----END ";
/// The shortest word that's surely a key's: they have 64 letters or more a
/// line, all but the last.
const LONG_WORD: usize = 16;
/// The shortest word that's taken for more of a key hidden before it.
const LONG_PART: usize = 8;
/// The headers an encrypted key has above its text.
const PEM_HEADERS: [&str; 2] = ["Proc-Type: ", "DEK-Info: "];

/// Removes secrets from text. Build one per run from the values Forge knows.
#[derive(Debug, Clone, Default)]
pub struct Redactor {
    /// Every value, longest first.
    literals: Vec<String>,
    /// Those of them Forge keeps itself, which no bot can choose.
    kept: Vec<String>,
    /// Those found in a project's files, which a bot may write.
    found: Vec<String>,
}

impl Redactor {
    /// Removes `kept`, the values Forge keeps or was started with, and
    /// key-shaped tokens.
    pub fn new(kept: impl IntoIterator<Item = String>) -> Self {
        let kept = longest_first(kept.into_iter().collect());
        Self {
            literals: kept.clone(),
            kept,
            found: Vec::new(),
        }
    }

    /// Removes `found` too: values from a project's files, which a bot may
    /// write. They hide no [`Self::name`].
    #[must_use]
    pub fn and_found(mut self, found: impl IntoIterator<Item = String>) -> Self {
        self.found.extend(found);
        self.found = longest_first(self.found);
        self.literals = longest_first(self.kept.iter().chain(&self.found).cloned().collect());
        self
    }

    /// Whether `text` holds a known value or a key-shaped token: what
    /// [`Self::redact`] would remove.
    pub fn holds_secret(&self, text: &str) -> bool {
        matches!(self.redact(text), Cow::Owned(_))
    }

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

    /// The text with every known value and key-shaped token replaced by
    /// [`MARK`]. Borrows when nothing was found. No line end is lost, so a
    /// line keeps its number.
    ///
    /// What's hidden is found in `text` as it is, and places that overlap
    /// are hidden as one. A found value's place is hidden only where hiding
    /// it tells nothing of a secret's: it misses every place of a kept
    /// value, key or key-shaped token, or covers each it touches whole. A
    /// bot that wrote `.env` values made of what stands before a secret and
    /// a guess at its first letter would otherwise see, from what's hidden,
    /// which guess was right, and the rest of the secret a letter at a time.
    pub fn redact<'t>(&self, text: &'t str) -> Cow<'t, str> {
        let kept = self.kept_places(text);
        let found = self.found.iter().flat_map(|value| places(text, value));
        let found: Vec<_> = found.filter(|place| tells_nothing(place, &kept)).collect();
        if found.is_empty() {
            return hidden(text, &kept);
        }
        hidden(text, &joined(kept.into_iter().chain(found).collect()))
    }

    /// Where `text` holds a kept value, a key or a key-shaped token: sorted,
    /// those that overlap joined.
    fn kept_places(&self, text: &str) -> Vec<Range<usize>> {
        let mut kept: Vec<_> = self.kept.iter().flat_map(|v| places(text, v)).collect();
        kept.extend(pem_spans(text));
        kept.extend(shape_spans(text));
        joined(kept)
    }

    /// The name of what a call acts on, such as a file or a tool, without
    /// the secrets Forge keeps and without key-shaped tokens. What a project's
    /// files hold hides nothing here: a bot may write them, and would choose
    /// what you don't see. A token hides no more than its part of a path.
    pub fn name<'t>(&self, name: &'t str) -> Cow<'t, str> {
        let kept = replaced(name, &self.kept);
        let parts: Vec<Cow<'_, str>> = kept.split('/').map(shapeless).collect();
        if parts.iter().all(|part| matches!(part, Cow::Borrowed(_))) {
            return kept;
        }
        Cow::Owned(parts.join("/"))
    }

    /// Where a known value runs over `tokens`, a shell line's words and
    /// signs in the order they're written: each place a range of them.
    /// Both are read without whitespace or the letters of a sign (`;`, `|`,
    /// `&`, `<`, `>`), which a quoted value may hold and the parser splits a
    /// line at: `abc;def12345` written so is found in `abc`, `;` and
    /// `def12345`, and a passphrase `s3cret word99` in `s3cret ; word99`. A
    /// sign read as nothing is in a place only if it's within it.
    pub fn across(&self, tokens: &[&str]) -> Vec<Across> {
        let mut joined = String::new();
        // Where each token is in `joined`.
        let spans: Vec<Range<usize>> = tokens
            .iter()
            .map(|token| {
                let start = joined.len();
                joined.extend(token.chars().filter(|c| !unsigned(*c)));
                start..joined.len()
            })
            .collect();
        let mut found = Vec::new();
        for literal in &self.literals {
            // A sign it ends with may be the one the line has there.
            let ends = literal.trim();
            let signed = |c: Option<char>| c.filter(|c| unsigned(*c));
            let (opens, closes) = (signed(ends.chars().next()), signed(ends.chars().last()));
            let tight: String = literal.chars().filter(|c| !unsigned(*c)).collect();
            if tight.is_empty() {
                continue;
            }
            let kept = self.kept.contains(literal);
            // Each place it starts, those that overlap too: in
            // `abcdefgh;abcdefgh` a match may start inside another.
            for at in starts(joined.as_bytes(), tight.as_bytes()) {
                let end = at + tight.len();
                let mut first =
                    spans.partition_point(|t| t.end <= at && !(t.is_empty() && t.start > at));
                let mut last = spans.partition_point(|t| t.start < end);
                let sign = |i: usize, at: usize, c: Option<char>| {
                    let t = &spans[i];
                    t.is_empty() && t.start == at && c.is_some_and(|c| tokens[i].contains(c))
                };
                if first > 0 && sign(first - 1, at, opens) {
                    first -= 1;
                }
                if last < spans.len() && sign(last, end, closes) {
                    last += 1;
                }
                found.push(Across {
                    tokens: first..last,
                    whole_first: spans.get(first).is_some_and(|t| t.start == at),
                    kept,
                });
            }
        }
        found
    }

    /// Each of `words` without secrets, so that what's hidden in one hides
    /// nothing of the next; a word with none is borrowed. A secret that
    /// runs on over several of them, like a passphrase nobody quoted, hides
    /// each of those whole.
    pub fn words<'w>(&self, words: &'w [String]) -> Vec<Cow<'w, str>> {
        let mut clear: Vec<Cow<'w, str>> = words.iter().map(|w| self.redact(w)).collect();
        let line = words.join(" ");
        let kept = self.kept_places(&line);
        // Unquoted, a value's words are apart whatever was between them.
        let apart = |value: &String| {
            let apart: Vec<&str> = value.split_whitespace().collect();
            let spelled = (apart.len() > 1).then(|| [value.clone(), apart.join(" ")]);
            spelled
                .into_iter()
                .flatten()
                .flat_map(|spelled| places(&line, &spelled))
        };
        let found = self.found.iter().flat_map(apart);
        let found = found.filter(|place| tells_nothing(place, &kept));
        let mut spans: Vec<_> = self.kept.iter().flat_map(apart).chain(found).collect();
        spans.extend(pem_spans(&line));
        spans.extend(shape_spans(&line));
        if spans.is_empty() {
            return clear;
        }
        // Where each word is in the line.
        let mut at = 0;
        let places: Vec<Range<usize>> = words
            .iter()
            .map(|w| {
                let place = at..at + w.len();
                at = place.end + 1;
                place
            })
            .collect();
        for span in spans {
            let first = places.partition_point(|p| p.end <= span.start);
            let end = places.partition_point(|p| p.start < span.end);
            // In one word, it's hidden already if it's a secret by itself.
            let hidden = end == first + 1 && matches!(clear[first], Cow::Owned(_));
            if !hidden {
                clear[first..end].fill(Cow::Owned(MARK.into()));
            }
        }
        clear
    }
}

/// Where a value runs over a line's tokens ([`Redactor::across`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Across {
    /// The tokens it's in, a part of the first and the last maybe.
    pub tokens: Range<usize>,
    /// Whether it starts where its first token does.
    pub whole_first: bool,
    /// Whether it's a value Forge keeps, which no bot can choose.
    pub kept: bool,
}

/// Each place `needle` starts in `hay`, overlapping ones too, in time
/// linear in both (Knuth–Morris–Pratt): a line and a value may be long.
fn starts(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    // For each length matched, the longest of it that's also its start.
    let mut back = vec![0; needle.len()];
    let mut k = 0;
    for i in 1..needle.len() {
        while k > 0 && needle[i] != needle[k] {
            k = back[k - 1];
        }
        if needle[i] == needle[k] {
            k += 1;
        }
        back[i] = k;
    }
    let mut found = Vec::new();
    let mut k = 0;
    for (i, &byte) in hay.iter().enumerate() {
        while k > 0 && byte != needle[k] {
            k = back[k - 1];
        }
        if byte == needle[k] {
            k += 1;
        }
        if k == needle.len() {
            found.push(i + 1 - k);
            k = back[k - 1];
        }
    }
    found
}

/// What marks words up in Markdown, or keeps a mark as it's written.
fn is_mark(c: char) -> bool {
    matches!(c, '*' | '_' | '~' | '`' | '\\')
}

/// What [`Redactor::across`] reads a line and a value without.
fn unsigned(c: char) -> bool {
    c.is_whitespace() || matches!(c, ';' | '|' | '&' | '<' | '>')
}

/// The values long enough to look for, each once, the longest first.
fn longest_first(values: Vec<String>) -> Vec<String> {
    let mut values: Vec<String> = values
        .into_iter()
        .map(|v| v.trim().to_string())
        .filter(|v| v.chars().count() >= MIN_LITERAL)
        .collect();
    values.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
    values.dedup();
    values
}

/// `text` with each of `literals` replaced by [`MARK`], each found in
/// `text` as it is.
fn replaced<'t>(text: &'t str, literals: &[String]) -> Cow<'t, str> {
    let spans = literals.iter().flat_map(|literal| places(text, literal));
    hidden(text, &joined(spans.collect()))
}

/// `spans` sorted, and those that overlap joined into one; those side by
/// side stay two.
fn joined(mut spans: Vec<Range<usize>>) -> Vec<Range<usize>> {
    spans.sort_by_key(|span| (span.start, span.end));
    let mut out: Vec<Range<usize>> = Vec::with_capacity(spans.len());
    for span in spans {
        match out.last_mut() {
            Some(last) if span.start < last.end => last.end = last.end.max(span.end),
            _ => out.push(span),
        }
    }
    out
}

/// Whether hiding a found value's `place` tells nothing of `kept`'s
/// (sorted and joined): it misses each, or covers each it touches whole.
fn tells_nothing(place: &Range<usize>, kept: &[Range<usize>]) -> bool {
    let first = kept.partition_point(|k| k.end <= place.start);
    kept[first..]
        .iter()
        .take_while(|k| k.start < place.end)
        .all(|k| place.start <= k.start && k.end <= place.end)
}

/// `text` with each of `spans` (sorted, none overlapping) replaced by
/// [`MARK`]s, line ends kept; borrowed when there are none.
fn hidden<'t>(text: &'t str, spans: &[Range<usize>]) -> Cow<'t, str> {
    if spans.is_empty() {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for span in spans {
        out.push_str(&text[copied..span.start]);
        out.push_str(&marks(&text[span.clone()]));
        copied = span.end;
    }
    out.push_str(&text[copied..]);
    Cow::Owned(out)
}

/// Where `literal` is in `text`, places that overlap (`abab` twice in
/// `ababab`) joined into one.
fn places(text: &str, literal: &str) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut from = 0;
    while let Some(at) = text.get(from..).and_then(|rest| rest.find(literal)) {
        let start = from + at;
        let end = start + literal.len();
        match found.last_mut() {
            Some(last) if start < last.end => last.end = end,
            _ => found.push(start..end),
        }
        // The next place may start inside this one.
        from = start + text[start..].chars().next().map_or(1, char::len_utf8);
    }
    found
}

/// `text` with each key-shaped token replaced by [`MARK`].
fn shapeless(text: &str) -> Cow<'_, str> {
    let mut out = Cow::Borrowed(text);
    for spans in [pem_spans, shape_spans] {
        if let Some(clear) = without(&out, &spans(&out)) {
            out = Cow::Owned(clear);
        }
    }
    out
}

/// `text` with [`MARK`] in place of each of `spans`, which are in order;
/// `None` if there are none.
fn without(text: &str, spans: &[Range<usize>]) -> Option<String> {
    let last = spans.last()?;
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for span in spans {
        out.push_str(&text[copied..span.start]);
        out.push_str(MARK);
        copied = span.end;
    }
    out.push_str(&text[last.end..]);
    Some(out)
}

/// A mark for each line of `value`, with its line ends.
fn marks(value: &str) -> String {
    let mut out = String::new();
    let mut in_line = false;
    for c in value.chars() {
        if matches!(c, '\n' | '\r') {
            out.push(c);
            in_line = false;
        } else if !in_line {
            out.push_str(MARK);
            in_line = true;
        }
    }
    out
}

/// Private key blocks: their BEGIN and END lines and each word of the key.
///
/// Only what can be a key's text goes. A block ends at the first word that
/// can't be one, so a BEGIN line with no END hides nothing written after
/// it: what you're asked to OK is shown through this. Of a block that ends
/// so, short words stay: a key's are long but for its last, and these may
/// be words to read.
fn pem_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    // Where the line it's on starts, looked for no further back than `seen`:
    // a text may be all BEGINs, on one line.
    let (mut at, mut line, mut seen) = (0, 0, 0);
    while let Some(found) = text[at..].find(PEM_BEGIN) {
        let begin = at + found;
        line = text[seen..begin].rfind('\n').map_or(line, |n| seen + n + 1);
        seen = begin;
        let Some(len) = pem_line(&text[begin..], PEM_BEGIN) else {
            at = begin + PEM_BEGIN.len();
            continue;
        };
        spans.push(begin..begin + len);
        at = begin + len;
        // What a diff or a search puts before each line of a file.
        let before = &text[line..begin];
        let (words, whole) = key_words(text, at, before);
        for word in words {
            if whole || word.len() >= LONG_WORD {
                at = word.end;
                spans.push(word);
            }
        }
    }
    spans
}

/// The words of a key in `text` from `at` on, the END line last, and
/// whether the key goes on to that line or the text's end; `before` is
/// what stood before the block on its first line.
fn key_words(text: &str, mut at: usize, before: &str) -> (Vec<Range<usize>>, bool) {
    let mut words = Vec::new();
    loop {
        let start = at + between_words(&text[at..], before);
        if start == text.len() {
            return (words, true);
        }
        if let Some(len) = pem_line(&text[start..], PEM_END) {
            words.push(start..start + len);
            return (words, true);
        }
        let Some(len) = key_word(&text[start..]) else {
            return (words, false);
        };
        at = start + len;
        words.push(start..at);
    }
}

/// The length of the line `-----BEGIN … PRIVATE KEY-----` (or `END`, by
/// `start`) at the start of `at`, if one is there.
fn pem_line(at: &str, start: &str) -> Option<usize> {
    let of = at.strip_prefix(start)?;
    let kind = |b: &u8| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b' ';
    let (kind, rest) = of.split_at(of.bytes().take_while(kind).count());
    let is_key = kind.ends_with("PRIVATE KEY") && rest.starts_with("-----");
    is_key.then_some(start.len() + kind.len() + "-----".len())
}

/// How much of the start of `at` may stand between two words of a key:
/// blanks, line ends (also written `\n`), and at the start of a line what
/// stood `before` the block on its first.
fn between_words(at: &str, before: &str) -> usize {
    let mut len = 0;
    loop {
        let rest = &at[len..];
        len += if let Some(line) = rest.strip_prefix('\n') {
            1 + same_start(line, before).unwrap_or(0)
        } else if rest.starts_with("\\n") || rest.starts_with("\\r") {
            2
        } else {
            match rest.chars().next() {
                Some(c) if c.is_whitespace() => c.len_utf8(),
                _ => return len,
            }
        };
    }
}

/// The length of `before` at the start of `line`, its numbers being any
/// numbers (`src/key.pem:12:`), if it's there.
fn same_start(line: &str, before: &str) -> Option<usize> {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let (mut at, mut left) = (0, before);
    while let Some(c) = left.chars().next() {
        let (here, there) = (digits(&line[at..]), digits(left));
        if here > 0 && there > 0 {
            at += here;
            left = &left[there..];
        } else if line[at..].starts_with(c) {
            at += c.len_utf8();
            left = &left[c.len_utf8()..];
        } else {
            return None;
        }
    }
    Some(at)
}

/// The length of the word of a key at the start of `at`, if one is there:
/// base64, a header, or a part that's redacted already. Base64 has capitals
/// or digits in it; a word without any is more likely one to read.
fn key_word(at: &str) -> Option<usize> {
    if at.starts_with(MARK) {
        return Some(MARK.len());
    }
    if let Some(name) = PEM_HEADERS.iter().find(|h| at.starts_with(**h)) {
        let value = |c: &char| c.is_ascii_alphanumeric() || matches!(c, ',' | '-');
        return Some(name.len() + at[name.len()..].chars().take_while(value).count());
    }
    let base64 = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/');
    let word = at.bytes().take_while(base64).count();
    let padding = at[word..].bytes().take_while(|b| *b == b'=').count();
    tells_of_key(&at[..word]).then_some(word + padding)
}

/// Whether `word` has a capital or a digit, as a part of a key has; one
/// without any is more likely a word to read.
fn tells_of_key(word: &str) -> bool {
    word.contains(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// Tokens in a known format. A token starts at a word boundary.
fn shape_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < text.len() {
        let boundary = i == 0 || !token(char::from(bytes[i - 1]));
        if boundary && text.is_char_boundary(i) {
            let at = &text[i..];
            if let Some(len) = SHAPES.iter().find_map(|s| shaped_len(s, at)) {
                spans.push(i..i + len);
                i += len;
                continue;
            }
        }
        i += 1;
    }
    spans
}

/// The length of the token of shape `s` at the start of `at`, if one is there.
fn shaped_len(s: &Shape, at: &str) -> Option<usize> {
    let body = at.strip_prefix(s.prefix)?;
    let body_len: usize = body
        .chars()
        .take_while(|c| (s.body)(*c))
        .map(char::len_utf8)
        .sum();
    (body.get(..body_len)?.chars().count() >= s.min_body).then_some(s.prefix.len() + body_len)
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
        .split(|c| !token(c))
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
