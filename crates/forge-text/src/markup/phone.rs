//! What the iPhone app reads the same: its `Markup` in apps/ios is a port of
//! this module, and its test reads the fixture written here, beside the
//! terminal's own (docs/spec-ios.md §8.6, §8.9).

use super::{Block, Line, Look, Piece, Reply, Voice, read};
use std::fmt::Write as _;

/// One of each thing a message marks up, and what only looks like it.
const TEXTS: &[&str] = &[
    "",
    "**✓ Done** **“Export”** _two words_ __two words__ __init__ 2 * 3 *.rs",
    "\\*stars\\* \\# hash \\| pipe \\`ticks\\` \\! stays",
    "https://x/a_(b). [ref]: https://x/y",
    "![Export *button*](https://x/a.png)\n[^1]: a **note** `code`",
    "[^a]: note <!--\n`@qa #62`\n-->\n> [^a]: <!-- *literal* --> **read**",
    "A | B\n---|---\none<br>two | `three<br>four` \\<br>",
    "> A | B\n> ---|---\n> one<br>two | **three**",
    "1. - ~~~swift\n\t  let x = 1\n   \tline\n~~~",
    "> - ~~~\n> **code**\n> ~~~",
    "> > | A | B |\n> > |---|---|\n> > | `x` | **y** |",
    "- [ ] check\n  ```sh\n  cargo test\n  ```\n**after**",
    "- 1. ```\n     code\n     ```\nafter",
    "One line.\n\nAnother, with `code` and **bold**.\n",
    "# First\n## Second *one*\n### Third **b** c\n#61 #\n    # in",
    "---\n***\n___\n--\n    ---\n--- a",
    "> a **b**\n>> c\n> > d\n>\n>e",
    "> ```\n> **a**\n> ```\n> **b**\n> - x\n>   on",
    "- [x] done\n- [ ] open **b**\n  on\n1. one\n   - [X] two\n12) far",
    "- a\n\n  on\nnot\n  plain\n      code\n\tcode",
    "```rust\nfn main() {}\n  let a;\n```\nafter",
    "  ~~~ py title\n  a\n    b\n c\n  ~~~~",
    "```\nnever closed\n",
    "``` a`b\n```",
    "| Suite | Tests |\n|:--|--:|\n| unit | **214** |\n| a \\| b | `x | y` | more |\nafter",
    "  | a |\n  |:-:|\n  | [x](/y) |",
    "| a | b |\n|---|\n| c |",
    "|\n|",
    "Read [the plan](docs/plan.md) or [docs/a.md](docs/a.md), ![x](/y), [a][b], [a](b).",
    "[a [b](/c) d](/e) [ a](/b) [a](/b (c)) \\[a](/b)",
    "[a]: https://a.b\n[^1]: a note\n[a]: b\n[]: /a",
    "**bold** *it* ***both*** ~~gone~~ **a *b* c** **a *b***",
    "** a** *a * 2*3*4 a*b* (*a*) \"**a**\" ~a~ ****a****",
    "\\*a\\* \\`b` \\\\`c` \\é `a`` b` ``a ` b``",
    "é **ü** 👩\u{200d}💻 *日本* ①*a* a\u{a0}*b*",
    "<b>**a**</b> <a href=\"*\">*b*</a> a < b *c* > <https://a.b/*c*> <!-- *a* --> *d*",
    "<!-- one\n**two**\n--> **three**",
    "a <!-- one\ntwo --> *b*\n\na <!-- b\n\n--> *c*",
    "a\r\n**b**\r\n- c\r",
];

/// Parts of which a message can be made at random, to find what nobody
/// thought of.
const PARTS: &[&str] = &[
    "a",
    "b c",
    " ",
    " ",
    "  ",
    "\n",
    "\n",
    "\n\n",
    "*",
    "**",
    "***",
    "~~",
    "`",
    "``",
    "```",
    "~~~",
    "[",
    "]",
    "](",
    "(",
    ")",
    "/x",
    "[a](/b)",
    "![",
    "|",
    "| a | b |",
    "\n|---|:-:|\n",
    "- ",
    "1. ",
    "[x] ",
    "> ",
    "# ",
    "### ",
    "---",
    "\\",
    "<",
    ">",
    "<!--",
    "-->",
    "<b>",
    "é",
    "日",
    "\t",
    "    ",
    "\"",
    "'",
    ".",
    ":",
    "]: ",
];
const AT_RANDOM: usize = 300;

/// `count` messages of `PARTS`, the same ones each time.
fn at_random(count: usize) -> Vec<String> {
    let mut state = 145_u32;
    let mut next = |many: usize| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 16) as usize % many
    };
    let text = |_| {
        let long = 3 + next(16);
        (0..long).map(|_| PARTS[next(PARTS.len())]).collect()
    };
    (0..count).map(text).collect()
}

fn pieces(pieces: &[Piece]) -> String {
    let piece = |Piece { at, look }: &Piece| {
        let Look {
            voice,
            bold,
            italic,
            struck,
        } = look;
        let voice = match voice {
            Voice::Words => "words",
            Voice::Heading => "heading",
            Voice::Link => "link",
            Voice::Code => "code",
            Voice::Ticks => "ticks",
            Voice::Marker => "marker",
            Voice::Mark => "mark",
            Voice::Address => "address",
            Voice::Blank => "blank",
            Voice::Picture => "picture",
            Voice::Break => "break",
        };
        let mut said = format!("{voice} {}..{}", at.start, at.end);
        for (is, mark) in [(bold, " bold"), (italic, " italic"), (struck, " struck")] {
            said += if *is { mark } else { "" };
        }
        said
    };
    pieces.iter().map(piece).collect::<Vec<_>>().join(", ")
}

/// A block in words, which the app's test says of its own too.
fn said(block: &Block) -> String {
    match block {
        Block::Line(line) => {
            #[expect(
                clippy::unneeded_field_pattern,
                reason = "whether the app is told of a new field is decided here, not by `..`"
            )]
            let Line {
                quote,
                indent,
                hang,
                pieces: words,
                rule,
                // The pinned fixture says nothing of it.
                heading: _,
            } = line;
            let mut said = format!("line {indent} {hang}");
            if let Some(quote) = quote {
                write!(said, " quote {} {}", quote.indent, quote.levels).expect("a string");
            }
            if let Some(rule) = rule {
                write!(said, " {}", format!("{rule:?}").to_lowercase()).expect("a string");
            }
            format!("{said}: {}", pieces(words))
        }
        Block::Fence(fence) => {
            let code: Vec<String> = fence.code.iter().map(|at| format!("{at:?}")).collect();
            let closed = if fence.closing.is_some() {
                "closed"
            } else {
                "open"
            };
            let mut said = format!("fence {} {:?} {closed}", fence.indent, fence.language);
            if let Some(quote) = &fence.quote {
                write!(said, " quote {} {}", quote.indent, quote.levels).expect("a string");
            }
            if let Some(prefix) = &fence.prefix {
                write!(
                    said,
                    " prefix {}: {}",
                    prefix.indent,
                    pieces(&prefix.pieces)
                )
                .expect("a string");
            }
            format!("{said}: {}", code.join(", "))
        }
        Block::Table(table) => {
            let columns = format!("{:?}", table.columns).to_lowercase();
            let row = |cells: &Vec<Vec<Piece>>| {
                let cells: Vec<String> = cells.iter().map(|cell| pieces(cell)).collect();
                cells.join(" | ")
            };
            let rows: Vec<String> = table.rows.iter().map(row).collect();
            let head = row(&table.head);
            let mut said = format!("table {} {columns}", table.indent);
            if let Some(quote) = &table.quote {
                write!(said, " quote {} {}", quote.indent, quote.levels).expect("a string");
            }
            format!("{said}: {head} / {}", rows.join(" / "))
        }
    }
}

#[test]
fn reviewed_block_boundaries_have_an_additive_phone_fixture() {
    let texts = [
        "~~~sh | log\n---|---\n@qa #62\n~~~\n@lead #63",
        "| A |\n|---|\n> | `x @qa #62` | @lead #63",
        "| A |\n|---|\n> | A | B |\n> |---|---|\n> | `x @qa #62` | @lead #63 |",
    ];
    let cases: Vec<_> = texts.into_iter().map(|text| {
        let blocks = |reply| read(text, reply).iter().map(said).collect::<Vec<_>>();
        serde_json::json!({
            "text": text,
            "whole": blocks(Reply::Whole),
            "writing": blocks(Reply::Writing),
            "mentions": crate::mention_spans(text).into_iter().map(|(_, name)| name).collect::<Vec<_>>(),
            "cards": crate::card_spans(text).into_iter().map(|(_, number)| number).collect::<Vec<_>>(),
        })
    }).collect();
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../forge/tests/phone/markup-review.json"
    );
    forge_testkit::phone::fixture(file.as_ref(), &cases.into());
}

/// The examples forged's reading is tested with, for the app's test.
#[test]
fn the_iphone_app_finds_the_same_first_sentence() {
    let cases = forge_testkit::overview::FIRST_SENTENCES
        .iter()
        .map(|(text, sentence)| serde_json::json!({ "text": text, "sentence": sentence }));
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../forge/tests/phone/first-sentences.json"
    );
    forge_testkit::phone::fixture(file.as_ref(), &cases.collect());
}

#[test]
fn the_iphone_app_reads_a_message_the_same() {
    let given = TEXTS.iter().map(ToString::to_string);
    let cases = given.chain(at_random(AT_RANDOM)).map(|text| {
        let blocks = |reply| read(&text, reply).iter().map(said).collect::<Vec<_>>();
        serde_json::json!({
            "whole": blocks(Reply::Whole),
            "writing": blocks(Reply::Writing),
            "text": text,
        })
    });
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../forge/tests/phone/markup.json"
    );
    forge_testkit::phone::fixture(file.as_ref(), &cases.collect());
}

/// How many of the texts this crate is tested with are the app's too.
const ADDRESSED: usize = 900;

/// A page adds its card only when the message doesn't already name it.
#[test]
fn the_iphone_app_says_which_cards_a_text_names_the_same() {
    let fixed = [
        "#85abc",
        "run #85",
        "`#85`",
        "**#85**, (#86)",
        "#8 #85 #0",
        "a#85 #85-1 #85_",
    ];
    let texts = fixed.into_iter().map(String::from);
    let cases = texts
        .chain(forge_testkit::random::card_texts().take(ADDRESSED))
        .map(|text| {
            let found = crate::card_spans(&text);
            let cards: Vec<u64> = found.into_iter().map(|(_, n)| n).collect();
            serde_json::json!({ "text": text, "cards": cards })
        });
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../forge/tests/phone/cards.json"
    );
    forge_testkit::phone::fixture(file.as_ref(), &cases.collect());
}

/// What's written on a bot's page is for that bot unless it names another,
/// and the app says so before it's sent: it has to find the same names.
#[test]
fn the_iphone_app_names_a_pages_bot_the_same() {
    let cases = forge_testkit::random::card_texts()
        .take(ADDRESSED)
        .map(|text| {
            let text = text.trim();
            let whole = if !crate::mention_spans(text).is_empty() {
                text.to_string()
            } else if crate::code::prefix_on_own_line(text) {
                format!("@tester\n{text}")
            } else {
                format!("@tester {text}")
            };
            serde_json::json!({ "text": text, "whole": whole })
        });
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../forge/tests/phone/recipients.json"
    );
    forge_testkit::phone::fixture(file.as_ref(), &cases.collect());
}
