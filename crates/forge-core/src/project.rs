//! What a project may be called (spec §4.4, ADR 46), and what may be said of
//! what it's about.
//!
//! Its name stands where the lead's chat's (`all`), a card's (`#80`) and a
//! bot's (`@qa`) do, so it's none of those.

use crate::chat::LEAD_CHAT;
use crate::config::Factory;
use crate::ids::Slug;
use crate::text::{Lines, unseen};

/// The most characters of what a project is about.
pub const MAX_ABOUT: usize = 2_000;

/// `text` as what a project is about, which every run in it is told: trimmed,
/// and nothing in it that you wouldn't see. It may be nothing.
pub fn about(text: &str) -> Result<&str, String> {
    let text = text.trim();
    if text.chars().count() > MAX_ABOUT {
        return Err(format!(
            "what a project is about takes at most {MAX_ABOUT} characters"
        ));
    }
    if let Some(c) = unseen(text, Lines::Many) {
        return Err(format!(
            "what a project is about is plain text, and U+{:04X} in it isn't shown",
            u32::from(c)
        ));
    }
    Ok(text)
}

/// `name`, if a project of a factory with these bots may have it; that no
/// other has it already is the store's to say.
pub fn name(name: &str, factory: Option<&Factory>) -> Result<Slug, String> {
    let slug = Slug::new(name).map_err(|e| e.to_string())?;
    if slug.as_str() == LEAD_CHAT {
        return Err(format!(
            "a project can't be called `{LEAD_CHAT}`: Forge keeps the factory's chat under that name"
        ));
    }
    if factory.is_some_and(|f| f.bots.contains_key(&slug)) {
        return Err(format!(
            "a project can't be called `{slug}`: that's one of your bots"
        ));
    }
    Ok(slug)
}

/// The name of the project a factory begins with: its folder's, else the
/// factory's, else `main`.
pub fn first_name(folder: Option<&Slug>, factory: &Slug, loaded: Option<&Factory>) -> Slug {
    let mut names = folder.into_iter().chain([factory]);
    names
        .find_map(|as_named| name(as_named.as_str(), loaded).ok())
        .unwrap_or_else(|| Slug::new("main").expect("`main` is a slug"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::load_factory;

    #[test]
    fn a_project_is_called_nothing_else_that_has_a_name() {
        let dir = forge_testkit::temp_factory();
        let factory = load_factory(dir.path()).expect("it loads");
        let bot = factory.bots.keys().next().expect("a bot").to_string();
        for (called, why) in [
            ("all", "Forge keeps the factory's chat under that name"),
            (bot.as_str(), "that's one of your bots"),
            ("#80", "is not a valid id"),
            ("80", "is not a valid id"),
            ("@qa", "is not a valid id"),
            ("CSV export", "is not a valid id"),
            ("", "is not a valid id"),
        ] {
            let refused = name(called, Some(&factory)).expect_err(called);
            assert!(refused.contains(why), "{called}: {refused}");
        }
        let fits = name("csv-export", Some(&factory)).expect("a name");
        assert_eq!(fits.as_str(), "csv-export");
    }

    /// Every run in the project reads it, so you see all of it.
    #[test]
    fn what_a_project_is_about_is_plain_text_of_some_length() {
        for (text, kept) in [
            ("", ""),
            ("  The web shop. \n", "The web shop."),
            (
                "The web shop.\n\n- fast\n\t- small",
                "The web shop.\n\n- fast\n\t- small",
            ),
        ] {
            assert_eq!(about(text), Ok(kept));
        }
        about(&"é".repeat(MAX_ABOUT)).expect("just fits");
        about(&"é".repeat(MAX_ABOUT + 1)).expect_err("too long");
        for hidden in [
            "clear \u{1b}[2J the screen",
            "back\u{202e}wards",
            "zero\u{200b}width",
            "tag\u{e0041}letters",
            "soft\u{ad}hyphen",
            "nul\0",
            "over\rwritten",
        ] {
            about(hidden).expect_err(hidden);
        }
    }

    #[test]
    fn a_factory_begins_with_a_project_called_after_its_folder() {
        let slug = |s: &str| Slug::new(s).expect(s);
        let first =
            |folder: Option<&str>, id| first_name(folder.map(slug).as_ref(), &slug(id), None);
        assert_eq!(first(Some("shop"), "acme"), slug("shop"));
        assert_eq!(first(None, "acme"), slug("acme"));
        assert_eq!(first(Some("all"), "acme"), slug("acme"));
        assert_eq!(first(Some("all"), "all"), slug("main"));
    }
}
