//! The marks in a line's words: code first, then tags and comments, then
//! links, then bold, italic and struck words. Each is looked for once from
//! the line's start, so a long line of marks that never close takes no
//! longer to read than any other.

use super::link::{self, Found};
use super::{Look, Piece, Voice};
use forge_text::code::{End, Inline, inline};
use std::ops::Range;

/// What may stand right before a mark that opens, besides a space.
const OPENING: [char; 4] = ['(', '[', '"', '\''];

/// Only table cells interpret an explicit HTML line break.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Line,
    Cell,
}

/// Words of one line, to be read for marks.
#[derive(Debug)]
pub(super) struct Words<'a> {
    pub text: &'a str,
    pub at: Range<usize>,
    /// How they look where nothing in them says otherwise.
    pub look: Look,
    pub end: End,
    pub scope: Scope,
    /// Where in `text` the last `-->` a comment here may end with ends; 0
    /// if there's none.
    pub comments: usize,
    /// The same for a comment these words start with.
    pub first_comment: usize,
}

/// A mark in a line that may mean something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    pub at: usize,
    len: usize,
    pub kind: Kind,
    /// Whether something may open here: at the line's start or after a
    /// space, an opening mark or other marks that may open.
    pub clear: bool,
    /// The byte after the most recent whitespace, for paired underscores.
    space: usize,
}

impl Token {
    fn end(&self) -> usize {
        self.at + self.len
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Stars,
    Underscores,
    Tildes,
    Bracket,
    BracketEnd,
    Parenthesis,
    ParenthesisEnd,
    Escape,
    Address,
    Break,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Emphasis {
    Italic,
    Bold,
    BoldItalic,
    Struck,
}

impl Emphasis {
    fn of(token: &Token) -> Option<Self> {
        match (token.kind, token.len) {
            (Kind::Stars | Kind::Underscores, 1) => Some(Self::Italic),
            (Kind::Stars | Kind::Underscores, 2) => Some(Self::Bold),
            (Kind::Stars, 3) => Some(Self::BoldItalic),
            (Kind::Tildes, 2) => Some(Self::Struck),
            _ => None,
        }
    }

    /// Whether words that are `other` are `self`, or part of it, already.
    fn overlaps(self, other: Self) -> bool {
        match (self, other) {
            (Self::BoldItalic, Self::Bold | Self::Italic)
            | (Self::Bold | Self::Italic, Self::BoldItalic) => true,
            _ => self == other,
        }
    }
}

/// What a stretch of the line is for what's drawn.
#[derive(Debug, Clone)]
enum Act {
    Code(Inline),
    /// Nothing in it is read.
    Written,
    /// The bracket before a link's words.
    Opens,
    Hidden,
    /// What follows a link's words, when they say their address.
    Closes,
    /// One blank column, between a link's words and its address.
    Blank,
    Address,
    Bare,
    Break,
    Picture,
    Muted,
    Start(Emphasis),
    Stop(Emphasis),
}

type Stretch = (Range<usize>, Act);

impl Words<'_> {
    /// Adds their pieces to `pieces`. Returns where the last comment that
    /// starts in them ends, which may be lines below; 0 if none does.
    pub(super) fn read(&self, pieces: &mut Vec<Piece>) -> usize {
        let reference = self.scope == Scope::Line && link::defines(&self.text[self.at.clone()]);
        let codes = if reference {
            Vec::new()
        } else {
            inline(self.text, &self.at, self.end)
        };
        let (tokens, comments) = self.tokens(&codes);
        let comment = if reference {
            0
        } else {
            comments.last().map_or(0, |at| at.end)
        };
        let mut found = if reference {
            Found::default()
        } else {
            link::read(self.text, &tokens)
        };
        let mut acts: Vec<Stretch> = codes
            .into_iter()
            .map(|code| (code.at.clone(), Act::Code(code)))
            .collect();
        if let Some(label) = link::footnote(&self.text[self.at.clone()]) {
            acts.push((self.at.start..self.at.start + label, Act::Muted));
        }
        acts.extend(
            comments
                .into_iter()
                .map(|at| (at.start..at.end.min(self.at.end), Act::Written)),
        );
        self.addresses(&tokens, &mut found, &mut acts);
        if !reference {
            self.emphasis(&tokens, &found, &mut acts);
            acts.extend(tokens.iter().filter_map(|token| match token.kind {
                Kind::Escape => Some((token.at..token.at + 1, Act::Hidden)),
                Kind::Break => Some((token.at..token.end(), Act::Break)),
                _ => None,
            }));
        }
        for link in found.links {
            let (open, close) = (link.open(), link.words.end);
            if link.picture {
                acts.push((open - 1..open + 1, Act::Picture));
            } else {
                acts.push((open..open + 1, Act::Opens));
            }
            if link.says_its_address(self.text) {
                acts.push((link.words, Act::Written));
                acts.push((close..link.address.end, Act::Closes));
            } else {
                acts.push((close..close + 1, Act::Blank));
                acts.push((link.address, Act::Address));
            }
        }
        acts.sort_by_key(|(at, _)| at.start);
        self.pieces(&acts, pieces);
        comment
    }

    /// The marks outside `codes`, tags and comments, and where the comments
    /// are.
    fn tokens(&self, codes: &[Inline]) -> (Vec<Token>, Vec<Range<usize>>) {
        let bytes = self.text.as_bytes();
        let mut tokens: Vec<Token> = Vec::new();
        let mut comments = Vec::new();
        // Where no tag closes, none after it does either.
        let mut tags = true;
        let mut codes_left = codes;
        let mut pos = self.at.start;
        let mut spaces = self.text[self.at.clone()]
            .match_indices(char::is_whitespace)
            .map(|(at, space)| self.at.start + at + space.len())
            .peekable();
        let mut space = self.at.start;
        while pos < self.at.end {
            while let Some((code, rest)) = codes_left.split_first()
                && code.at.start <= pos
            {
                // One that starts in a comment isn't code.
                if code.at.start == pos {
                    pos = code.at.end;
                }
                codes_left = rest;
            }
            if pos >= self.at.end {
                break;
            }
            let mut len = 1;
            let kind = match bytes[pos] {
                b'*' => Some(Kind::Stars),
                b'_' => Some(Kind::Underscores),
                b'~' => Some(Kind::Tildes),
                b'[' => Some(Kind::Bracket),
                b']' => Some(Kind::BracketEnd),
                b'(' => Some(Kind::Parenthesis),
                b')' => Some(Kind::ParenthesisEnd),
                b'h' if self.text[pos..self.at.end].starts_with("http")
                    && self.text[self.at.start..pos]
                        .chars()
                        .next_back()
                        .is_none_or(|c| !c.is_alphanumeric() && !"_/".contains(c)) =>
                {
                    Some(Kind::Address)
                }
                b'\\' => {
                    let next = bytes[pos + 1..self.at.end].first();
                    next.is_some_and(|c| b"*_~[]<>#\\|`".contains(c)).then(|| {
                        len = 2;
                        Kind::Escape
                    })
                }
                b'<' => {
                    if self.scope == Scope::Cell && self.text[pos..self.at.end].starts_with("<br>")
                    {
                        len = "<br>".len();
                        Some(Kind::Break)
                    } else {
                        if let Some(end) = self.comment(pos) {
                            comments.push(pos..end);
                            len = end - pos;
                        } else if tags && self.names_a_tag(pos) {
                            match closing_tag(self.text, pos..self.at.end, codes_left) {
                                Some(end) => len = end - pos,
                                None => tags = false,
                            }
                        }
                        None
                    }
                }
                _ => None,
            };
            if let Some(kind) = kind {
                if matches!(kind, Kind::Stars | Kind::Underscores | Kind::Tildes) {
                    let run = bytes[pos..self.at.end].iter();
                    len = run.take_while(|b| **b == bytes[pos]).count();
                }
                let clear = match tokens.last() {
                    Some(last) if last.end() == pos && Emphasis::of(last).is_some() => last.clear,
                    _ => {
                        let before = self.text[self.at.start..pos].chars().next_back();
                        before.is_none_or(|c| c.is_whitespace() || OPENING.contains(&c))
                    }
                };
                while let Some(end) = spaces.next_if(|end| *end <= pos) {
                    space = end;
                }
                tokens.push(Token {
                    at: pos,
                    len,
                    kind,
                    clear,
                    space,
                });
            }
            pos += len;
        }
        (tokens, comments)
    }

    /// Bare addresses outside explicit links and reference labels. Each
    /// address is scanned once, even when it contains another scheme.
    fn addresses(&self, tokens: &[Token], found: &mut Found, acts: &mut Vec<Stretch>) {
        let mut unread = found.written.clone();
        unread.extend(found.links.iter().map(|link| link.open()..link.address.end));
        unread.sort_by_key(|at| at.start);
        let mut unread = unread.into_iter().peekable();
        let mut until = if self.scope == Scope::Line && link::defines(&self.text[self.at.clone()]) {
            self.at.start + self.text[self.at.clone()].find("]:").expect("a definition") + 2
        } else {
            self.at.start
        };
        for token in tokens.iter().filter(|token| token.kind == Kind::Address) {
            while let Some(at) = unread.next_if(|at| at.start <= token.at) {
                until = until.max(at.end);
            }
            if token.at >= until
                && let Some(at) = link::address(self.text, token.at, self.at.end)
            {
                until = at.end;
                acts.push((at.clone(), Act::Bare));
                found.written.push(at);
            }
        }
    }

    /// Where the comment that starts at `pos` ends, if one does.
    fn comment(&self, pos: usize) -> Option<usize> {
        let from = pos + "<!--".len();
        let last = if pos == self.at.start {
            self.first_comment
        } else {
            self.comments
        };
        // Never looked for where there's none: each search finds its end.
        if from + "-->".len() > last || !self.text[pos..].starts_with("<!--") {
            return None;
        }
        let end = self.text[from..last].find("-->")?;
        Some(from + end + "-->".len())
    }

    /// Whether the `<` at `pos` stands before a tag's name or an address.
    fn names_a_tag(&self, pos: usize) -> bool {
        let next = self.text[pos + 1..self.at.end].chars().next();
        next.is_some_and(|c| c.is_ascii_alphabetic() || "/!?".contains(c))
    }

    /// Adds what `tokens` make bold, italic and struck, outside what's
    /// `found`.
    fn emphasis(&self, tokens: &[Token], found: &Found, acts: &mut Vec<Stretch>) {
        let runs = self.runs(tokens, found);
        let (waits, runs) = match runs.split_last() {
            // It may become more of them, or close: the next one says.
            Some((last, rest))
                if self.end == End::Open
                    && last.0.kind == Kind::Stars
                    && last.0.end() == self.at.end =>
            {
                (Some(last.0), rest)
            }
            _ => (None, runs.as_slice()),
        };
        let mut open: Vec<(&Token, Emphasis)> = Vec::new();
        for (token, leads) in runs {
            let Some(emphasis) = Emphasis::of(token) else {
                continue;
            };
            let same = open
                .iter()
                .position(|(start, e)| *e == emphasis && start.kind == token.kind);
            let overlaps = open.iter().any(|(_, e)| emphasis.overlaps(*e));
            let at = token.at..token.end();
            if self.closes(token)
                && let Some(from) = same
            {
                // What opened in it and didn't close stays as written.
                open.truncate(from + 1);
                let (start, _) = open.pop().expect("the one found");
                if token.kind == Kind::Underscores && token.space <= start.end() {
                    continue;
                }
                acts.push((start.at..start.end(), Act::Start(emphasis)));
                acts.push((at, Act::Stop(emphasis)));
            } else if self.closes(token)
                && emphasis == Emphasis::BoldItalic
                && let Some(bold) = open
                    .iter()
                    .position(|(t, e)| t.kind == Kind::Stars && *e == Emphasis::Bold)
                && let Some(italic) = open
                    .iter()
                    .position(|(t, e)| t.kind == Kind::Stars && *e == Emphasis::Italic)
            {
                for (start, each) in [open[bold], open[italic]] {
                    acts.push((start.at..start.end(), Act::Start(each)));
                }
                open.truncate(bold.min(italic));
                acts.push((at, Act::Stop(emphasis)));
            } else if token.clear && *leads && !overlaps {
                open.push((token, emphasis));
            }
        }
        // Stars that can neither open nor close anything are only stars.
        let closable = open.iter().any(|(token, _)| token.kind == Kind::Stars);
        let waits = waits.filter(|last| Emphasis::of(last).is_some() && (last.clear || closable));
        acts.extend(waits.map(|last| (last.at..last.end(), Act::Hidden)));
        if self.end == End::Open {
            let still = open.into_iter();
            acts.extend(
                still
                    .filter(|(t, _)| t.kind != Kind::Underscores)
                    .map(|(t, e)| (t.at..t.end(), Act::Start(e))),
            );
        }
    }

    /// The `*`s, `_`s and `~`s among `tokens` that are read, each with whether
    /// words that may be emphasized follow it.
    fn runs<'t>(&self, tokens: &'t [Token], found: &Found) -> Vec<(&'t Token, bool)> {
        let mut unread: Vec<&Range<usize>> = found.written.iter().collect();
        for link in &found.links {
            unread.push(&link.address);
            if link.says_its_address(self.text) {
                unread.push(&link.words);
            }
        }
        unread.sort_by_key(|at| at.start);
        let mut unread = unread.into_iter().peekable();
        let mut until = 0;
        let mut runs: Vec<(&Token, bool)> = Vec::new();
        for token in tokens {
            while let Some(at) = unread.next_if(|at| at.start <= token.at) {
                until = until.max(at.end);
            }
            if token.at >= until
                && matches!(token.kind, Kind::Stars | Kind::Underscores | Kind::Tildes)
            {
                runs.push((token, false));
            }
        }
        let mut after: Option<(usize, bool)> = None;
        for (token, leads) in runs.iter_mut().rev() {
            let end = token.end();
            *leads = Emphasis::of(token).is_some()
                && match after {
                    Some((at, leads)) if at == end => leads,
                    _ => {
                        let next = self.text[end..self.at.end].chars().next();
                        let links = &found.links;
                        next.is_some_and(|c| !c.is_whitespace() && !r"*_~/\.".contains(c))
                            || links.binary_search_by_key(&end, link::Link::open).is_ok()
                    }
                };
            after = Some((token.at, *leads));
        }
        runs
    }

    /// Whether `token` may end emphasis: after a word, and before a space,
    /// punctuation or the line's end.
    fn closes(&self, token: &Token) -> bool {
        let before = self.text[self.at.start..token.at].chars().next_back();
        let next = self.text[token.end()..self.at.end].chars().next();
        // A `*` right before stars is one a backslash keeps as written.
        let written = token.kind == Kind::Stars && before == Some('*');
        before.is_some_and(|c| !c.is_whitespace())
            && !written
            && next.is_none_or(|c| !c.is_alphanumeric())
    }

    /// Adds the pieces `acts`, in order, part the words into.
    fn pieces(&self, acts: &[Stretch], pieces: &mut Vec<Piece>) {
        let mut add = |at: Range<usize>, look| {
            if !at.is_empty() {
                pieces.push(Piece { at, look });
            }
        };
        let mut look = self.look;
        let mut from = self.at.start;
        for (at, act) in acts {
            // Inside one that came first, it's part of that one.
            if at.start < from {
                continue;
            }
            add(from..at.start, look);
            from = at.end;
            let at = at.clone();
            match act {
                Act::Code(code) => {
                    let words = Look {
                        struck: look.struck,
                        ..Look::of(Voice::Code)
                    };
                    let start = at.start + code.ticks;
                    let end = at.end - if code.closed { code.ticks } else { 0 };
                    add(at.start..start, Look::of(Voice::Ticks));
                    add(start..end, words);
                    add(end..at.end, Look::of(Voice::Ticks));
                }
                Act::Written => add(at, look),
                Act::Opens => look.voice = Voice::Link,
                Act::Hidden => {}
                Act::Closes => look.voice = self.look.voice,
                Act::Blank => {
                    look.voice = self.look.voice;
                    add(at, Look::of(Voice::Blank));
                }
                Act::Address => add(at, Look::of(Voice::Address)),
                Act::Bare => add(
                    at,
                    Look {
                        voice: Voice::Link,
                        ..look
                    },
                ),
                Act::Break => add(at, Look::of(Voice::Break)),
                Act::Picture => add(at, Look::of(Voice::Picture)),
                Act::Muted => add(at, Look::MARK),
                Act::Start(emphasis) | Act::Stop(emphasis) => {
                    let on = matches!(act, Act::Start(_));
                    match emphasis {
                        Emphasis::Italic => look.italic = on || self.look.italic,
                        Emphasis::Bold => look.bold = on || self.look.bold,
                        Emphasis::BoldItalic => {
                            look.bold = on || self.look.bold;
                            look.italic = on || self.look.italic;
                        }
                        Emphasis::Struck => {
                            look.struck = on;
                            // Not every terminal strikes words out: without
                            // its marks they'd say the opposite.
                            add(at, Look::MARK);
                        }
                    }
                }
            }
        }
        add(from..self.at.end, look);
    }
}

/// Where the tag at the start of `at` ends, if it does: at a `>` outside
/// `codes`.
fn closing_tag(text: &str, at: Range<usize>, codes: &[Inline]) -> Option<usize> {
    let mut codes = codes.iter().peekable();
    let mut from = at.start;
    loop {
        let end = from + text[from..at.end].find('>')?;
        while codes.next_if(|code| code.at.end <= end).is_some() {}
        match codes.peek() {
            Some(code) if code.at.contains(&end) => from = code.at.end,
            _ => return Some(end + 1),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{look, writing};

    #[test]
    fn bold_is_read_where_it_opens_and_closes_around_words() {
        for (text, shown) in [
            ("**Checks:** all", "<Checks:> all"),
            ("is **done**, (**so**) go", "is <done>, (<so>) go"),
            ("**one** and **two**", "<one> and <two>"),
            ("\"**#61**\" **@qa** **(x)**", "\"<#61>\" <@qa> <(x)>"),
            ("**fünf Wörter**…", "<fünf Wörter>…"),
            ("**a **b** c**", "<a **b> c**"),
        ] {
            assert_eq!(look(text), shown);
        }
    }

    #[test]
    fn emphasis_can_open_before_symbols_and_curly_quotes() {
        for (text, shown) in [
            ("**✓ Done**", "<✓ Done>"),
            ("**“Export”**", "<“Export”>"),
            ("*⚠ check* and **日本語**", "/⚠ check/ and <日本語>"),
            ("**…** 2 * 3 and *.rs", "<…> 2 * 3 and *.rs"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
    }

    #[test]
    fn underscores_emphasize_only_words_with_a_space_inside() {
        for (text, shown) in [
            ("_two words_", "/two words/"),
            ("__two words__", "<two words>"),
            ("__✓ Done__ and _“two words”_", "<✓ Done> and /“two words”/"),
            ("__a *b* c__", "<a ></b/>< c>"),
            (
                "__init__ _name_ foo_two words_bar",
                "__init__ _name_ foo_two words_bar",
            ),
            ("__two words__suffix", "__two words__suffix"),
            ("___two words___", "___two words___"),
            ("_over\ntwo lines_", "_over\ntwo lines_"),
            ("_one_ _two words_", "_one_ /two words/"),
            ("_two words*", "_two words*"),
            ("__a *b***", "__a *b***"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
        assert_eq!(writing("__two words"), "__two words");
    }

    #[test]
    fn italic_and_struck_words_open_and_close_as_bold_does() {
        for (text, shown) in [
            ("*x* and (*y*).", "/x/ and (/y/)."),
            ("***both***", "</both/>"),
            ("**a *b* c**", "<a ></b/>< c>"),
            ("*a **b***", "/a /</b/>"),
            ("**a *b***", "<a ></b/>"),
            ("**a *b** c*", "<a *b> c*"),
            ("~~x~~ ~~**y**~~", "{~~}-x-{~~} {~~}<-y->{~~}"),
            ("**~~x~~**", "{~~}<-x->{~~}"),
            ("~~a `b` c~~", "{~~}-a -{`}-b-{`}- c-{~~}"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
    }

    #[test]
    fn a_mark_that_isnt_one_stays_as_written() {
        for text in [
            "**/*.rs and src/**/*.rs",
            "2**3 and 2 ** 3",
            "2*3 and 2 * 3 * 4",
            "**never closed",
            "**over\ntwo lines**",
            "** spaced **",
            "****",
            "**word**s",
            "*word*s",
            "***a** b*",
            "****x****",
            "__x__ _x_ __init__ [a](b) ## x",
            "~x~ ~~~x~~~",
            "`never closed",
            "``two` then one",
            "&amp; &#42;x&#42;",
        ] {
            assert_eq!(look(text), text, "{text:?}");
        }
    }

    #[test]
    fn only_supported_backslash_escapes_lose_their_backslash() {
        for (text, shown) in [
            (r"\*x* \~~x~~ \**x**", "*x* ~~x~~ **x**"),
            (r"\# heading \[a](/b) \_name_", "# heading [a](/b) _name_"),
            (r"\<tag> \> quote \| cell \`x`", "<tag> > quote | cell `x`"),
            (r"\\*x*", "\\*x*"),
            (
                r"keep \! \/ \a \: and a trailing ",
                r"keep \! \/ \a \: and a trailing ",
            ),
            ("last\\", "last\\"),
            (r"`\*`", r"{`}\*{`}"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
        assert_eq!(writing(r"a \*"), "a *");
    }

    #[test]
    fn code_keeps_its_backticks_and_nothing_in_it_is_read() {
        for (text, shown) in [
            ("run `cargo test`.", "run {`}cargo test{`}."),
            ("`**a**` and `b`", "{`}**a**{`} and {`}b{`}"),
            ("**see `x ** y` now**", "<see >{`}x ** y{`}< now>"),
            ("**`x`**", "{`}x{`}"),
            ("``a ` b``", "{``}a ` b{``}"),
            ("` `` `", "{`} `` {`}"),
            ("**a `b** c` d", "**a {`}b** c{`} d"),
            ("`[a](/b)` `<!-- -->` `\\` *x*", {
                "{`}[a](/b){`} {`}<!-- -->{`} {`}\\{`} /x/"
            }),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
    }

    #[test]
    fn nothing_in_a_tag_or_a_comment_is_read() {
        for text in [
            "<think> **a",
            "<a b=\"*x*\" c=\"**y**\">",
            "</a *b*>",
            "<https://x/ *y*>",
            "<!-- **a** `b` [c](/d) -->",
            "<!-- *a*\n# b\n- c\n| d |\n|---|\n```\n--> e",
            "x <!-- *a*\n*b* -->",
        ] {
            assert_eq!(look(text), text, "{text:?}");
        }
        for (text, shown) in [
            ("<b>*x*</b>", "<b>*x*</b>"),
            ("<b> *x* </b>", "<b> /x/ </b>"),
            ("1 < 2 *x* > 0", "1 < 2 /x/ > 0"),
            ("a <b *x*", "a <b /x/"),
            ("<a `>` *b*> *c*", "<a {`}>{`} *b*> /c/"),
            ("<!-- *a* --> *b*\n*c*", "<!-- *a* --> /b/\n/c/"),
            ("<!--\n*a* --> *b*\n*c*", "<!--\n*a* --> /b/\n/c/"),
            ("<!-- *a*\n*b*", "<!-- /a/\n/b/"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
    }

    /// An arrow further down, as in a diagram, doesn't end a comment that
    /// starts in the middle of a line.
    #[test]
    fn a_comment_in_a_line_ends_in_its_paragraph() {
        for (text, shown) in [
            ("a <!-- *b*\n*c* --> *d*", "a <!-- *b*\n*c* --> /d/"),
            ("a <!-- *b*\n\n*c* -->", "a <!-- /b/\n\n/c/ -->"),
            ("a <!-- *b*\n```mermaid\nA --> B\n```\n*c*", {
                "a <!-- /b/\na fence\n/c/"
            }),
            ("a <!-- *b*\n- c -->", "a <!-- /b/\n{-} c -->"),
            ("a <!-- *b*\n> c -->", "a <!-- /b/\n> c -->"),
            ("a <!-- *b*\n## c -->", "a <!-- /b/\n<c -->>"),
            ("a <!-- *b*\n| c -->", "a <!-- /b/\n| c -->"),
            ("a <!-- *b*\n---\n-->", "a <!-- /b/\na rule\n-->"),
            ("## a <!-- *b*\nc -->", "<a <!-- ></b/>\nc -->"),
            ("- a <!-- *b*\n  *c* -->", "{-} a <!-- *b*\n*c* -->"),
            // One that starts its line goes over them all.
            ("<!-- *a*\n\n```\n*b*\n--> c", "<!-- *a*\n\n```\n*b*\n--> c"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
    }

    /// On the line being written, what's open is drawn as if it closed at
    /// the end, so nothing moves when it does.
    #[test]
    fn a_mark_being_written_is_open_until_its_line_ends() {
        for (text, shown) in [
            ("The *", "The "),
            ("The **", "The "),
            ("The **cause is", "The <cause is>"),
            ("The **cause*", "The <cause>"),
            ("The **cause**", "The <cause>"),
            ("a *b **c", "a /b /</c/>"),
            ("a ~~b", "a {~~}-b-"),
            ("a `b *c*", "a {`}b *c*"),
            ("a `b *", "a {`}b *"),
            ("a `", "a {`}"),
            ("a \\*", "a *"),
            ("see [the guide](https://do", "see [the guide](https://do"),
            ("**a\nb **c", "**a\nb <c>"),
            ("a *\nb", "a *\nb"),
            // These can't become a mark, whatever comes next.
            ("see src/*", "see src/*"),
            ("src/**", "src/**"),
            ("key: ****", "key: ****"),
            ("~~src/*", "{~~}-src/*-"),
        ] {
            assert_eq!(writing(text), shown, "{text:?}");
        }
        assert_eq!(look("The **"), "The **", "nothing waits once it's whole");
    }
}
