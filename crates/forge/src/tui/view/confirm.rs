//! The line that confirms the runs a message with @mentions would start
//! (spec §6.2): `starts developer · ⏎ start · esc edit`. With the chat's
//! details on (spec §17.1) it also gives each bot's model and marks a bot
//! that isn't in the open channel. Under a page it says when a run would be
//! the card's own, as the page, and not you, named the card. It doesn't
//! decide which runs start: forged's preview does.

use super::Theme;
use crate::tui::app::App;
use crate::tui::view::text::tail_cut;
use forge::columns::wide;
use forge::text::clean;
use ratatui::text::{Line, Span};

/// How much a confirm line says beyond each bot's id.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Detail {
    /// Each bot's model, and a bot outside the channel marked with why
    /// that matters: it reads only your message.
    Full,
    NoWhy,
    NoModels,
    /// The ids, the outsiders' marks and the cards, without the keys.
    Marked,
    /// The ids, another project than the default one and the keys: the line
    /// with the chat's details off.
    Folded,
    /// The ids alone.
    Ids,
}

/// With details on, from the most to the least: what gives way as the room
/// shrinks, in order, is why the mark matters, then each bot's model, then
/// the keys. The first that fits is shown.
const SHOWN: [Detail; 4] = [
    Detail::Full,
    Detail::NoWhy,
    Detail::NoModels,
    Detail::Marked,
];

/// With details off: each bot's id, its project if it's another than the
/// default one and the keys, then the ids alone.
const FOLDED: [Detail; 2] = [Detail::Folded, Detail::Ids];

/// Under a page with details off. The keys go before the card does: the
/// footer has them too, and a run that's the card's own moves the card.
const UNDER_A_PAGE: [Detail; 3] = [Detail::NoModels, Detail::Marked, Detail::Ids];

impl Detail {
    fn why(self) -> bool {
        self == Self::Full
    }

    fn models(self) -> bool {
        matches!(self, Self::Full | Self::NoWhy)
    }

    /// Marks a bot that isn't in the open channel, and names the card a run
    /// would be the own run of.
    fn marks(self) -> bool {
        matches!(
            self,
            Self::Full | Self::NoWhy | Self::NoModels | Self::Marked
        )
    }

    /// Names the project a run would work in, where it isn't the default
    /// one: it reads and changes the files there.
    fn project(self) -> bool {
        self != Self::Ids
    }

    /// Shows the keys that act on the line.
    fn keys(self) -> bool {
        !matches!(self, Self::Marked | Self::Ids)
    }
}

/// The runs a message with @mentions would start, to confirm, dropping
/// detail to fit `width` columns (see [`SHOWN`] and [`FOLDED`]); only when
/// even the least doesn't fit is it cut, ending with `…`.
pub(super) fn line(app: &App, t: &Theme, width: usize) -> Option<Line<'static>> {
    let runs = app.composer.runs()?;
    let here = app.members_here();
    let outside = |bot: &str| here.as_ref().is_some_and(|m| !m.iter().any(|b| b == bot));
    let place = match app.current.strip_prefix('@') {
        Some(bot) => format!("your chat with {}", clean(bot)),
        None => format!("#{}", clean(&app.current)),
    };
    let from_page = app.has_page_prompt();
    let who = |d: Detail| -> String {
        let named: Vec<String> = runs
            .iter()
            .map(|r| {
                let mut notes: Vec<String> = Vec::new();
                if d.models() {
                    notes.extend(r.model.iter().cloned());
                }
                if d.marks() && outside(&r.bot) {
                    notes.push(if d.why() {
                        format!("not in {place}: reads only your message")
                    } else {
                        format!("not in {place}")
                    });
                }
                let mut who = r.bot.clone();
                if !notes.is_empty() {
                    who = format!("{who} ({})", notes.join("; "));
                }
                if let Some(card) = r.card.filter(|_| from_page && d.marks()) {
                    who = format!("{who} on #{card} as its run");
                }
                match r.project.as_ref().filter(|_| d.project()) {
                    Some(project) => format!("{who} in {}", clean(project)),
                    None => who,
                }
            })
            .collect();
        named.join(", ")
    };
    let keys = [
        Span::styled(" · ", t.muted),
        Span::styled("⏎", t.strong),
        Span::styled(" start · ", t.muted),
        Span::styled("esc", t.strong),
        Span::styled(" edit", t.muted),
    ];
    let starts = Span::styled("starts ", t.muted);
    let keys_wide: usize = keys.iter().map(|s| wide(&s.content)).sum();
    let room = |d: Detail| {
        let keys = if d.keys() { keys_wide } else { 0 };
        width.saturating_sub(wide(&starts.content) + keys)
    };
    let ladder: &[Detail] = if app.details.shows(app.screen) {
        &SHOWN
    } else if from_page {
        &UNDER_A_PAGE
    } else {
        &FOLDED
    };
    let fits = ladder
        .iter()
        .map(|d| (*d, who(*d)))
        .find(|(d, text)| wide(text) <= room(*d));
    let (detail, text) = fits.unwrap_or_else(|| {
        let least = *ladder.last().expect("a ladder has a rung");
        (least, tail_cut(&who(least), room(least)))
    });
    let mut spans = vec![starts, Span::styled(text, t.accent)];
    if detail.keys() {
        spans.extend(keys);
    }
    Some(Line::from(spans))
}

#[cfg(test)]
mod tests {
    use crate::tui::app::{App, Msg};
    use crate::tui::composer::Outgoing;
    use crate::tui::keys::tests::{confirm, planned};
    use crate::tui::view::tests::{app, screen};
    use forge_proto::{ChannelInfo, PlannedRun};

    fn channel(name: &str, members: &[&str]) -> ChannelInfo {
        ChannelInfo {
            name: name.into(),
            members: members.iter().map(ToString::to_string).collect(),
            default_bot: None,
            instructions: None,
        }
    }

    /// The drawn confirm line, from its `starts` on.
    fn line_of(app: &App, width: u16) -> String {
        let text = screen(app, width, 24);
        let line = text
            .lines()
            .find_map(|l| l.find("starts developer").map(|at| &l[at..]))
            .unwrap_or_else(|| panic!("no confirm line in\n{text}"));
        // It's on the rule over the prompt, which goes on after it.
        line.trim_end_matches('─').trim_end().to_string()
    }

    #[test]
    fn the_confirm_line_marks_a_bot_that_isnt_in_the_channel() {
        let mut app = app();
        app.update(Msg::Channels(vec![
            channel("all", &[]),
            channel("reviews", &["qa"]),
        ]));
        app.switch_details();
        app.open("reviews");
        app.composer = "@developer look".into();
        confirm(&mut app, &["developer"]);
        let text = screen(&app, 140, 24);
        assert!(
            text.contains(
                "starts developer (sonnet; not in #reviews: reads only your message) \
                 · ⏎ start · esc edit"
            ),
            "{text}"
        );

        app.composer = "@developer @qa look".into();
        confirm(&mut app, &["developer", "qa"]);
        let text = screen(&app, 140, 24);
        assert!(
            text.contains(
                "starts developer (sonnet; not in #reviews: reads only your message), \
                 qa (sonnet) · ⏎ start · esc edit"
            ),
            "{text}"
        );
        let text = screen(&app, 100, 24);
        assert!(
            text.contains(
                "starts developer (sonnet; not in #reviews), qa (sonnet) · ⏎ start · esc edit"
            ),
            "the why gives way first: {text}"
        );

        app.open("all");
        app.composer = "@developer look".into();
        confirm(&mut app, &["developer"]);
        let text = screen(&app, 140, 24);
        assert!(
            text.contains("starts developer (sonnet) · ⏎ start"),
            "{text}"
        );
        assert!(!text.contains("not in"), "every bot is in #all: {text}");
    }

    /// Its work changes the files of another project than usual.
    #[test]
    fn the_confirm_line_names_the_project_when_it_isnt_the_default_one() {
        let mut app = app();
        app.composer = "@developer fix it like #12".into();
        confirm(&mut app, &["developer"]);
        assert_eq!(line_of(&app, 80), "starts developer · ⏎ start · esc edit");
        let message = Outgoing::in_chat("all", "@developer fix it like #12");
        let run = PlannedRun {
            project: Some("shop".into()),
            ..planned("developer")
        };
        app.composer.unconfirm();
        app.composer.confirm(message, vec![run]);
        assert_eq!(
            line_of(&app, 80),
            "starts developer in shop · ⏎ start · esc edit"
        );
        app.switch_details();
        assert_eq!(
            line_of(&app, 80),
            "starts developer (sonnet) in shop · ⏎ start · esc edit"
        );
    }

    #[test]
    fn at_80_by_24_the_confirm_line_names_every_bot_and_marks_the_outsider() {
        let mut app = app();
        app.update(Msg::Channels(vec![channel("reviews", &["qa"])]));
        app.switch_details();
        app.open("reviews");
        app.composer = "@developer @qa look".into();
        confirm(&mut app, &["developer", "qa"]);
        let line = line_of(&app, 80);
        assert!(
            line.contains("starts developer (not in #reviews), qa"),
            "both ids and developer's mark show: {line}"
        );
        assert!(
            !line.contains("sonnet"),
            "the models give way before the ids: {line}"
        );
        assert!(!line.contains('…'), "nothing is cut: {line}");
    }

    #[test]
    fn with_details_off_the_confirm_line_names_the_bots_and_the_keys_alone() {
        let mut app = app();
        app.update(Msg::Channels(vec![channel("reviews", &["qa"])]));
        app.open("reviews");
        app.composer = "@developer @qa look".into();
        confirm(&mut app, &["developer", "qa"]);
        for width in [80, 140] {
            assert_eq!(
                line_of(&app, width),
                "starts developer, qa · ⏎ start · esc edit",
                "no model, no channel note at {width}"
            );
        }
        app.switch_details();
        assert_eq!(
            line_of(&app, 100),
            "starts developer (sonnet; not in #reviews), qa (sonnet) · ⏎ start · esc edit",
            "/details shows them"
        );
    }
}
