//! A command line as you're shown it: without secrets (spec §16.2), and
//! with nothing hidden but them.
//!
//! A secret within a word is hidden in it, and one over several words of a
//! command hides those words ([`clear_words`]). One that runs across what's
//! always shown, an operator, a redirect's sign, its file or a program's
//! name, can't be shown without telling a part of it: such a line isn't run
//! ([`Shown::crosses`]), and all a secret covers in it is hidden, programs
//! too. [`CommandLine::shown_all`] reads the line once for all it shows.

use super::{CommandLine, Op, Piece, RedirectKind, program_at, quote, sets_variable};
use crate::redact::{Across, MARK, Redactor};
use std::borrow::Cow;
use std::collections::BTreeSet;

/// A word without its secrets, as [`quote`] writes it. The mark of a secret
/// needs no quotes; the same letters written by a bot have them.
fn quote_clear(clear: Cow<'_, str>) -> String {
    match clear {
        Cow::Borrowed(word) => quote(word),
        Cow::Owned(word) => {
            let around = word.replace(MARK, "");
            if quote(&around) == around || around.is_empty() {
                word
            } else {
                format!("'{}'", word.replace('\'', r"'\''"))
            }
        }
    }
}

/// The words of a command, each without `secrets`; one with none is
/// borrowed.
///
/// What would run, the program and `env` before it, is never hidden, nor a
/// part of what hides a word after it: a value in a project's `.env` may be
/// a program's name, or be made to be one. A secret that starts before the
/// program and goes on into it would be told by it, so such a command isn't
/// run ([`hides_program`]), and none of it is shown.
pub fn clear_words<'w>(words: &'w [String], secrets: &Redactor) -> Vec<Cow<'w, str>> {
    let Some(first) = words.first() else {
        return Vec::new();
    };
    if sets_variable(first) || hides_program(words, secrets) {
        // No program's name to show: such a command isn't run.
        return secrets.words(words);
    }
    let at = program_at(words);
    let mut clear = vec![Cow::Borrowed(first.as_str())];
    if at > 0 {
        clear.extend(secrets.words(&words[1..at]));
        clear.push(Cow::Borrowed(words[at].as_str()));
    }
    clear.extend(secrets.words(&words[at + 1..]));
    clear
}

/// Whether a secret starts before a command's program and goes on into it.
///
/// The program's name is always shown, so it would tell a part of it:
/// `env PASS=correct horse battery ./login` runs `horse`.
pub fn hides_program(words: &[String], secrets: &Redactor) -> bool {
    let at = program_at(words);
    let within = |clear: &[Cow<'_, str>]| matches!(clear.first(), Some(Cow::Owned(_)));
    at > 0 && within(&secrets.words(words)[at..]) && !within(&secrets.words(&words[at..]))
}

/// A command as it's shown by itself: each word of it as [`clear_words`]
/// has it.
pub fn shown_words(argv: &[String], secrets: &Redactor) -> String {
    let words = clear_words(argv, secrets).into_iter().map(quote_clear);
    words.collect::<Vec<_>>().join(" ")
}

/// A line as it's shown, read once.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shown {
    /// The whole line: its commands, operators and redirects.
    pub line: String,
    /// The words of each command, joined by spaces.
    pub commands: Vec<String>,
    /// Whether each word of each command is hidden, in all or a part.
    pub hidden: Vec<Vec<bool>>,
    /// The file of each redirect of each command.
    pub files: Vec<Vec<String>>,
    /// Whether a secret runs across what's always shown: the line isn't
    /// run, and nothing of it may be kept as a rule.
    pub crosses: bool,
}

/// A place in a line a secret can be read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    /// A word of a command: (command, word).
    Word(usize, usize),
    /// The file of a redirect: (command, redirect).
    File(usize, usize),
    /// An operator, or a redirect's sign.
    Sign,
}

/// What secrets cover of a line that runs over more than one place.
#[derive(Debug, Default)]
struct Covered {
    hidden: BTreeSet<Place>,
    crosses: bool,
}

/// How many signs, files and always-shown words there are before each
/// place of a line, so a match over any of them is judged at once.
struct Counts {
    signs: Vec<usize>,
    files: Vec<usize>,
    always: Vec<usize>,
    /// Whether each place is a word always shown.
    each: Vec<bool>,
}

impl Counts {
    fn of(places: &[Place], always: impl Fn(usize, usize) -> bool) -> Self {
        let mut counts = Self {
            signs: vec![0],
            files: vec![0],
            always: vec![0],
            each: Vec::with_capacity(places.len()),
        };
        let add = |v: &mut Vec<usize>, yes: bool| v.push(v[v.len() - 1] + usize::from(yes));
        for place in places {
            let is = match *place {
                Place::Word(i, w) => always(i, w),
                _ => false,
            };
            add(&mut counts.signs, *place == Place::Sign);
            add(&mut counts.files, matches!(place, Place::File(..)));
            add(&mut counts.always, is);
            counts.each.push(is);
        }
        counts
    }

    /// How a secret `found` over `places` is shown: `None` if it's left to
    /// [`clear_words`], within one word, or a value a bot may have chosen
    /// that starts where a program's name does, which is always shown (a
    /// value may be a command); `Some(true)` if it runs across what's
    /// always shown; `Some(false)` if it's hidden word by word.
    fn over(&self, places: &[Place], found: &Across) -> Option<bool> {
        let (start, end) = (found.tokens.start, found.tokens.end);
        if end.saturating_sub(start) < 2 || end > places.len() {
            return None;
        }
        let within = |v: &[usize]| v[end] - v[start] > 0;
        if within(&self.signs) || within(&self.files) {
            return Some(true);
        }
        if found.whole_first && self.each[start] && !found.kept {
            return None;
        }
        Some(within(&self.always))
    }
}

impl CommandLine {
    /// The line as it's shown ([`Shown::line`]).
    pub fn shown(&self, secrets: &Redactor) -> String {
        self.shown_all(secrets).line
    }

    /// Whether a secret runs across the line's operators, redirects or a
    /// program's name, as `abc;def12345` does: the parser reads it as words
    /// and an operator, and those are always shown, so the line can't be
    /// shown without telling a part of it, and isn't run.
    pub fn crosses_secret(&self, secrets: &Redactor) -> bool {
        self.covered(secrets).crosses
    }

    /// The line as it's shown, its commands and its files, without
    /// `secrets`: each word as [`clear_words`] has it and each file as
    /// [`Redactor::name`] does, and what a secret over more than one of
    /// them covers hidden too. In a line a secret runs across, a program
    /// it covers is hidden as well: such a line never runs.
    pub fn shown_all(&self, secrets: &Redactor) -> Shown {
        let covered = self.covered(secrets);
        let hides = |place: Place, always: bool| {
            covered.hidden.contains(&place) && (covered.crosses || !always)
        };
        let runs = self.programs();
        let mut commands = Vec::new();
        let mut hidden = Vec::new();
        let mut files = Vec::new();
        let mut each = Vec::new();
        for (i, seg) in self.segments.iter().enumerate() {
            let clear = clear_words(&seg.words, secrets).into_iter().enumerate();
            let (words, hid): (Vec<String>, Vec<bool>) = clear
                .map(|(w, word)| {
                    if hides(Place::Word(i, w), always(&runs, i, w)) {
                        (MARK.to_string(), true)
                    } else {
                        let hid = matches!(word, Cow::Owned(_));
                        (quote_clear(word), hid)
                    }
                })
                .unzip();
            hidden.push(hid);
            let file = |r: usize, file: &str| {
                if hides(Place::File(i, r), false) {
                    MARK.to_string()
                } else {
                    quote_clear(secrets.name(file))
                }
            };
            each.push(seg.text(&words, file));
            files.push(
                seg.redirects
                    .iter()
                    .enumerate()
                    .map(|(r, d)| file(r, &d.target))
                    .collect(),
            );
            commands.push(words.join(" "));
        }
        Shown {
            line: self.joined(each),
            commands,
            hidden,
            files,
            crosses: covered.crosses,
        }
    }

    /// What secrets cover that run over more than one place of the line,
    /// and whether one runs across what's always shown: an operator, a
    /// redirect, a program's name or `env` ([`hides_program`] too).
    fn covered(&self, secrets: &Redactor) -> Covered {
        let (tokens, places) = self.tokens();
        let runs = self.programs();
        let counts = Counts::of(&places, |i, w| always(&runs, i, w));
        let mut found: Vec<(Across, bool)> = secrets
            .across(&tokens)
            .into_iter()
            .filter_map(|found| {
                let crosses = counts.over(&places, &found)?;
                Some((found, crosses))
            })
            .collect();
        found.sort_by_key(|(found, _)| found.tokens.start);
        let mut covered = Covered::default();
        // Each place once, however many matches overlap on it.
        let mut reached = 0;
        for (found, crosses) in found {
            covered.crosses |= crosses;
            let from = found.tokens.start.max(reached);
            let inside = places[from..found.tokens.end.max(from)].iter();
            covered.hidden.extend(inside.filter(|p| **p != Place::Sign));
            reached = reached.max(found.tokens.end);
        }
        let into_program = |seg: &super::Segment| hides_program(&seg.words, secrets);
        covered.crosses |= self.segments.iter().any(into_program);
        covered
    }

    /// Where each command's program is ([`program_at`]), found once: a
    /// line may have many words.
    fn programs(&self) -> Vec<usize> {
        self.segments
            .iter()
            .map(|seg| program_at(&seg.words))
            .collect()
    }

    /// The line's words, redirects and operators in the order they're
    /// written, each with its place.
    fn tokens(&self) -> (Vec<&str>, Vec<Place>) {
        let mut tokens = Vec::new();
        let mut places = Vec::new();
        for (i, seg) in self.segments.iter().enumerate() {
            for piece in seg.written() {
                match piece {
                    Piece::Word(w) => {
                        tokens.push(seg.words[w].as_str());
                        places.push(Place::Word(i, w));
                    }
                    Piece::Redirect(r) => {
                        let redirect = &seg.redirects[r];
                        tokens.push(redirect.kind.sign());
                        places.push(Place::Sign);
                        if redirect.kind != RedirectKind::ErrToOut {
                            tokens.push(redirect.target.as_str());
                            places.push(Place::File(i, r));
                        }
                    }
                }
            }
            if let Some(op) = seg.then {
                tokens.push(op.sign());
                places.push(Place::Sign);
            }
        }
        // A `;` that ends a line is read and dropped: `./x abcdefgh;` would
        // show all of `abcdefgh;` but its end.
        tokens.push(Op::Seq.sign());
        places.push(Place::Sign);
        (tokens, places)
    }
}

/// Whether word `w` of command `i` is always shown: the program's name,
/// and `env` before it; `runs` is where each command's program is.
fn always(runs: &[usize], i: usize, w: usize) -> bool {
    w == runs[i] || (runs[i] > 0 && w == 0)
}

#[cfg(test)]
mod tests;
