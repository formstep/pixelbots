//! A permission ask's card (spec §8.4): what the bot wants, the exact
//! command, file or call, where and why, and the answers with what each
//! keeps. A rule an answer would keep can be a bot's whole command, so it's
//! never in a line of Forge's unless it's short and in quotes it can't close.

use super::fit::Part;
use super::{Card, Rule};
use crate::tui::app::App;
use forge::asks::{
    Act, Answer, CARD_FROM_OUTSIDE, changes, description_words, given_words, if_kept, start_words,
    starts_nothing, starts_tainted, starts_who, whole_text, write_words,
};
use forge::text::{closed_up, one_line, tilde_home};
use forge_proto::{
    Actor, ApprovalInfo, AskTarget, EditAsk, FileOp, GrantScope, Keep, MoveAsk, PermissionAsk,
};

/// A board as an ask names it.
fn board(project: &str) -> String {
    format!("the {project} board")
}

/// What a permission ask is about, in a line, and the facts of where it
/// acts and as whom, each under its name. That it isn't allowed yet goes
/// without saying: why else would Forge ask, and the answers allow it.
fn headline(bot: &str, target: &AskTarget) -> (String, Vec<(&'static str, String)>) {
    match target {
        AskTarget::Command { .. } => (format!("{bot} wants to run a command"), Vec::new()),
        AskTarget::File { op, write, .. } => {
            let mut facts = vec![("in", "the project".to_string())];
            facts.extend(write.as_ref().map(|write| ("write", write_words(write))));
            (format!("{bot} wants to {op} a file"), facts)
        }
        AskTarget::Card { project, ready, .. } => {
            let board = board(project);
            match ready {
                None => (
                    format!("{bot} wants to create a card"),
                    vec![("in", format!("Backlog of {board}")), ("as", bot.into())],
                ),
                // It starts work: say so first.
                Some(ready) => (
                    format!("{bot} wants to create a card, which starts work"),
                    vec![
                        ("in", format!("Ready of {board}")),
                        ("for", ready.assignee.clone()),
                        ("as", bot.into()),
                    ],
                ),
            }
        }
        AskTarget::Comment { card, .. } => (
            format!("{bot} wants to comment on card #{card}"),
            vec![("as", bot.into())],
        ),
        AskTarget::Move(m) => move_headline(bot, m),
        AskTarget::Edit(e) => {
            let mut facts = vec![("on", board(&e.project))];
            let text = e.description.as_ref();
            facts.extend(text.map(|w| ("text", description_words(w))));
            facts.push(("as", bot.into()));
            (format!("{bot} wants to edit card #{}", e.card), facts)
        }
        AskTarget::Tool { server, tool, .. } => (
            format!("{bot} wants to call the MCP tool {tool}"),
            vec![("on", format!("{server}, as you connected it"))],
        ),
    }
}

/// [`headline`] of a move. One that starts a bot says so first; where the
/// card goes and whom it starts are among the facts, the last to go but for
/// the answers when an ask is cut.
fn move_headline(bot: &str, m: &MoveAsk) -> (String, Vec<(&'static str, String)>) {
    let work = if starts_nothing(m) {
        ""
    } else {
        ", which starts work"
    };
    let title = format!("{bot} wants to move card #{}{work}", m.card);
    let way = format!("{} to {}", one_line(&m.from.name), one_line(&m.to.name));
    let mut facts = vec![("from", way), ("on", board(&m.project))];
    facts.extend(starts_who(m).map(|who| ("starts", who)));
    facts.push(("as", bot.into()));
    (title, facts)
}

/// The card a bot would move, as it stands: whole if it starts work, since
/// your OK starts it as it is.
fn moved(card: &mut Card<'_>, m: &MoveAsk) {
    card.named("card", &m.title);
    for start in &m.starts {
        card.named("starts", &start_words(start, m.card));
    }
    if !m.says_what_starts() {
        return;
    }
    card.said("text", &m.description);
    if !m.labels.is_empty() {
        card.named("labels", &m.labels.join(", "));
    }
    card.named("priority", m.priority.as_str());
    let whom = m.assignee.as_ref().map_or("nobody", Actor::name);
    card.named("for", whom);
}

/// What a bot would change of a card: each field as it would be, over what
/// it was, and the description as a diff.
fn edited(card: &mut Card<'_>, e: &EditAsk) {
    if e.new_title.is_none() {
        card.named("card", &e.title);
    }
    for change in changes(e) {
        // The names' column has room for eight letters and a space.
        let name = match change.field {
            "assignee" => "for",
            field => field,
        };
        card.named(name, &change.now);
        card.named("was", &change.was);
    }
    if let Some(write) = &e.description {
        card.diff(&write.diff);
    }
}

/// A permission ask (spec §8.4): what the bot wants, the exact command,
/// where and why, and the answers with what each keeps.
pub(super) fn permission(card: &mut Card<'_>, app: &App, a: &ApprovalInfo, p: &PermissionAsk) {
    let bot = a.requested_by.as_str();
    let (title, mut facts) = headline(bot, &p.target);
    // An interactive run's commands and files are worked as you, not in a
    // sandbox (spec §8.6); a bot writes on the board as itself.
    let run = a.run.and_then(|n| app.runs.iter().find(|r| r.number == n));
    if run.is_some_and(|r| r.mode == "interactive") && p.works_as_the_run() {
        let whom = match &p.target {
            AskTarget::Command { .. } => "you, on this Mac",
            _ => "you",
        };
        facts.push(("as", whom.into()));
    }
    if app.edit_for(a.id).is_some() {
        facts.push(("edited", "by you".into()));
    }
    card.title(&title);
    card.gap();
    match &p.target {
        // The folder may be one a bot named, and a secret's command is in
        // its words: they're in the box too.
        AskTarget::Command {
            line, cwd, given, ..
        } => {
            let asked = app.edit_for(a.id).unwrap_or(line);
            card.giving(Part::Command, |card| card.exact("$ ", asked));
            if !given.is_empty() {
                let given = given_words(line, given);
                card.giving(Part::Given, |card| card.named_exactly("given", &given));
            }
            card.giving(Part::Folder, |card| {
                card.named_exactly("in", &tilde_home(cwd));
            });
        }
        AskTarget::File { path, write, .. } => {
            card.exact("", path);
            if let Some(write) = write {
                card.diff(&write.diff);
            }
        }
        AskTarget::Card {
            title,
            description,
            labels,
            priority,
            ready,
            ..
        } => {
            card.named("card", title);
            if let Some(ready) = ready {
                card.named("starts", &ready.starts);
            }
            if !description.is_empty() {
                card.quote(description);
            }
            if !labels.is_empty() {
                card.named("labels", &labels.join(", "));
            }
            if let Some(priority) = priority {
                card.named("priority", priority.as_str());
            }
        }
        AskTarget::Comment { text, .. } => card.quote(text),
        AskTarget::Tool { arguments, .. } => card.named_exactly("with", arguments),
        AskTarget::Move(m) => moved(card, m),
        AskTarget::Edit(e) => edited(card, e),
    }
    if let Some(reason) = p.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        card.giving(Part::Reason, |card| card.named("reason", reason.trim()));
    }
    // What Forge says of the file's change stands under the box.
    match &p.target {
        AskTarget::File {
            write: Some(write), ..
        } => card.more(write.more, &whole_text(a.id)),
        AskTarget::File {
            op: FileOp::Write,
            write: None,
            ..
        } => {
            card.warning("! Forge can't show what it changes: read the file before you answer.");
        }
        AskTarget::Edit(e) => {
            let more = e.description.as_ref().map_or(0, |w| w.more);
            card.more(more, &whole_text(a.id));
        }
        _ => {}
    }
    card.stay();
    if matches!(&p.target, AskTarget::Move(m) if starts_tainted(m)) {
        card.warning(&format!("! {CARD_FROM_OUTSIDE}."));
    }
    facts.extend(if_kept(bot, p).map(|covers| ("if kept", covers)));
    card.gap();
    card.giving(Part::Facts, |card| card.facts(&facts));
    card.gap();
    permission_answers(card, a, p);
}

/// The longest rules an answer says in its own line.
const SHORT: usize = 40;

/// The rules an answer would keep, in quotes they can't close. `None` if
/// a line of Forge's wouldn't show one as it is, whose blanks it closes up,
/// or if they're long: a rule may be a bot's whole command, and where that goes
/// on in a line of Forge's it would read as Forge's.
fn in_quotes(rules: &[String]) -> Option<String> {
    let quoted: Vec<String> = rules.iter().map(|rule| format!("`{rule}`")).collect();
    let said = quoted.join(", ");
    let as_it_is = |rule: &String| !rule.contains(['`', '⋯']) && closed_up(rule) == *rule;
    (rules.iter().all(as_it_is) && said.chars().count() <= SHORT).then_some(said)
}

/// The answers to a permission ask, each with what it keeps.
fn permission_answers(card: &mut Card<'_>, a: &ApprovalInfo, p: &PermissionAsk) {
    let keeps = match &p.keep {
        Keep::Rules(rules) => in_quotes(rules).unwrap_or_else(|| {
            card.giving(Part::Rule, |card| {
                for rule in rules {
                    card.named_exactly("rule", rule);
                }
            });
            match card.rule {
                Rule::InSight => "the rule above".into(),
                Rule::LeftOut => format!("its rule (`forge approval show {}` shows it)", a.id),
            }
        }),
        Keep::OnlyOnce(_) => String::new(),
    };
    card.gap();
    card.answering(|card| {
        for answer in &std::mem::take(&mut card.takes) {
            permission_answer(card, answer, &a.requested_by, &keeps);
            if answer.act == Act::Answer(GrantScope::Once)
                && let Keep::OnlyOnce(why) = &p.keep
            {
                let why = format!("only once or deny: {why}");
                card.beside(&[(&why, card.t.muted)]);
            }
        }
    });
}

/// One of them, for `bot`; `keeps` says what an answer for good does.
fn permission_answer(card: &mut Card<'_>, answer: &Answer, bot: &str, keeps: &str) {
    let t = card.t;
    let label = answer.label.as_ref();
    match answer.act {
        Act::Answer(GrantScope::Run) => {
            let says = [(label, t.text), (" · recommended", t.accent)];
            card.answer(answer, t.accent, &says);
        }
        Act::Answer(GrantScope::Mac) => {
            let whose = format!(" for {bot}, on this Mac");
            let says = [
                ("always allow ", t.text),
                (keeps, t.strong),
                (&whose, t.text),
            ];
            card.answer(answer, t.muted, &says);
        }
        Act::Answer(GrantScope::Team) => {
            let proposes = format!(" · proposes {bot}'s bot.toml");
            card.answer(answer, t.muted, &[(label, t.text), (&proposes, t.muted)]);
        }
        Act::Edit => card.giving(Part::Edit, |card| {
            card.answer(answer, t.muted, &[("edit the command first", t.text)]);
        }),
        Act::Answer(GrantScope::Deny) => {
            let says = [(label, t.text), (" · say why if you like", t.muted)];
            card.answer(answer, t.muted, &says);
        }
        Act::Answer(_) | Act::SayWhatsMissing | Act::Pick(_) | Act::InWords => {
            card.answer(answer, t.muted, &[(label, t.text)]);
        }
    }
}
