//! Links and pictures in a line: their words and whole address. Reference
//! links stay as written; definitions are recognized, never resolved.

use super::inline::{Kind, Token};
use std::ops::Range;

/// What an address has at least one of: without it, `[a](b)` is words.
const IN_AN_ADDRESS: [char; 4] = ['/', '.', ':', '#'];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Link {
    pub picture: bool,
    /// Its words, between the brackets.
    pub words: Range<usize>,
    /// Its address, the parentheses too: right after the closing bracket.
    pub address: Range<usize>,
}

impl Link {
    /// Where its opening bracket is.
    pub(super) fn open(&self) -> usize {
        self.words.start - 1
    }

    /// Whether its words are its address, so one of them says both.
    pub(super) fn says_its_address(&self, text: &str) -> bool {
        let address = self.address.start + 1..self.address.end - 1;
        !self.picture && text[self.words.clone()] == text[address]
    }
}

/// What's in a line's brackets, each list in order and none in another of
/// its own list.
#[derive(Debug, Default)]
pub(super) struct Found {
    pub links: Vec<Link>,
    /// Reference links: nothing in them is read.
    pub written: Vec<Range<usize>>,
}

impl Found {
    /// Keeps `at` as written, whatever was found in it.
    fn write(&mut self, at: Range<usize>) {
        while self.links.last().is_some_and(|l| l.open() >= at.start) {
            self.links.pop();
        }
        while self.written.last().is_some_and(|w| w.start >= at.start) {
            self.written.pop();
        }
        self.written.push(at);
    }
}

/// The links among `tokens`, a line's marks in order.
pub(super) fn read(text: &str, tokens: &[Token]) -> Found {
    let mut found = Found::default();
    if !tokens.iter().any(|t| t.kind == Kind::Bracket) {
        return found;
    }
    let closes = parentheses(tokens);
    let mut open: Vec<&Token> = Vec::new();
    // The brackets closed last, for a `[b]` right after them.
    let mut before: Option<Range<usize>> = None;
    // Parentheses that end by here hold no address: those around them were
    // searched, and had none.
    let mut searched = 0;
    let mut next = 0;
    while let Some(token) = tokens.get(next) {
        next += 1;
        if token.kind == Kind::Bracket {
            open.push(token);
        }
        if token.kind != Kind::BracketEnd {
            continue;
        }
        let Some(opening) = open.pop() else {
            continue;
        };
        let brackets = opening.at..token.at + 1;
        let address = tokens
            .get(next)
            .filter(|t| t.kind == Kind::Parenthesis && t.at == brackets.end)
            .and(closes.get(next).copied().flatten());
        if let Some(close) = address {
            let link = Link {
                picture: text[..opening.at].ends_with('!'),
                words: opening.at + 1..token.at,
                address: brackets.end..tokens[close].at + 1,
            };
            if link.picture {
                while found.links.last().is_some_and(|l| l.open() >= opening.at) {
                    found.links.pop();
                }
                found.links.push(link);
                next = close + 1;
            } else if opening.clear
                && link.address.end > searched
                && has_words(text, &link, found.links.last().filter(|l| !l.picture))
            {
                if text[link.address.clone()].contains(IN_AN_ADDRESS) {
                    found.links.push(link);
                    next = close + 1;
                } else {
                    searched = link.address.end;
                }
            }
        } else if let Some(first) = before.filter(|b| b.end == brackets.start) {
            found.write(first.start..brackets.end);
        }
        before = Some(brackets);
    }
    found.links.sort_by_key(Link::open);
    found
}

/// Whether `link`, after the link `last`, has words and no link in them.
fn has_words(text: &str, link: &Link, last: Option<&Link>) -> bool {
    let words = &text[link.words.clone()];
    !words.is_empty()
        && !words.starts_with(char::is_whitespace)
        && last.is_none_or(|last| last.open() < link.open())
}

/// For each of `tokens` that's an opening parenthesis, the one that closes
/// it.
fn parentheses(tokens: &[Token]) -> Vec<Option<usize>> {
    let mut closes = vec![None; tokens.len()];
    let mut open = Vec::new();
    for (i, token) in tokens.iter().enumerate() {
        match token.kind {
            Kind::Parenthesis => open.push(i),
            Kind::ParenthesisEnd => {
                if let Some(at) = open.pop() {
                    closes[at] = Some(i);
                }
            }
            _ => {}
        }
    }
    closes
}

/// A bare HTTP address starting at `from`, without sentence punctuation.
/// Balanced brackets belong to it; an unmatched closing one ends it.
pub(super) fn address(text: &str, from: usize, end: usize) -> Option<Range<usize>> {
    let rest = &text[from..end];
    let scheme = ["https://", "http://"]
        .into_iter()
        .find(|scheme| rest.starts_with(scheme))?;
    let mut brackets = [0usize; 3];
    let mut to = from;
    for (i, c) in rest.char_indices() {
        if c.is_whitespace() || "<>\"'`*\\".contains(c) {
            break;
        }
        if let Some(i) = "([{".find(c) {
            brackets[i] += 1;
        }
        if let Some(i) = ")]}".find(c) {
            if brackets[i] == 0 {
                break;
            }
            brackets[i] -= 1;
        }
        to = from + i + c.len_utf8();
    }
    let words = text[from..to].trim_end_matches(['.', ',', ';', ':', '!', '?']);
    (words.len() > scheme.len()).then_some(from..from + words.len())
}

/// The label of a footnote definition, without its colon.
pub(super) fn footnote(words: &str) -> Option<usize> {
    let rest = words.strip_prefix("[^")?;
    let (label, _) = rest.split_once("]:")?;
    (!label.is_empty() && !label.contains(['[', ']'])).then_some(label.len() + 3)
}

/// Whether `words` define a reference link: `[a]: https://…`.
pub(super) fn defines(words: &str) -> bool {
    let Some((label, rest)) = words
        .strip_prefix('[')
        .and_then(|words| words.split_once("]:"))
    else {
        return false;
    };
    let address = rest.split_whitespace().next().unwrap_or_default();
    !label.is_empty()
        && !label.contains(['[', ']'])
        && !label.starts_with('^')
        && address.contains(IN_AN_ADDRESS)
}

#[cfg(test)]
mod tests {
    use super::super::tests::look;

    #[test]
    fn a_link_is_its_words_then_its_whole_address() {
        for (text, shown) in [
            ("[a](https://x.y/z)", "a_(https://x.y/z)"),
            (
                "see [the guide](docs/a.md), then",
                "see the guide_(docs/a.md), then",
            ),
            ("([a](#b)) \"[a](x:1)\"", "(a_(#b)) \"a_(x:1)\""),
            ("[a](/b \"its title\")", "a_(/b \"its title\")"),
            ("[a](/wiki/B_(c)) d", "a_(/wiki/B_(c)) d"),
            ("[.env](config/.env)", ".env_(config/.env)"),
            ("[a [b] c](/d)", "a [b] c_(/d)"),
            ("[a](/*b* `c` **d**)", "a_(/*b* `c` **d**)"),
            ("[`a` **b** *c*](/d)", "{`}a{`} <b> /c/_(/d)"),
            ("**[a](/b)** *[a](/b)*", "<a>_(/b) /a/_(/b)"),
            ("~~[a](/b)~~", "{~~}-a-_(/b){~~}"),
            ("[**a**](/b)[c](/d)", "<a>_(/b)[c](/d)"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
    }

    #[test]
    fn bare_http_addresses_are_links_without_sentence_punctuation() {
        use super::super::{Block, Reply, Voice, read};
        let linked = |text: &str| -> Vec<String> {
            read(text, Reply::Whole)
                .into_iter()
                .filter_map(|block| match block {
                    Block::Line(line) => Some(line),
                    _ => None,
                })
                .flat_map(|line| line.pieces)
                .filter(|piece| piece.look.voice == Voice::Link)
                .map(|piece| text[piece.at].to_string())
                .collect()
        };
        for (text, addresses) in [
            (
                "Format: https://docs.example.com/csv.",
                vec!["https://docs.example.com/csv"],
            ),
            (
                "(https://x/a_(b)), http://x/y!?",
                vec!["https://x/a_(b)", "http://x/y"],
            ),
            (
                "**https://x/y** and https://例.jp/道#part",
                vec!["https://x/y", "https://例.jp/道#part"],
            ),
            ("[ref]: https://x/a", vec!["https://x/a"]),
            ("`https://x/y` <https://x/y> <!-- https://x/y -->", vec![]),
            ("[words](https://x/y) ![pic](https://x/y)", vec!["words"]),
            ("xhttps://x/y ftp://x/y https://", vec![]),
        ] {
            assert_eq!(linked(text), addresses, "{text:?}");
            if !text.contains(['*', '[', '`']) {
                assert_eq!(look(text), text, "punctuation and spaces stay");
            }
        }
    }

    #[test]
    fn a_picture_says_what_it_is_and_keeps_its_words_and_address() {
        for (text, shown) in [
            (
                "![Export](https://x/a.png)",
                "picture Export_(https://x/a.png)",
            ),
            ("![an *image*](/a.png)", "picture an /image/_(/a.png)"),
            ("**![a](/b)**", "picture <a>_(/b)"),
            ("![](/b)", "picture _(/b)"),
            ("![same](same)", "picture same_(same)"),
            ("[![a *b*](/c.png)](/d)", "picture a /b/_(/c.png)_(/d)"),
        ] {
            assert_eq!(look(text), shown, "{text:?}");
        }
        assert_eq!(
            look("![Export](https://x/a.png"),
            "![Export](https://x/a.png"
        );
    }

    #[test]
    fn a_footnotes_label_is_muted_and_its_words_are_read() {
        assert_eq!(look("[^1]: a **note**"), "{[^1]}: a <note>");
        assert_eq!(
            look("[^long]: *note* `code`"),
            "{[^long]}: /note/ {`}code{`}"
        );
        assert_eq!(look("[^1] and [a][b]"), "[^1] and [a][b]");
    }

    #[test]
    fn a_footnotes_comment_cannot_consume_the_next_source_line() {
        for prefix in ["", "> "] {
            let text = format!("{prefix}[^a]: note <!--\n{prefix}`@qa #62`\n{prefix}-->");
            assert_eq!(
                look(&text),
                format!("{prefix}{{[^a]}}: note <!--\n{prefix}{{`}}@qa #62{{`}}\n{prefix}-->")
            );
        }
        assert_eq!(
            look("[^a]: note <!-- *literal* --> **read**"),
            "{[^a]}: note <!-- *literal* --> <read>"
        );
    }

    #[test]
    fn a_link_that_says_its_address_shows_it_once() {
        assert_eq!(look("[https://a/b](https://a/b)."), "https://a/b.");
        assert_eq!(look("[/a/*b*](/a/*b*)"), "/a/*b*", "nothing read in it");
        assert_eq!(look("[a.b/](a.b)"), "a.b/_(a.b)", "only if it's the same");
    }

    #[test]
    fn what_only_looks_like_a_link_stays_as_written() {
        for text in [
            "[a](b)",
            "arr[0](f) and arr[0](f.g)",
            "[](https://x/y)",
            "[ ](https://x/y)",
            "[a]()",
            "[a] (https://x/y)",
            "[a](https://x/y",
            "[a](https://x\n/y)",
            "[a *b*][c]",
            "[^1] and [a]",
            "[a *b*]: https://x/*y*",
            "<https://x/*y*>",
            "`[a](/b",
        ] {
            assert_eq!(look(text), text, "{text:?}");
        }
        assert_eq!(look("![a [b](/c)](/d)"), "picture a [b](/c)_(/d)");
        assert_eq!(look("\\[a](/b)"), "[a](/b)");
        assert_eq!(look("[a [b](/c) d](/e)"), "[a b_(/c) d](/e)");
        assert_eq!(look("[note]: **read** it"), "[note]: <read> it");
    }
}
