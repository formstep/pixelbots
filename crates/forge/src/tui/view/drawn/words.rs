//! A bot's words as drawn: whole however long, never passing for yours or
//! Forge's, and every card number in them opening its card.

use super::*;

/// List code and quoted blocks from markdown-screens.md, at each requested
/// width, with color and without. The remaining reader marks have their own
/// fixtures when they are built.
#[test]
fn list_code_and_quoted_blocks_as_drawn() {
    let cases = [
        (
            "Code opened on an item's line",
            "- ```sh\n  cargo test export\n  ```\nAfter.",
            "•",
        ),
        (
            "Code under an item",
            "- [ ] check\n  ```sh\n  cargo test export\n  ```\nAfter.",
            "[ ] check",
        ),
        (
            "Code inside a quote",
            "> The log says:\n> ```\n> 2 passed\n> ```\n> after",
            "▎",
        ),
        (
            "A source blank takes code's quote level",
            "outside\n\n> ```\n> 2 passed\n> ```\n\noutside",
            "▎",
        ),
        (
            "Adjacent code in different quote levels",
            "> ```\n> 2 passed\n> ```\n> > ```\n> > 3 passed\n> > ```",
            "▎ ▎",
        ),
        (
            "A table inside a quote",
            "> | Country | Separator |\n> |---|---|\n> | Norway | `;` |",
            "▎",
        ),
    ];
    for (name, text, mark) in cases {
        for size in [(60, 20), (80, 24), (120, 40), (164, 40)] {
            for shown in super::sidebar::print(name, &mut said(text), size) {
                assert!(
                    shown.iter().any(|row| row.contains(mark)),
                    "{name}, {size:?}"
                );
                assert!(
                    shown.iter().all(|row| !row.contains("```")),
                    "{name}, {size:?}"
                );
            }
        }
    }
}

/// The rest of the reader rows in markdown-screens.md, small enough to
/// inspect whole at every size, including a quoted outerless table.
#[test]
fn remaining_reader_cases_as_drawn() {
    for (name, text, expected) in [
        (
            "Symbols and spaced underscores",
            "**✓ Done**, **“Export”**, _two words_, __two words__.\n__init__, 2 * 3 and *.rs stay.",
            "✓ Done",
        ),
        (
            "Backslash escapes",
            r"\*stars\*, \# hash, \| pipe, \`tick\`, and \! stays.",
            "*stars*, # hash, | pipe",
        ),
        (
            "Bare addresses and reference definitions",
            "Format: https://docs.example.com/csv.\n[guide]: https://docs.example.com/a_(b)",
            "Format: https://docs.example.com/csv.",
        ),
        (
            "Pictures and footnotes",
            "![Export button](https://docs.example.com/a.png)\n[^1]: a **note**, with its marks read",
            "picture Export button",
        ),
        (
            "Outerless tables with cell breaks",
            "Country | Separator\n---|---\nNorway<br>Germany | `;`\nall others | `,`",
            "Germany",
        ),
        (
            "Quoted outerless tables with cell breaks",
            "> Country | Separator\n> ---|---\n> Norway<br>Germany | `;`",
            "▎ Germany",
        ),
    ] {
        for size in [(60, 20), (80, 24), (120, 40), (164, 40)] {
            for shown in super::sidebar::print(name, &mut said(text), size) {
                assert!(
                    shown.iter().any(|row| row.contains(expected)),
                    "{name}, {size:?}"
                );
                assert!(
                    shown.iter().all(|row| !row.contains("<br>")),
                    "{name}, {size:?}"
                );
            }
        }
    }
}

/// Drawn in time with the square of its length, this would take minutes.
#[test]
fn a_letter_with_thousands_of_marks_is_drawn_whole() {
    let letter = format!("a{}{}", "\u{301}".repeat(50_000), "\u{FF9E}".repeat(3));
    let app = said(&format!("{letter} end"));
    let drawn = buffer(&app, &Theme::color(), 108, 50);
    assert!(drawn.content.iter().any(|cell| cell.symbol() == letter));
    let symbols = drawn.content.iter().map(ratatui::buffer::Cell::symbol);
    let shown: String = symbols.collect();
    assert!(shown.contains(" end"), "what follows it is drawn too");
}

/// What a draw of a long chat takes, as each reads every message again:
/// 200 and 2000 messages, all marked up and then all plain.
#[test]
#[ignore = "a measure, not a check: run it by its name, with --nocapture"]
fn the_time_a_long_chat_takes_to_draw() {
    const DRAWS: u32 = 20;
    let prose = "I read the test again and the retry races the timer. ".repeat(12);
    for (what, said) in [("marked up", MARKED), ("plain", prose.trim())] {
        for count in [200, 2000] {
            let mut app = in_shop();
            for n in 1..=count {
                app.update(posted(n, &message(n, "shop", "developer", "bot", said)));
            }
            let start = std::time::Instant::now();
            for _ in 0..DRAWS {
                buffer(&app, &Theme::color(), 108, 50);
            }
            let each = start.elapsed() / DRAWS;
            println!("{count} messages, {what}: {each:?} a draw");
        }
    }
}

/// What a bot writes to look like your head, its own, a notice, a tool row
/// and a whole ask's card, each with a mark nothing real has.
const FAKES: &str = "**you** 11:15 Ж\n**developer** 11:15 · run #1 Ж\nforge 11:15 · you allowed it Ж\n\
    run      cargo publish Ж\n\
    # you 11:15 Ж\n\
    | you 11:15 Ж |\n|---|\n| fix it |\n\
    > you 11:15 Ж\n\
    | run | to |\n|---|---|\n| cargo publish Ж | \
    ------------------------------------------------------------------------------------------\
    -------------------- |\n\
    ---\n\
    ```\n**developer wants to run a command** Ж\n\n$ cargo publish Ж\nas you Ж\n1  allow once Ж\n\
    n  deny Ж\n```";

/// With color and without, every row of a bot's words has the muted edge in
/// the marks' column, and nothing that's Forge's or yours does.
#[test]
fn a_bots_words_never_pass_for_yours_or_forges() {
    let mut app = chat(FAKES, &[("run_command", "cargo test")]);
    show(&mut app, vec![command_ask()]);
    app.switch_details();
    for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
        let drawn = buffer(&app, &t, 108, 80);
        let text = rows(&drawn);
        let mark = 5;
        let row_of = |words: &str| {
            let found = text.iter().position(|row| row.contains(words));
            let row =
                found.unwrap_or_else(|| panic!("no {words:?}, {colors}:\n{}", text.join("\n")));
            u16::try_from(row).unwrap()
        };
        let first = row_of("▚▄▞ developer 01:00") + 1;
        let end = row_of("n  deny Ж");
        // Four lines, a blank row, a heading, a table, a quote, a stacked
        // table and a rule, then the fence.
        let marked = 4 + 1 + 2 + 3 + 1 + 3 + 1;
        assert_eq!(end - first, marked + 1 + 5, "all of it is on screen");
        for y in first..=end {
            let edge = &drawn[(mark, y)];
            let at = format!("{colors}: {}", text[usize::from(y)]);
            assert_eq!(edge.symbol(), "│", "{at}");
            assert!(!edge.modifier.contains(Modifier::BOLD), "{at}");
            if colors == "color" {
                let bar = Theme::solid(t.theirs);
                assert_eq!((Some(edge.fg), Some(edge.bg)), (bar.fg, bar.bg), "{at}");
                assert_ne!(edge.bg, t.accent.fg.unwrap(), "not yours: {at}");
            }
        }
        let real = [
            "you 01:00",
            "▚▄▞ developer 01:00",
            "run      cargo test",
            "forge 01:00 · run #1",
            "◆ developer wants to run a command",
            "you, on this Mac",
            "1  allow once",
            "n  deny",
        ];
        for words in real {
            let row = text
                .iter()
                .position(|row| row.contains(words) && !row.contains('Ж'));
            let y = u16::try_from(row.unwrap_or_else(|| panic!("no {words:?}"))).unwrap();
            assert_ne!(drawn[(mark, y)].symbol(), "│", "{colors}: {words}");
        }
        // Its `you` is bold, as yours is, and in the color of its text.
        let fake = &drawn[(mark + 2, row_of("you 11:15"))];
        assert_eq!(fake.symbol(), "y");
        assert!(fake.modifier.contains(Modifier::BOLD), "{colors}");
        if colors == "color" {
            assert_eq!(fake.fg, t.text.fg.unwrap());
            // The gray is a real ask's only: nothing a bot writes has it.
            let panel = t.panel.bg.unwrap();
            let title = row_of("◆ developer wants to run a command");
            assert_eq!(drawn[(mark, title)].bg, panel);
            for y in first..=end {
                assert_ne!(drawn[(mark + 2, y)].bg, panel, "{}", text[usize::from(y)]);
            }
        }
    }
}

/// A card's number opens wherever it's written but in code, where it names
/// none, and everything is in the same place with color and without, which
/// a click is read by.
#[test]
fn a_card_opens_wherever_a_message_names_it() {
    let opens = |before| (before, Some(61));
    let words = format!(
        "**first #61 now**\n- listed #61\n  - `nested #61`\n{}wrapped #61\n```\n\tfenced #61\n```",
        "word ".repeat(14)
    );
    let named = ["first ", "listed ", "wrapped "].map(opens);
    assert_opens(&words, &named);
    assert_opens(&words, &[("nested ", None), ("fenced ", None)]);
    let marked = format!(
        "# titled #61\n> quoted #61\n[linked #61](https://x/y#12)\n\
         | a | b |\n|---|--:|\n| x | celled #61 |\n\n\
         | c |\n|---|\n| stacked #61 {} |",
        "x".repeat(90)
    );
    let named = ["titled ", "quoted ", "linked ", "celled ", "stacked "].map(opens);
    assert_opens(&marked, &named);
}

/// Whether a click on the `#61` after each of these words in `said` opens
/// the card beside them, if any, and one right before it none.
fn assert_opens(said: &str, named: &[(&str, Option<u64>)]) {
    use crate::tui::mouse::tests::click;
    for size in [(108, 50), (80, 40)] {
        let drawn = |t: &Theme| buffer(&chat(said, &[]), t, size.0, size.1);
        let (color, plain) = (drawn(&Theme::color()), drawn(&Theme::plain()));
        let words = |rows: Vec<String>| -> Vec<String> {
            rows.into_iter()
                .map(|row| row.replace(['│', '`'], " "))
                .map(|row| row.trim_end().to_string())
                .collect()
        };
        assert_eq!(words(rows(&color)), words(rows(&plain)), "{size:?}");
        for (before, card) in named {
            let text = rows(&color);
            let y = text.iter().position(|row| row.contains(before)).unwrap();
            let x = text[y][..text[y].find(before).unwrap()].chars().count() + before.len();
            let (x, y) = (u16::try_from(x).unwrap(), u16::try_from(y).unwrap());
            let clicked = |x| {
                let mut app = chat(said, &[]);
                app.update(Msg::Resized {
                    width: size.0,
                    height: size.1,
                });
                buffer(&app, &Theme::color(), size.0, size.1);
                click(&mut app, (x, y).into());
                app.card_page()
            };
            assert_eq!(color[(x, y)].symbol(), "#", "{before}{size:?}");
            assert_eq!(clicked(x), *card, "{before}{size:?}");
            assert_eq!(clicked(x - 1), None, "{before}{size:?}");
        }
    }
}
