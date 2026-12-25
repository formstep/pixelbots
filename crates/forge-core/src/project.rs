//! What a project may be called (spec §4.4, ADR 46). Its name stands where
//! a channel's, a card's (`#80`) and a bot's (`@qa`) do, so it's none of
//! those.

use crate::chat::EVERYONE;
use crate::config::Factory;
use crate::ids::Slug;

/// The most characters of what a project is about.
pub const MAX_ABOUT: usize = 2_000;

/// `name`, if a project of a factory with these bots may have it; that no
/// other has it already is the store's to say.
pub fn name(name: &str, factory: Option<&Factory>) -> Result<Slug, String> {
    let slug = Slug::new(name).map_err(|e| e.to_string())?;
    if slug.as_str() == EVERYONE {
        return Err(format!(
            "a project can't be called `{EVERYONE}`: that's the channel every bot is in"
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
            ("all", "that's the channel every bot is in"),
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
