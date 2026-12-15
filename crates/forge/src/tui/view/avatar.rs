//! Bots' avatars (spec §17.2, §17.4): each bot is a spark of its own, a
//! center glyph and a hue no other bot of the team has, drawn on one line
//! in lists and on three beside its messages. A working bot's spark is in
//! its hue and twinkles with the TUI's tick; an idle one is grey and
//! still. What a bot is doing is in the shape as well, so one still frame
//! without color says it: rays for working, a badge for asking you (`◆`),
//! interrupted (`■`) or queued (`…`), nothing for idle.
//!
//! The avatar is made from the bot's id, not from `bot.toml`'s `avatar`.

use super::Theme;
use crate::tui::app::App;
use forge_proto::{BotInfo, BotStatus};
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// The centers a spark can have: one cell wide in every terminal (none
/// has an emoji form), and told apart without color.
const CENTERS: [char; 12] = ['✻', '✶', '✽', '✢', '❋', '✺', '✷', '❉', '✦', '✹', '✤', '❊'];

/// A working spark's side rays on one line, a frame each; none is blank,
/// so any frame shows it's working.
const RAYS: [char; 4] = ['·', '╌', '─', '╌'];

/// A working spark on three lines, a frame each: its rays turn between
/// the upright cross and the diagonal one.
const TURNS: [[&str; 3]; 4] = [
    [" │ ", "─ ─", " │ "],
    ["╲│╱", "─ ─", "╱│╲"],
    ["╲ ╱", "   ", "╱ ╲"],
    ["╲│╱", "─ ─", "╱│╲"],
];

/// The spark at rest: every ray.
const WHOLE: [&str; 3] = TURNS[1];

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
    let center = look.center;
    let badge = |mark: char, spark: Style, badge: Style| {
        vec![
            Span::styled(format!(" {center}"), spark),
            Span::styled(mark.to_string(), badge),
        ]
    };
    match status {
        BotStatus::Running => {
            let ray = RAYS[app.frame % RAYS.len()];
            vec![
                Span::styled(ray.to_string(), lit),
                Span::styled(center.to_string(), lit.add_modifier(Modifier::BOLD)),
                Span::styled(ray.to_string(), lit),
            ]
        }
        BotStatus::Waiting => badge('◆', lit, t.accent),
        BotStatus::Interrupted => badge('■', t.muted, t.bad),
        BotStatus::Queued => badge('…', t.muted, t.muted),
        BotStatus::Idle => badge(' ', t.muted, t.muted),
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

/// A bot's avatar on three lines of three cells, for beside its messages.
pub(super) fn block(app: &App, t: &Theme, id: &str, motion: Motion) -> [Vec<Span<'static>>; 3] {
    let Some(look) = look(&app.bots, id) else {
        let dim = |s: &str| vec![Span::styled(s.to_string(), t.muted)];
        return [dim("   "), dim(" · "), dim("   ")];
    };
    let lit = t.bots[look.hue];
    let rays = match motion {
        Motion::Still => WHOLE,
        Motion::Writing => TURNS[app.frame % TURNS.len()],
    };
    let row = |n: usize| -> Vec<Span<'static>> {
        if n != 1 {
            return vec![Span::styled(rays[n].to_string(), lit)];
        }
        let mut sides = rays[1].chars();
        let (left, right) = (
            sides.next().unwrap_or(' '),
            sides.next_back().unwrap_or(' '),
        );
        vec![
            Span::styled(left.to_string(), lit),
            Span::styled(look.center.to_string(), lit.add_modifier(Modifier::BOLD)),
            Span::styled(right.to_string(), lit),
        ]
    };
    [row(0), row(1), row(2)]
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
        for c in CENTERS.iter().chain(&RAYS).chain(&['◆', '■', '…']) {
            assert_eq!(c.width(), Some(1), "{c}");
        }
        for frame in TURNS {
            for row in frame {
                assert_eq!(row.width(), 3, "{row:?}");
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
            BotStatus::Running,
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
        assert_eq!(shapes, [" * ", "·*·", " *…", " *◆", " *■"]);
        app.bots = vec![bot("developer", BotStatus::Running)];
        for frame in 0..RAYS.len() {
            app.frame = frame;
            let shown = text(&line(&app, &plain, "developer"));
            assert!(!shown.starts_with(' '), "frame {frame} has rays: {shown:?}");
        }
    }

    #[test]
    fn a_working_bot_is_in_its_hue_and_an_idle_one_is_grey() {
        let t = Theme::color();
        let mut app = App::default();
        app.bots = vec![bot("developer", BotStatus::Running)];
        let hue = t.bots[look(&app.bots, "developer").unwrap().hue];
        assert!(
            line(&app, &t, "developer")
                .iter()
                .all(|s| s.style.fg == hue.fg)
        );
        app.bots = vec![bot("developer", BotStatus::Idle)];
        assert!(
            line(&app, &t, "developer")
                .iter()
                .all(|s| s.style.fg == t.muted.fg)
        );
    }

    #[test]
    fn the_spark_beside_a_reply_being_written_turns_with_the_tick() {
        let mut app = App::default();
        app.bots = vec![bot("developer", BotStatus::Running)];
        let t = Theme::plain();
        let rows = |app: &App, motion| block(app, &t, "developer", motion).map(|r| text(&r));
        let still = rows(&app, Motion::Still);
        assert_eq!((still[0].as_str(), still[2].as_str()), ("╲│╱", "╱│╲"));
        let first = rows(&app, Motion::Writing);
        app.frame = 2;
        let later = rows(&app, Motion::Writing);
        assert_ne!(first, later, "it moves");
        assert_eq!(
            rows(&app, Motion::Still),
            still,
            "a stored message's doesn't"
        );
        assert_eq!(rows(&app, Motion::Still)[1].width(), 3);
        assert_eq!(text(&line(&app, &t, "ghost")), " · ");
    }
}
