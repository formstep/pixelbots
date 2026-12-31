//! What each kind of ask says on its card: what it wants, what's to know
//! before you answer, and its answers. A permission ask, a mention, a
//! question, whether a card is done and a project's plan have a file each. How
//! a card is put together is [`Card`]'s.

use super::{Card, Page, Start, done, mention, permission, plan, question};
use crate::tui::app::App;
use crate::tui::view::text::tail_cut;
use forge::asks::{
    Proposed, ProposedKind, READS_ONLY, read_code_title, start_warning, trust_words, what,
    whole_text, works_in,
};
use forge::text::{at_place, clean, place};
use forge_proto::{ApprovalInfo, Ask, BudgetAsk, ProposalAsk, RunStartAsk, TrustAsk};
use ratatui::text::Span;

/// Puts what ask `a` says on its `card`, which stands on `page`.
pub(super) fn say(card: &mut Card<'_>, app: &App, a: &ApprovalInfo, page: Page) {
    match (&a.ask, page) {
        (Ask::Permission(p), _) => permission::permission(card, app, a, p),
        (Ask::Budget(b), _) => budget(card, a, b),
        (Ask::Trust(ask), _) => trust(card, ask),
        (Ask::Mention(m), Page::Waiting) => mention::asks(card, m),
        (Ask::Mention(m), Page::Chat(start)) => {
            let does = (start == Start::OutOfView).then_some("shows it");
            let place = place(&m.channel);
            let stands = app.where_stands(m);
            mention::mention(card, m, (stands, &place), a.created_at_ms, does);
        }
        (Ask::RunStart(r), _) => run_start(card, r),
        (Ask::Proposal(p), _) => proposal(card, p),
        (Ask::SkillChange(s), _) => proposed(card, a, &s.into()),
        (Ask::Brief(b), _) => proposed(card, a, &b.into()),
        (Ask::Term(t), _) => proposed(card, a, &t.into()),
        (Ask::Decision(d), _) => proposed(card, a, &d.into()),
        (Ask::McpTools(m), _) => mcp_tools(card, a.id, m),
        (Ask::Done(d), Page::Waiting) => done::in_waiting(card, d),
        (Ask::Done(d), Page::Chat(_)) => done::on_its_card(card, a, d, app.details),
        (Ask::Gate(_), _) => gate(card, a),
        (Ask::Question(q), _) => question::question(card, &a.requested_by, q),
        (Ask::Plan(p), _) => plan::plan(card, app, a, p),
        (Ask::ProjectChange(c), _) => plan::change(card, app, a, c),
        (Ask::NewBot(b), _) => plan::new_bot(card, app, a, b),
        (Ask::BotChange(c), _) => plan::bot_change(card, app, a, c),
        (Ask::ReadCode(r), _) => {
            about(card, &read_code_title(r), None);
            card.named("in", &r.folder);
            card.stay();
            card.gap();
            decided(card, READS_ONLY);
        }
    }
}

/// A workflow stopped where it asks you.
fn gate(card: &mut Card<'_>, a: &ApprovalInfo) {
    about(card, &what(a), None);
    card.stay();
    let stopped = "Stopped there, it waits for you, and resuming it asks again.";
    decided(card, stopped);
}

/// A bot's request for work: its message, what makes a yes fail, then what
/// would start, for which project and where.
fn run_start(card: &mut Card<'_>, r: &RunStartAsk) {
    let (bot, by) = (clean(&r.bot), clean(&r.by));
    let place = at_place(&r.channel);
    let title = format!("{by} asks {bot} for work {place}");
    let why =
        format!("! {by} had read content from outside: {bot} would count as having read it too");
    about(card, &title, r.tainted.then_some(why.as_str()));
    card.quote(&r.text);
    card.stay();
    card.gap();
    let bad = card.t.bad;
    let mut sign = "! ";
    for line in start_warning(r) {
        card.warning_beside(vec![Span::styled(sign, bad)], &line);
        sign = "  ";
    }
    let on = r.model.as_deref().map(|m| format!(" on {}", clean(m)));
    let on = on.unwrap_or_default();
    let project = r.project.as_deref().map(|p| format!(", for {}", clean(p)));
    let project = project.unwrap_or_default();
    let mut facts = vec![("starts", format!("{bot}{on} {place}{project}"))];
    facts.extend(works_in(r).map(|folder| ("in", folder)));
    facts.push(("reads it", format!("as {by}'s words, not yours")));
    card.facts(&facts);
    card.gap();
    card.answers();
}

/// The most of a tool's description an ask shows.
const MAX_DESCRIPTION: usize = 300;

/// An MCP server's tools to OK (spec §11): its entry, then each tool in
/// the server's own words. What doesn't fit (a long description, each
/// tool's input schema) is named, and `forge approval show` prints it: an
/// OK covers all the model is shown.
fn mcp_tools(card: &mut Card<'_>, id: u64, m: &forge_proto::McpToolsAsk) {
    let warn = if m.server_only() {
        "! Its command line or address is the factory's; OK it only if you know it."
    } else {
        "! What each tool says it does is the server's, not yours or the factory's."
    };
    about(card, &forge::asks::mcp_tools_words(m), Some(warn));
    if !m.settings.is_empty() {
        card.named("entry", &m.settings.join(" · "));
    }
    for tool in &m.tools {
        let state = if tool.changed { "changed" } else { "new" };
        let description = clean(&tool.description);
        let description = tail_cut(description.trim(), MAX_DESCRIPTION);
        let arguments = tool.arguments.join(", ");
        card.inset(&format!(
            "{} ({arguments}) · {state}: {description}",
            tool.name
        ));
    }
    if m.server_only() {
        let what = "It's new, or its entry in mcp/servers.toml changed. Forge starts it for bots \
                    only once you OK it, and then asks about its tools.";
        card.stay();
        card.gap();
        decided(card, what);
        return;
    }
    let schemas = format!(
        "Bots are also given each tool's input schema, in the server's words: \
         `forge approval show {id}` shows them, and every description whole."
    );
    card.gap();
    card.text(&[(&schemas, card.t.muted)]);
    let what = "Bots are offered only these versions; each call is still ruled by their \
                permissions.";
    card.stay();
    decided(card, what);
}

/// A factory file that changed outside Forge (spec §8.6): what changed,
/// since your OK puts it in force.
fn trust(card: &mut Card<'_>, trust: &TrustAsk) {
    let (title, _, _) = trust_words(trust);
    let unsaid = "! Forge can't show what changed: read the file before you answer.";
    let unsaid = (trust.diff.is_empty() && !trust.stale).then_some(unsaid);
    about(card, &title, unsaid);
    card.diff(&trust.diff);
    card.more(trust.more, "read them in the file");
    card.gap();
    if trust.stale {
        let stale = "! It changed again since you were asked: trusting it is refused, and Forge \
                     asks about it as it is now.";
        card.warning(stale);
    }
    let why = "It decides what bots may do; the change isn't in the factory's last commit.";
    card.stay();
    decided(card, why);
}

/// A text a bot proposes for a factory file, a change to one of its skills
/// (spec §5.2), a new brief (ADR 19), a glossary term or a decision record
/// (ADR 24): why, its diff, and the answers.
/// Nothing is written until you accept it.
fn proposed(card: &mut Card<'_>, a: &ApprovalInfo, p: &Proposed<'_>) {
    let (stale, what) = match p.kind {
        ProposedKind::SkillChange => (
            format!(
                "! The file changed since: accepting is refused. Reject it, and {} can propose \
                 again from the file as it is.",
                p.bot
            ),
            UNCOMMITTED,
        ),
        ProposedKind::Brief => (
            "! A file has its name now: accepting is refused, and Forge won't write over it. \
             Reject it."
                .to_string(),
            UNCOMMITTED,
        ),
        ProposedKind::Term => (
            "! The glossary can't take its row now: accepting is refused. Reject it.".to_string(),
            "writes its row there, uncommitted, and the wording check blocks the words it \
             avoids",
        ),
        ProposedKind::Decision => (
            "! A decision has its name now: accepting is refused, and Forge won't make another. \
             Reject it."
                .to_string(),
            "writes it there, numbered then, uncommitted: commit and push it to share it",
        ),
    };
    let from = "! from a run that read content from outside";
    about(card, &p.title(), p.tainted.then_some(from));
    card.named("reason", p.reason);
    card.diff(p.diff);
    card.more(p.more, &whole_text(a.id));
    card.stay();
    card.gap();
    if p.stale {
        card.warning(&stale);
        card.gap();
    }
    accepting(card, p.file, what);
}

/// What accepting most proposals does.
const UNCOMMITTED: &str = "writes it there, uncommitted: commit and push it to share it";

/// A proposal's facts, the file it's for and what `accept` does there, then
/// its answers.
fn accepting(card: &mut Card<'_>, file: &str, accept: &str) {
    card.facts(&[("file", file.into()), ("accept", accept.into())]);
    card.gap();
    card.answers();
}

/// Rules proposed for the team (spec §8.4): what would be added to the
/// bot's `bot.toml`, as a diff, and what accepting does.
fn proposal(card: &mut Card<'_>, p: &ProposalAsk) {
    let title = format!("{} proposes a rule for the team", p.bot);
    about(card, &title, None);
    for rule in &p.rules {
        card.exact_with("+ ", rule, " = always");
    }
    card.stay();
    card.gap();
    let accept = "writes it there as yours, uncommitted: commit and push it to share it";
    accepting(card, &p.file, accept);
}

/// A run that reached a budget, asking whether to go on (spec §7.3).
fn budget(card: &mut Card<'_>, a: &ApprovalInfo, b: &BudgetAsk) {
    let run = a.run.map(|n| format!(" · run #{n}")).unwrap_or_default();
    let title = format!("{} reached {}{run}", a.requested_by, b.reached);
    about(card, &title, None);
    yes_no(card, &[]);
}

/// The head of an ask answered `y` or `n`: its title, and a warning under
/// it if there's one.
fn about(card: &mut Card<'_>, title: &str, warn: Option<&str>) {
    card.title(title);
    if let Some(warn) = warn {
        card.warning(warn);
    }
    card.gap();
}

/// The part of a yes-or-no ask that stays on screen: its `facts`, then the
/// answers.
pub(super) fn yes_no(card: &mut Card<'_>, facts: &[(&str, String)]) {
    card.stay();
    card.gap();
    card.facts(facts);
    card.gap();
    card.answers();
}

/// What a yes does, in a sentence, then the answers.
fn decided(card: &mut Card<'_>, what: &str) {
    card.text(&[(what, card.t.muted)]);
    card.gap();
    card.answers();
}
