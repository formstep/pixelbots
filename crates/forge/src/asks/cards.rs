//! A bot's ask to move or edit a card in words (spec §8.4, §10.1), the same
//! in the TUI and the CLI: what a move starts, and each field an edit
//! changes with what it was.

use crate::text::one_line;
use forge_proto::{
    Actor, AskTarget, AskedWrite, EditAsk, MoveAsk, PermissionAsk, SetsOff, StartAsk,
};

/// `move card #4 "Export CSV" from Backlog to Ready, which starts a run of
/// developer`.
pub(super) fn move_words(m: &MoveAsk) -> String {
    let moved = format!(
        "move card #{} \"{}\" from {} to {}",
        m.card,
        one_line(&m.title),
        one_line(&m.from.name),
        one_line(&m.to.name)
    );
    if !m.says_what_starts() {
        return moved;
    }
    let mut each: Vec<String> = m.starts.iter().map(|s| start_words(s, m.card)).collect();
    each.extend(m.sets_off.iter().map(set_off_words));
    if each.is_empty() {
        return format!("{moved}, which starts nothing");
    }
    format!("{moved}, which starts {}", each.join("; "))
}

/// `edit card #4 "Export CSV": its title, labels`.
pub(super) fn edit_words(e: &EditAsk) -> String {
    let mut fields: Vec<&str> = changes(e).iter().map(|c| c.field).collect();
    fields.extend(e.description.as_ref().map(|_| "description"));
    format!(
        "edit card #{} \"{}\": its {}",
        e.card,
        one_line(&e.title),
        fields.join(", ")
    )
}

/// What starts, for whom and on which card if it isn't the one `moved`:
/// `workflow bugfix for developer, on #5 Import CSV`.
///
/// The card's title may be a bot's words, so this stands where a bot's
/// words do, with the title at its end.
pub fn start_words(s: &StartAsk, moved: u64) -> String {
    let mut said = one_line(&s.starts);
    if said != format!("a run of {}", s.bot) {
        said = format!("{said} for {}", one_line(&s.bot));
    }
    said.push_str(&once(s));
    if s.card != moved {
        said = format!("{said}, on #{} {}", s.card, one_line(&s.title));
    }
    said
}

/// What a move starts, in Forge's words alone: `developer on #5; qa on #6`.
/// `None` if it's a move that starts nothing by itself.
pub fn starts_who(m: &MoveAsk) -> Option<String> {
    if !m.says_what_starts() {
        return None;
    }
    if starts_nothing(m) {
        return Some("nothing: no bot is assigned to it".into());
    }
    let cards = m.starts.iter();
    let mut each: Vec<String> = cards
        .map(|s| format!("{} on #{}{}", one_line(&s.bot), s.card, once(s)))
        .collect();
    each.extend(m.sets_off.iter().map(set_off_words));
    Some(each.join("; "))
}

/// ``writer by the routine `draft` ``.
pub(super) fn set_off_words(s: &SetsOff) -> String {
    by_routine(&s.starts, &s.routine)
}

/// What a `routine` that's set off `starts`, as [`set_off_words`] says it.
pub(super) fn by_routine(starts: &str, routine: &str) -> String {
    let (starts, routine) = (one_line(starts), one_line(routine));
    format!("{starts} by the routine `{routine}`")
}

/// Whether a move starts no work: neither a card's bot nor a routine.
pub fn starts_nothing(m: &MoveAsk) -> bool {
    m.starts.is_empty() && m.sets_off.is_empty()
}

/// ` once #3 is done`, for a card that waits for others.
fn once(s: &StartAsk) -> String {
    let after: Vec<String> = s.after.iter().map(|n| format!("#{n}")).collect();
    match after.as_slice() {
        [] => String::new(),
        [one] => format!(" once {one} is done"),
        all => format!(" once {} are done", all.join(" and ")),
    }
}

/// What an OK covers if it's kept, for an ask that starts work or puts a
/// card in Done, which one rule allows: more than the card that's shown.
/// `None` for one that does neither, or can't be kept.
pub fn if_kept(bot: &str, p: &PermissionAsk) -> Option<String> {
    let yours = match &p.target {
        AskTarget::Card { ready, .. } => ready.is_some(),
        AskTarget::Move(m) => m.is_yours(),
        _ => false,
    };
    (yours && p.keepable()).then(|| {
        format!(
            "covers every card {} starts or puts in Done later on your own message",
            one_line(bot)
        )
    })
}

/// Whether what a move starts would count as having read untrusted
/// content: a run that had read some wrote on the card.
pub fn starts_tainted(m: &MoveAsk) -> bool {
    m.tainted && !starts_nothing(m)
}

/// Said of such a move.
pub const CARD_FROM_OUTSIDE: &str = "a run that read content from outside wrote on this card: what it starts counts as having \
     read it too";

/// A field an edit changes, by its name, as it would be and as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changed {
    pub field: &'static str,
    pub now: String,
    pub was: String,
}

/// What an edit changes, but for the description, which is a diff.
pub fn changes(e: &EditAsk) -> Vec<Changed> {
    let changed = |field, now: String, was: String| Changed { field, now, was };
    let listed = |all: &[String]| match all {
        [] => "none".to_string(),
        some => some.join(", "),
    };
    let who = |who: &Option<Actor>| who.as_ref().map_or("nobody", Actor::name).to_string();
    let title = e.new_title.as_ref();
    let title = title.map(|new| changed("title", new.clone(), e.title.clone()));
    let labels = e.labels.as_ref();
    let labels = labels.map(|l| changed("labels", listed(&l.now), listed(&l.was)));
    let priority = e.priority.as_ref();
    let priority = priority.map(|p| changed("priority", p.now.to_string(), p.was.to_string()));
    let assignee = e.assignee.as_ref();
    let assignee = assignee.map(|a| changed("assignee", who(&a.now), who(&a.was)));
    [title, labels, priority, assignee]
        .into_iter()
        .flatten()
        .collect()
}

/// What an edit does to a card's description, in a few words.
pub fn description_words(w: &AskedWrite) -> String {
    let lines = |n: u32| format!("{n} line{}", if n == 1 { "" } else { "s" });
    match w {
        AskedWrite { empty: true, .. } => format!("taken away: {}", lines(w.removed)),
        AskedWrite { new: true, .. } => format!("a new one of {}", lines(w.added)),
        _ => format!("takes away {}, adds {}", lines(w.removed), w.added),
    }
}
