//! Bots' avatars (spec §17.2, §17.4): each bot is a spark of its own, a
//! center glyph and a hue no other bot of the team has, drawn on one line
//! in lists and in a rounded tile three lines high beside its messages
//! (straight box lines, which join in every terminal font, where diagonal
//! ones don't). A bot's spark is always in its hue; while the bot works
//! it spins with the TUI's tick, and otherwise it's still. What a bot is
//! doing is in the shape as well, so one still frame without color says
//! it: dots either side for working, a badge for asking you (`◆`),
//! interrupted (`■`) or queued (`…`), nothing for idle.
//!
//! The avatar is made from the bot's id; `bot.toml` doesn't set one.

use super::Theme;
use crate::tui::app::App;
use forge_proto::{BotInfo, BotStatus};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// The centers a spark can have: one cell wide in every terminal (none
/// has an emoji form), and told apart without color.
const CENTERS: [char; 12] = ['✻', '✶', '✽', '✢', '❋', '✺', '✷', '❉', '✦', '✹', '✤', '❊'];

/// A working spark's frames, one a tick: it grows and shrinks as if it
/// spun. One cell wide each, none with an emoji form.
const SPIN: [char; 8] = ['✢', '✶', '✻', '✽', '✻', '✶', '✢', '·'];

/// What a working spark shows this tick.
fn spin(app: &App) -> char {
    SPIN[app.frame % SPIN.len()]
}

/// How wide the tile beside a message is, in cells.
pub(super) const TILE: usize = 5;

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
    let hues = Theme::BOT_HUES;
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
/// shape and its color. A bot the factory no longer has is a grey dot.
pub(super) fn line(app: &App, t: &Theme, id: &str) -> Vec<Span<'static>> {
    let Some(bot) = app.bots.iter().find(|b| b.id == id) else {
        return vec![Span::styled(" · ", t.muted)];
    };
    line_as(app, t, id, bot.status)
}

/// A bot's one-line avatar showing `status`: what a card shows of its
/// bot, which is the bot's own status only while it works on that card.
pub(super) fn line_as(app: &App, t: &Theme, id: &str, status: BotStatus) -> Vec<Span<'static>> {
    let Some(look) = look(&app.bots, id) else {
        return vec![Span::styled(" · ", t.muted)];
    };
    let lit = t.bots[look.hue];
    let still = |mark: char, badge: Style| {
        vec![
            Span::styled(format!(" {}", look.center), lit),
            Span::styled(mark.to_string(), badge),
        ]
    };
    match status {
        BotStatus::Running => vec![
            Span::styled("·", lit),
            Span::styled(spin(app).to_string(), lit.add_modifier(Modifier::BOLD)),
            Span::styled("·", lit),
        ],
        BotStatus::Waiting => still('◆', t.accent),
        BotStatus::Interrupted => still('■', t.bad),
        BotStatus::Queued => still('…', t.muted),
        BotStatus::Idle => still(' ', lit),
    }
}

/// Whether a three-line avatar moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Motion {
    /// Beside a message it wrote: its spark, in its hue.
    Still,
    /// Beside the reply it's writing now: twinkling.
    Writing,
}

/// A bot's avatar beside its messages: its spark in a rounded tile of
/// three lines, [`TILE`] cells wide, all in its hue. While it writes, the
/// spark spins as a working one does in lists; the tile stays put. A bot
/// the factory no longer has is a grey tile with a dot.
pub(super) fn block(app: &App, t: &Theme, id: &str, motion: Motion) -> [Vec<Span<'static>>; 3] {
    let (center, lit) = match look(&app.bots, id) {
        Some(look) => (look.center, t.bots[look.hue]),
        None => ('·', t.muted),
    };
    let spark = match motion {
        Motion::Still => center,
        Motion::Writing => spin(app),
    };
    let edge = |s: &str| vec![Span::styled(s.to_string(), lit)];
    [
        edge("╭───╮"),
        vec![
            Span::styled("│ ", lit),
            Span::styled(spark.to_string(), lit.add_modifier(Modifier::BOLD)),
            Span::styled(" │", lit),
        ],
        edge("╰───╯"),
    ]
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
            status,
            run: None,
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
            "product-owner",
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
        let six: Vec<usize> = ids[..Theme::BOT_HUES]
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

    #[test]
    fn every_glyph_is_one_cell_wide() {
        for c in CENTERS.iter().chain(&SPIN).chain(&['◆', '■', '…']) {
            assert_eq!(c.width(), Some(1), "{c}");
        }
        let mut app = App::default();
        app.bots = vec![bot("developer", BotStatus::Running)];
        for frame in 0..SPIN.len() {
            app.frame = frame;
            for motion in [Motion::Still, Motion::Writing] {
                for id in ["developer", "ghost"] {
                    for row in block(&app, &Theme::plain(), id, motion) {
                        assert_eq!(text(&row).width(), TILE, "{:?}", text(&row));
                    }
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
        assert_eq!(shapes, [" * ", " *…", " *◆", " *■"]);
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
    fn the_spark_beside_a_reply_being_written_turns_with_the_tick() {
        let mut app = App::default();
        app.bots = vec![bot("developer", BotStatus::Running)];
        let t = Theme::plain();
        let rows = |app: &App, motion| block(app, &t, "developer", motion).map(|r| text(&r));
        let center = look(&app.bots, "developer").unwrap().center;
        let still = rows(&app, Motion::Still);
        assert_eq!(
            still,
            ["╭───╮".to_string(), format!("│ {center} │"), "╰───╯".into()],
            "a tile of straight lines, the spark in its middle"
        );
        let first = rows(&app, Motion::Writing);
        app.frame = 2;
        let later = rows(&app, Motion::Writing);
        assert_ne!(first, later, "it moves");
        assert_eq!(first[0], still[0], "only the spark moves, not the tile");
        assert_eq!(
            rows(&app, Motion::Still),
            still,
            "a stored message's doesn't"
        );
        assert_eq!(text(&line(&app, &t, "ghost")), " · ");
        let gone = block(&app, &t, "ghost", Motion::Still).map(|r| text(&r));
        assert_eq!(gone[1], "│ · │");
    }
}
