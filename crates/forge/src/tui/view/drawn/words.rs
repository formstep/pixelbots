//! A bot's words as drawn: whole however long, never passing for yours or
//! Forge's, and every card number in them opening its card.

use super::*;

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

/// What a draw of a long channel takes, as each reads every message again:
/// 200 and 2000 messages, all marked up and then all plain.
#[test]
#[ignore = "a measure, not a check: run it by its name, with --nocapture"]
fn the_time_a_long_channel_takes_to_draw() {
    const DRAWS: u32 = 20;
    let prose = "I read the test again and the retry races the timer. ".repeat(12);
    for (what, said) in [("marked up", MARKED), ("plain", prose.trim())] {
        for count in [200, 2000] {
            let mut app = app();
            for n in 1..=count {
                app.update(posted(n, &message(n, "all", "developer", "bot", said)));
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
    ------------------------------------------------------------------------------------------ |\n\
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
        let mark = divider(&drawn) + 4;
        let row_of = |words: &str| {
            let found = text.iter().position(|row| row.contains(words));
            let row =
                found.unwrap_or_else(|| panic!("no {words:?}, {colors}:\n{}", text.join("\n")));
            u16::try_from(row).unwrap()
        };
        let first = row_of("✢ developer 01:00") + 1;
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
            "✢ developer 01:00",
            "run      cargo test",
            "forge 01:00 · run #1",
            "developer wants to run a command it",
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
            let title = row_of("developer wants to run a command it");
            assert_eq!(drawn[(mark, title)].bg, panel);
            for y in first..=end {
                assert_ne!(drawn[(mark + 2, y)].bg, panel, "{}", text[usize::from(y)]);
            }
        }
    }
}

/// A card's number opens wherever it's written, and everything is in the
/// same place with color and without, which a click is read by.
#[test]
fn a_card_opens_wherever_a_message_names_it() {
    let words = format!(
        "**first #61 now**\n- listed #61\n  - `nested #61`\n{}wrapped #61\n```\n\tfenced #61\n```",
        "word ".repeat(14)
    );
    let before = ["first ", "listed ", "nested ", "wrapped ", "fenced "];
    assert_opens(&words, &before);
    let marked = format!(
        "# titled #61\n> quoted #61\n[linked #61](https://x/y#12)\n\
         | a | b |\n|---|--:|\n| x | celled #61 |\n\n\
         | c |\n|---|\n| stacked #61 {} |",
        "x".repeat(90)
    );
    let before = ["titled ", "quoted ", "linked ", "celled ", "stacked "];
    assert_opens(&marked, &before);
}

/// Whether a click on the `#61` after each of `before` in `said` opens it,
/// and one right before it doesn't.
fn assert_opens(said: &str, before: &[&str]) {
    use crate::tui::mouse::tests::click;
    for size in [(108, 50), (80, 40)] {
        let drawn = |t: &Theme| buffer(&chat(said, &[]), t, size.0, size.1);
        let (color, plain) = (drawn(&Theme::color()), drawn(&Theme::plain()));
        let words = |rows: Vec<String>| -> Vec<String> {
            let rows = rows.into_iter();
            // Without color, the sidebar's edge joins the rules it meets.
            rows.map(|row| row.replace(['│', '`'], " ").replace(['┬', '┴'], "─"))
                .map(|row| row.trim_end().to_string())
                .collect()
        };
        let plain = fielded(&chat(said, &[]), size, rows(&plain));
        assert_eq!(words(rows(&color)), words(plain), "{size:?}");
        for before in before {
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
                (app.screen, app.board.open)
            };
            assert_eq!(color[(x, y)].symbol(), "#", "{before}{size:?}");
            assert_eq!(clicked(x), (Screen::Board, Some(61)), "{before}{size:?}");
            assert_eq!(clicked(x - 1), (Screen::Chat, None), "{before}{size:?}");
        }
    }
}
