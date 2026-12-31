//! What waits on you in a word or two: `done?`, `run a command?`. It stands
//! at the right of an item's row while another one is open, after what warns
//! of it. What the item asks in full is its card's to say.

use crate::tui::app::App;
use crate::tui::view::Theme;
use crate::tui::waiting::Item;
use forge::asks::starts_tainted;
use forge::text::clean;
use forge_proto::{ApprovalInfo, Ask, AskTarget};
use ratatui::text::Span;

/// That its run had read content from outside.
const FROM_OUTSIDE: &str = "!";
/// That its work didn't come in.
const FAILED: &str = "×";
/// Of an ask you've answered, until forged replies.
pub(super) const ANSWERING: &str = "answering…";

/// What `item` asks, after what warns of it. One you've answered asks
/// nothing more.
pub(super) fn wants(app: &App, t: &Theme, item: Item) -> Vec<Span<'static>> {
    let ask = asked(app, item);
    if ask.is_some_and(|ask| app.asks.answering(ask.id)) {
        return vec![Span::styled(ANSWERING, t.muted)];
    }
    let from_outside = is_from_outside(app, item) || ask.is_some_and(says_from_outside);
    let failed = ask.is_some_and(|ask| match &ask.ask {
        Ask::Done(done) => done.missed.is_some(),
        _ => false,
    });
    let words = match item {
        Item::Ask(_) => ask.map(words).unwrap_or_default(),
        Item::GoOn => "go on?".into(),
        Item::Starting(_) => "isn't started".into(),
        Item::Run(_) => "resume it?".into(),
    };
    let warns = [(from_outside, FROM_OUTSIDE), (failed, FAILED)].into_iter();
    let warns = warns.filter(|(is, _)| *is);
    let signs = warns.flat_map(|(_, sign)| [Span::styled(sign, t.bad), Span::raw(" ")]);
    signs.chain([Span::styled(words, t.text)]).collect()
}

/// The sign that the run of `item`, the open one, had read content from
/// outside, where what stands under its first row doesn't say so.
pub(super) fn unsaid(app: &App, t: &Theme, item: Item) -> Option<Span<'static>> {
    let ask = asked(app, item);
    let said = ask.is_some_and(|ask| says_from_outside(ask) || app.asks.answering(ask.id));
    (is_from_outside(app, item) && !said).then(|| Span::styled(FROM_OUTSIDE, t.bad))
}

/// The ask `item` is, if it's one.
fn asked(app: &App, item: Item) -> Option<&ApprovalInfo> {
    match item {
        Item::Ask(id) => app.asks.get(id),
        Item::GoOn | Item::Starting(_) | Item::Run(_) => None,
    }
}

/// Whether the run `item` is about had read content from outside.
fn is_from_outside(app: &App, item: Item) -> bool {
    let run = match item {
        Item::Run(run) | Item::Starting(run) => Some(run),
        Item::Ask(_) | Item::GoOn => asked(app, item).and_then(|ask| ask.run),
    };
    let run = run.and_then(|run| app.run_numbered(run));
    run.is_some_and(|run| run.tainted)
}

/// Whether `a` itself says that a run which had read content from outside
/// is behind it.
fn says_from_outside(a: &ApprovalInfo) -> bool {
    match &a.ask {
        Ask::Permission(p) => match &p.target {
            AskTarget::Move(m) => starts_tainted(m),
            _ => false,
        },
        Ask::Mention(m) => m.tainted,
        Ask::RunStart(r) => r.tainted,
        Ask::SkillChange(s) => s.tainted,
        Ask::Brief(b) => b.tainted,
        Ask::Term(t) => t.tainted,
        Ask::Decision(d) => d.tainted,
        Ask::Done(d) => d.tainted,
        Ask::Question(q) => q.tainted,
        Ask::Plan(p) => p.tainted,
        Ask::ProjectChange(c) => c.tainted,
        // No run that had proposes a bot.
        Ask::NewBot(_)
        | Ask::BotChange(_)
        | Ask::ReadCode(_)
        | Ask::Budget(_)
        | Ask::Trust(_)
        | Ask::Proposal(_)
        | Ask::McpTools(_)
        | Ask::Gate(_) => false,
    }
}

fn words(a: &ApprovalInfo) -> String {
    let words = match &a.ask {
        Ask::Permission(p) => match &p.target {
            AskTarget::Command { .. } => "run a command?",
            AskTarget::File { op, .. } => return format!("{op} a file?"),
            AskTarget::Card { .. } => "make a card?",
            AskTarget::Comment { .. } => "comment on a card?",
            AskTarget::Move(_) => "move a card?",
            AskTarget::Edit(_) => "change a card?",
            AskTarget::Tool { .. } => "call a tool?",
        },
        Ask::Budget(_) => "go on?",
        Ask::Trust(_) => "trust a file?",
        Ask::Mention(_) => "mentions you",
        Ask::RunStart(r) => return format!("start {}?", clean(&r.bot)),
        Ask::Proposal(_) => "accept a rule?",
        Ask::SkillChange(_) => "accept a skill?",
        Ask::Brief(_) => "accept a brief?",
        Ask::Term(_) => "accept a term?",
        Ask::Decision(_) => "accept a decision?",
        Ask::McpTools(m) if m.server_only() => "start a server?",
        Ask::McpTools(_) => "offer its tools?",
        Ask::Gate(_) => "pass it?",
        Ask::Done(d) if d.missed.as_ref().is_some_and(|missed| missed.again) => "try again?",
        Ask::Done(_) => "done?",
        Ask::Question(_) => "asks you",
        Ask::Plan(_) => "make a project?",
        Ask::ProjectChange(_) => "change a project?",
        Ask::NewBot(_) => "make a bot?",
        Ask::BotChange(_) => "change a bot?",
        Ask::ReadCode(_) => "read your code?",
    };
    words.into()
}
