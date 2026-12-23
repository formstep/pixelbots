//! A permission ask's card (spec §8.4): what the bot wants, the exact
//! command, file or call, where and why, and the answers with what each
//! keeps. A rule an answer would keep can be a bot's whole command, so it's
//! never in a line of Forge's unless it's short and in quotes it can't close.

use super::{Card, Rule};
use crate::tui::app::App;
use crate::tui::view::text::tilde_home;
use forge::asks::{Act, given_words, whole_text, write_words};
use forge::text::one_line;
use forge_proto::{ApprovalInfo, AskTarget, FileOp, GrantScope, Keep, PermissionAsk};

/// What a permission ask is about, in a line, and the facts of where it
/// acts and as whom, each under its name.
fn headline(bot: &str, target: &AskTarget) -> (String, Vec<(&'static str, String)>) {
    match target {
        AskTarget::Command { .. } => (
            format!("{bot} wants to run a command it isn't allowed yet"),
            Vec::new(),
        ),
        AskTarget::File { op, write, .. } => {
            let mut facts = vec![("in", "the project".to_string())];
            facts.extend(write.as_ref().map(|write| ("write", write_words(write))));
            (
                format!("{bot} wants to {op} a file it isn't allowed to yet"),
                facts,
            )
        }
        AskTarget::Card { project, ready, .. } => {
            let board = match project {
                Some(project) => format!("project {project}'s board"),
                None => "the factory's board".to_string(),
            };
            match ready {
                None => (
                    format!("{bot} wants to create a card it isn't allowed to yet"),
                    vec![("in", format!("Backlog of {board}")), ("as", bot.into())],
                ),
                // It starts work: say so first.
                Some(ready) => (
                    format!("{bot} wants to create a card in Ready, which starts work"),
                    vec![
                        ("in", format!("Ready of {board}")),
                        ("for", ready.assignee.clone()),
                        ("as", bot.into()),
                    ],
                ),
            }
        }
        AskTarget::Comment { card, .. } => (
            format!("{bot} wants to comment on card #{card}, which it isn't allowed to yet"),
            vec![("as", bot.into())],
        ),
        AskTarget::Tool { server, tool, .. } => (
            format!("{bot} wants to call {tool} of the MCP server {server}"),
            vec![("on", format!("{server}, as you connected it"))],
        ),
    }
}

/// A permission ask (spec §8.4): what the bot wants, the exact command,
/// where and why, and the answers with what each keeps.
pub(super) fn permission(card: &mut Card<'_>, app: &App, a: &ApprovalInfo, p: &PermissionAsk) {
    let t = card.t;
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
            card.inset("$ ", &one_line(app.edit_for(a.id).unwrap_or(line)));
            card.named("in", &tilde_home(cwd));
            if !given.is_empty() {
                card.named("given", &given_words(line, given));
            }
        }
        AskTarget::File { path, write, .. } => {
            card.inset("", path);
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
        AskTarget::Tool { arguments, .. } => card.named("with", arguments),
    }
    if let Some(reason) = p.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        card.named("reason", reason.trim());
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
            let unsaid = "Forge can't show what it changes: read the file before you answer.";
            card.text(&[(unsaid, t.bad)]);
        }
        _ => {}
    }
    card.stay();
    card.gap();
    card.facts(&facts);
    card.gap();
    permission_answers(card, a, p);
}

/// The longest rules an answer says in its own line.
const SHORT: usize = 40;

/// The rules an answer would keep, in quotes they can't close. `None` if
/// they're long: a rule may be a bot's whole command, and where that goes
/// on in a line of Forge's it would read as Forge's.
fn in_quotes(rules: &[String]) -> Option<String> {
    let quoted: Vec<String> = rules.iter().map(|rule| format!("`{rule}`")).collect();
    let said = quoted.join(", ");
    let closed = rules.iter().any(|rule| rule.contains('`'));
    (!closed && said.chars().count() <= SHORT).then_some(said)
}

/// The answers to a permission ask, each with what it keeps.
fn permission_answers(card: &mut Card<'_>, a: &ApprovalInfo, p: &PermissionAsk) {
    let t = card.t;
    let bot = a.requested_by.as_str();
    let keeps = match &p.keep {
        Keep::Rules(rules) => in_quotes(rules).unwrap_or_else(|| {
            for rule in rules {
                card.named("rule", rule);
            }
            match card.rule {
                Rule::InSight => "the rule above".into(),
                Rule::LeftOut => format!("its rule (`forge approval show {}` shows it)", a.id),
            }
        }),
        Keep::OnlyOnce(_) => String::new(),
    };
    card.gap();
    card.answers = Some(card.rows.len());
    for answer in std::mem::take(&mut card.takes) {
        let label = answer.label.as_ref();
        match answer.act {
            Act::Answer(GrantScope::Run) => {
                card.answer(
                    &answer,
                    t.accent,
                    &[(label, t.text), (" · recommended", t.accent)],
                );
            }
            Act::Answer(GrantScope::Mac) => card.answer(
                &answer,
                t.muted,
                &[
                    ("always allow ", t.text),
                    (&keeps, t.strong),
                    (&format!(" for {bot}, on this Mac"), t.text),
                ],
            ),
            Act::Answer(GrantScope::Team) => card.answer(
                &answer,
                t.muted,
                &[
                    (label, t.text),
                    (&format!(" · proposes {bot}'s bot.toml"), t.muted),
                ],
            ),
            Act::Edit => {
                card.extra = Some(card.rows.len());
                card.answer(&answer, t.muted, &[("edit the command first", t.text)]);
            }
            Act::Answer(_) => card.answer(&answer, t.muted, &[(label, t.text)]),
        }
        if answer.act == Act::Answer(GrantScope::Once)
            && let Keep::OnlyOnce(why) = &p.keep
        {
            let why = format!("only once or deny: {why}");
            card.beside(&[(&why, t.muted)]);
        }
    }
}
