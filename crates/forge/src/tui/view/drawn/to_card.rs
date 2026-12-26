//! A message that goes to a card, as you confirm it and once it's sent, from
//! the factory's chat, a bot's page and a project's page.

use super::rows;
use crate::tui::app::{App, Msg};
use crate::tui::keys::tests::{press, type_text};
use crate::tui::page_prompt::tests::PAGES;
use crate::tui::theme::Theme;
use crate::tui::to_card::tests::{ALL_COMES, at_bot, enter, in_chat, preview, sent};
use crate::tui::view::tests::buffer;
use ratatui::crossterm::event::KeyCode;

/// `name`'s page with a message for the card it's about, and that card.
fn written(name: &str) -> (App, u64) {
    match name {
        "the factory's chat" => (in_chat("all", "@developer take #61"), 61),
        "a bot's page" => (at_bot("developer", "take #61"), 61),
        _ => {
            let page = PAGES.iter().find(|(page, _, _)| *page == name);
            let mut app = page.expect("a page").1();
            press(&mut app, KeyCode::Tab);
            type_text(&mut app, "@developer take it");
            (app, 64)
        }
    }
}

#[test]
fn a_message_to_a_card_as_drawn() {
    for from in ["the factory's chat", "a bot's page", "a project"] {
        for comes in ALL_COMES {
            let (mut asked, card) = written(from);
            enter(&mut asked, preview(comes, card));
            let done = sent(written(from).0, comes, card);
            for (step, mut app) in [("as you confirm it", asked), ("once it's sent", done)] {
                for (width, height) in [(60, 20), (80, 24)] {
                    app.update(Msg::Resized { width, height });
                    for (t, colors) in [(Theme::color(), "color"), (Theme::plain(), "NO_COLOR")] {
                        let shown = rows(&buffer(&app, &t, width, height)).join("\n");
                        println!(
                            "\n== {from}, {comes:?}, {step}, {width}×{height}, {colors}\n\n{shown}"
                        );
                        assert!(shown.contains(&format!("#{card}")), "{from}, {step}");
                    }
                }
            }
        }
    }
}
