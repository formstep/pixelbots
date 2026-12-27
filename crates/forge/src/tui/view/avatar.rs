//! Bots' avatars (spec §17.2, §17.4): each bot is a spark of its own, a
//! center glyph and a hue no other bot of the team has, drawn on one line
//! in lists and as one cell left of its name over its messages. A bot's spark is always in its hue; while the bot works
//! it spins with the TUI's tick, and otherwise it's still. What a bot is
//! doing is in the shape as well, so one still frame without color says
//! it: dots either side for working, a badge for interrupted (`■`) or
//! queued (`…`), nothing for idle. A bot asking you has no badge: the
//! words beside it say so.
//!
//! The avatar is made from the bot's id; `bot.toml` doesn't set one.

use super::Theme;
use crate::tui::app::App;
use forge_proto::BotInfo;
#[cfg(test)]
use forge_proto::BotStatus;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// The centers a spark can have: one cell wide in every terminal (none
/// has an emoji form), and told apart without color.
const CENTERS: [char; 12] = ['✻', '✶', '✽', '✢', '❋', '✺', '✷', '❉', '✦', '✹', '✤', '❊'];

/// How many of the theme's hues sparks have, as on the iPhone. The rest are
/// for the faces that take their place.
const SPARK_HUES: usize = 6;

/// A working spark's frames, one a tick: it grows and shrinks as if it
/// spun. One cell wide each, none with an emoji form.
const SPIN: [char; 8] = ['✢', '✶', '✻', '✽', '✻', '✶', '✢', '·'];

/// What a working spark shows this tick.
fn spin(app: &App) -> char {
    SPIN[app.frame % SPIN.len()]
}

/// A one-line avatar and the space after it, in columns.
pub(super) const WIDTH: usize = 4;

/// What a bot's spark looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Look {
    pub center: char,
    /// Which of the theme's bot hues it has.
    pub hue: usize,
}

/// FNV-1a: the same number for an id on every Mac and in every version,
/// so a bot keeps its spark.
fn hash(id: &str) -> usize {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in id.bytes() {
        h ^= u64::from(byte);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    usize::try_from(h % 1_000_003).unwrap_or(0)
}

/// The first of `count` places from `start` on that `taken` leaves free;
/// `start` itself when none is.
fn free(start: usize, count: usize, taken: &[usize]) -> usize {
    (0..count)
        .map(|step| (start + step) % count)
        .find(|place| !taken.contains(place))
        .unwrap_or(start % count)
}

/// The look of the bot `id` among `bots`: from its id, moved on to the
/// next free center and hue when an earlier bot of the team has them.
pub(super) fn look(bots: &[BotInfo], id: &str) -> Option<Look> {
    let hues = SPARK_HUES;
    let (mut centers, mut tints) = (Vec::new(), Vec::new());
    for bot in bots {
        let h = hash(&bot.id);
        let center = free(h % CENTERS.len(), CENTERS.len(), &centers);
        let hue = free((h / CENTERS.len()) % hues, hues, &tints);
        if bot.id == id {
            return Some(Look {
                center: CENTERS[center],
                hue,
            });
        }
        centers.push(center);
        tints.push(hue);
    }
    None
}

/// The style of a bot's name and of its spark when it's lit.
pub(super) fn hue(app: &App, t: &Theme, id: &str) -> Style {
    look(&app.bots, id).map_or(t.muted, |l| t.bots[l.hue])
}

/// A bot's avatar on one line, three cells: what it's doing is in its
/// shape and its color. A bot the factory no longer has is a grey dot. No
/// screen here says it so any more; the iPhone app does, and its test reads
/// what this draws.
#[cfg(test)]
pub(super) fn line(app: &App, t: &Theme, id: &str) -> Vec<Span<'static>> {
    let bot = app.bots.iter().find(|b| b.id == id);
    let Some((bot, look)) = bot.zip(look(&app.bots, id)) else {
        return vec![Span::styled(" · ", t.muted)];
    };
    let lit = t.bots[look.hue];
    if bot.status == BotStatus::Running {
        return vec![
            Span::styled("·", lit),
            Span::styled(spin(app).to_string(), lit.add_modifier(Modifier::BOLD)),
            Span::styled("·", lit),
        ];
    }
    let shown = forge::glyphs::bot(bot.status);
    let badge = match shown.badge {
        Some(badge) => Span::styled(badge.to_string(), t.tone(shown.tone)),
        None => Span::styled(" ", lit),
    };
    vec![Span::styled(format!(" {}", look.center), lit), badge]
}

/// A bot's spark in one cell, left of its name: still, in its hue. A bot
/// the factory no longer has is a grey dot.
pub(super) fn mark(app: &App, t: &Theme, id: &str) -> Span<'static> {
    match look(&app.bots, id) {
        Some(look) => Span::styled(look.center.to_string(), lit(t, look)),
        None => Span::styled("·", t.muted),
    }
}

/// A bot's face where it stands still whatever the bot does: three cells,
/// with its spark in the middle one.
pub(super) fn face(app: &App, t: &Theme, id: &str) -> Vec<Span<'static>> {
    vec![Span::raw(" "), mark(app, t, id), Span::raw(" ")]
}

/// The same of a bot at work, as over the reply it's writing now: spinning
/// with the tick, as a working one does in lists.
pub(super) fn mark_writing(app: &App, t: &Theme, id: &str) -> Span<'static> {
    let style = look(&app.bots, id).map_or(t.muted, |look| lit(t, look));
    Span::styled(spin(app).to_string(), style)
}

/// A spark's own style: its bot's hue, bold.
fn lit(t: &Theme, look: Look) -> Style {
    t.bots[look.hue].add_modifier(Modifier::BOLD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

    fn bot(id: &str, status: BotStatus) -> BotInfo {
        BotInfo {
            id: id.into(),
            name: id.into(),
            description: String::new(),
            face: forge_proto::Face { shape: 0, hue: 0 },
            status,
            run: None,
            card: None,
            notes: 0,
        }
    }

    fn team(ids: &[&str]) -> Vec<BotInfo> {
        ids.iter().map(|id| bot(id, BotStatus::Idle)).collect()
    }

    fn text(spans: &[Span<'_>]) -> String {
        spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn every_bot_of_a_team_has_a_center_of_its_own_and_keeps_it() {
        let ids = [
            "lead",
            "domain-expert",
            "designer",
            "developer",
            "qa",
            "reviewer",
            "ops",
            "retro-bot",
            "writer",
            "support",
            "release",
            "security",
        ];
        let bots = team(&ids);
        let mut centers: Vec<char> = ids
            .iter()
            .map(|id| look(&bots, id).unwrap().center)
            .collect();
        assert_eq!(look(&bots, "qa"), look(&bots, "qa"), "the same each time");
        centers.sort_unstable();
        centers.dedup();
        assert_eq!(centers.len(), ids.len(), "no two bots share a center");
        let six: Vec<usize> = ids[..SPARK_HUES]
            .iter()
            .map(|id| look(&bots, id).unwrap().hue)
            .collect();
        let mut hues = six.clone();
        hues.sort_unstable();
        hues.dedup();
        assert_eq!(hues.len(), six.len(), "nor a hue, while there are hues");
        assert_eq!(look(&bots, "ghost"), None);
        // A bot alone has what its id gives it, whoever joins after it.
        let alone = look(&team(&["developer"]), "developer");
        assert_eq!(look(&team(&["developer", "qa"]), "developer"), alone);
    }

    /// What the iPhone app works out too, in `ForgeText`: its test reads
    /// this (docs/spec-ios.md §8.9).
    #[test]
    fn the_iphone_app_gives_each_bot_the_same_spark() {
        use serde_json::json;
        let many: Vec<String> = (1..=14).map(|n| format!("bot-{n}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let teams = [
            &["lead", "developer", "designer", "reviewer", "qa", "ops"][..],
            &["ops", "qa", "reviewer", "designer", "developer", "lead"],
            &["developer"],
            &["ünï-çode", ""],
            &many,
        ];
        let teams = teams.map(|ids| {
            let bots = team(ids);
            let looks = ids.iter().map(|id| {
                let look = look(&bots, id).unwrap();
                json!({ "bot": id, "center": look.center, "hue": look.hue })
            });
            looks.collect::<serde_json::Value>()
        });
        let mut app = App::default();
        let avatars = [
            BotStatus::Idle,
            BotStatus::Queued,
            BotStatus::Running,
            BotStatus::Waiting,
            BotStatus::Interrupted,
        ]
        .map(|status| {
            app.bots = vec![bot("developer", status)];
            let shown = text(&line(&app, &Theme::plain(), "developer"));
            json!({ "status": status, "shown": shown })
        });
        let gone = text(&line(&app, &Theme::plain(), "ghost"));
        let now = json!({ "teams": teams, "spin": SPIN, "avatars": avatars, "gone": gone });
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/phone/sparks.json");
        forge_testkit::phone::fixture(file.as_ref(), &now);
    }

    #[test]
    fn every_glyph_is_one_cell_wide() {
        for c in CENTERS.iter().chain(&SPIN).chain(&['■', '…']) {
            assert_eq!(c.width(), Some(1), "{c}");
        }
        let mut app = App::default();
        app.bots = vec![bot("developer", BotStatus::Running)];
        for frame in 0..SPIN.len() {
            app.frame = frame;
            for id in ["developer", "ghost"] {
                for mark in [mark, mark_writing] {
                    let shown = mark(&app, &Theme::plain(), id);
                    assert_eq!(shown.content.width(), 1, "{:?}", shown.content);
                }
            }
        }
    }

    #[test]
    fn a_still_frame_without_color_says_what_the_bot_is_doing() {
        let mut app = App::default();
        let plain = Theme::plain();
        let mut shapes = Vec::new();
        for status in [
            BotStatus::Idle,
            BotStatus::Queued,
            BotStatus::Waiting,
            BotStatus::Interrupted,
        ] {
            app.bots = vec![bot("developer", status)];
            let center = look(&app.bots, "developer").unwrap().center;
            let shown = text(&line(&app, &plain, "developer"));
            assert_eq!(shown.width(), 3, "{shown:?}");
            shapes.push(shown.replace(center, "*"));
        }
        assert_eq!(shapes, [" * ", " *…", " * ", " *■"]);
        app.bots = vec![bot("developer", BotStatus::Running)];
        let mut frames = Vec::new();
        for frame in 0..SPIN.len() {
            app.frame = frame;
            let shown = text(&line(&app, &plain, "developer"));
            assert!(
                shown.starts_with('·') && shown.ends_with('·'),
                "frame {frame} says it's working: {shown:?}"
            );
            frames.push(shown);
        }
        frames.dedup();
        assert!(frames.len() > 2, "it spins: {frames:?}");
    }

    #[test]
    fn a_bot_is_in_its_hue_working_or_not() {
        let t = Theme::color();
        let mut app = App::default();
        for status in [BotStatus::Running, BotStatus::Idle] {
            app.bots = vec![bot("developer", status)];
            let hue = t.bots[look(&app.bots, "developer").unwrap().hue];
            assert!(
                line(&app, &t, "developer")
                    .iter()
                    .all(|s| s.style.fg == hue.fg),
                "{status:?}"
            );
        }
        app.bots = vec![bot("developer", BotStatus::Interrupted)];
        let hue = t.bots[look(&app.bots, "developer").unwrap().hue];
        let shown = line(&app, &t, "developer");
        assert_eq!(shown[0].style.fg, hue.fg, "the spark keeps its hue");
        assert_eq!(shown[1].style.fg, t.bad.fg, "the badge has its own");
    }

    #[test]
    fn the_spark_over_a_reply_being_written_turns_with_the_tick() {
        let mut app = App::default();
        app.bots = vec![bot("developer", BotStatus::Running)];
        let t = Theme::color();
        let look = look(&app.bots, "developer").unwrap();
        let still = mark(&app, &t, "developer");
        assert_eq!(still.content, look.center.to_string(), "its own spark");
        assert_eq!(still.style.fg, t.bots[look.hue].fg, "in its hue");
        let first = mark_writing(&app, &t, "developer");
        app.frame = 2;
        let later = mark_writing(&app, &t, "developer");
        assert_ne!(first.content, later.content, "it moves");
        assert_eq!(later.style.fg, t.bots[look.hue].fg, "in its hue still");
        assert_eq!(
            mark(&app, &t, "developer"),
            still,
            "a stored message's doesn't"
        );
        assert_eq!(text(&line(&app, &t, "ghost")), " · ");
        let gone = mark(&app, &t, "ghost");
        assert_eq!((gone.content.as_ref(), gone.style), ("·", t.muted));
    }
}
