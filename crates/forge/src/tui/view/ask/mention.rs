//! A mention's card (spec §6.2): who mentioned you and where, where the
//! message is, and the answers. It never holds what the bot said: that
//! stands once, as a message, in the chat where the bot wrote it and in
//! Waiting under the card's title.

use super::Card;
use super::kinds::yes_no;
use crate::tui::mentions::Stands;
use crate::tui::view::links::link;
use forge::text::clean;
use forge::when::clock;
use forge_proto::MentionAsk;
use ratatui::style::{Modifier, Style};

/// The mention's card under the row that says whose it is, where the message
/// itself comes after its title.
pub(super) fn asks(card: &mut Card<'_>, m: &MentionAsk) {
    card.title("asks you");
    warn_of_outside(card, m);
    yes_no(card, &[]);
}

/// That what the bot says may not be its own, if it read from outside.
fn warn_of_outside(card: &mut Card<'_>, m: &MentionAsk) {
    if m.tainted {
        card.warning(&format!(
            "! {} had read content from outside",
            clean(&m.bot)
        ));
    }
}

/// The mention's card, its message written at `at_ms` in `place`, where it
/// `stands`. What `o` `does` with that message is `None` where it would do
/// nothing.
pub(super) fn mention(
    card: &mut Card<'_>,
    m: &MentionAsk,
    (stands, place): (Stands<'_>, &str),
    at_ms: i64,
    does: Option<&str>,
) {
    let t = card.t;
    let bot = clean(&m.bot);
    // On a card the note says which, as a link to it.
    card.title(&match stands {
        Stands::Message(_) | Stands::InChat => format!("{bot} mentioned you in {place}"),
        Stands::OnCard(_) => format!("{bot} mentioned you"),
    });
    warn_of_outside(card, m);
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
        Stands::InChat => {
            says = format!("Its message of {at} is in {place}");
            &[(&says, muted)]
        }
    };
    card.text(note);
    yes_no(card, &[]);
}
