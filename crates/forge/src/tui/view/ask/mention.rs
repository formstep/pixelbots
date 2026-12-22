//! A mention's card (spec §6.2): who mentioned you and where, where the
//! message is, and the answers. It never holds what the bot said: that
//! stands once, as a message, in the chat where the bot wrote it and in
//! Waiting above the card.

use super::{Card, yes_no};
use crate::tui::mentions::Stands;
use crate::tui::view::text::clock;
use crate::tui::view::words::link;
use forge::text::{clean, place};
use forge_proto::MentionAsk;
use ratatui::style::{Modifier, Style};

/// The mention's card, its message written at `at_ms` where it `stands`.
/// What `o` `does` with that message is `None` where it would do nothing.
pub(super) fn mention(
    card: &mut Card<'_>,
    m: &MentionAsk,
    stands: Stands<'_>,
    at_ms: i64,
    does: Option<&str>,
) {
    let t = card.t;
    let bot = clean(&m.bot);
    let place = place(&m.channel);
    // Words on a card weren't said in the run's channel.
    card.title(&match stands {
        Stands::Message(_) | Stands::InChannel => format!("{bot} mentioned you in {place}"),
        Stands::OnCard(_) | Stands::Unknown => format!("{bot} mentioned you"),
    });
    if m.tainted {
        let why = format!("! {bot} had read content from outside");
        card.text(&[(&why, t.bad)]);
    }
    let (muted, key) = (t.muted, t.muted.add_modifier(Modifier::BOLD));
    let at = clock(at_ms);
    let (says, on, shows);
    let note: &[(&str, Style)] = match stands {
        Stands::Message(_) => {
            says = format!("Its message of {at} is above");
            if let Some(does) = does {
                shows = format!(" {does}");
                &[(&says, muted), (" · ", muted), ("o", key), (&shows, muted)]
            } else {
                &[(&says, muted)]
            }
        }
        Stands::OnCard(number) => {
            on = format!("#{number}");
            &[
                ("It's in a comment on card ", muted),
                (&on, link(t)),
                (" · ", muted),
                ("o", key),
                (" opens it", muted),
            ]
        }
        Stands::InChannel => {
            says = format!("Its message of {at} is in {place}");
            &[(&says, muted)]
        }
        Stands::Unknown => &[],
    };
    if !note.is_empty() {
        card.text(note);
    }
    yes_no(card, &[]);
}
