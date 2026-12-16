//! The cards of asks answered in place (spec §8.4, §7.3, §8.6; mockup
//! `QaChat`): a permission ask with what each answer keeps, and the
//! yes-or-no asks. Every part wraps, so nothing of a command is ever hidden.

use super::Theme;
use super::rows::Row;
use super::text::{tilde_home, wrap_styled};
use crate::tui::app::{App, Screen};
use forge::asks::trust_words;
use forge::text::clean;
use forge_proto::{ApprovalInfo, Ask, AskTarget, BudgetAsk, Keep, PermissionAsk, ProposalAsk};
use ratatui::style::Style;
use ratatui::text::Span;
use std::fmt::Write as _;

/// Blank columns inside the card's edge.
const PAD: u16 = 2;
/// The column of an answer's key, and the gap before what it does.
const KEY: usize = 3;

/// How much room the card has: with blank lines around its parts, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Room {
    Roomy,
    Tight,
}

/// A card being put together: a panel `width` wide, its text inside `PAD`.
struct Card<'t> {
    t: &'t Theme,
    width: u16,
    room: Room,
    rows: Vec<Row>,
}

impl Card<'_> {
    fn inner(&self) -> usize {
        usize::from(self.width.saturating_sub(PAD * 2)).max(10)
    }

    fn push(&mut self, row: Row) {
        self.rows.push(row.fill(0, self.width, self.t.panel));
    }

    /// A blank line, where there's room for one.
    fn gap(&mut self) {
        if self.room == Room::Roomy {
            self.push(Row::blank());
        }
    }

    /// Text across the card, wrapped. Everything a card says may come from
    /// a bot or its command: it's shown cleaned of terminal escapes (spec
    /// §16.8).
    fn text(&mut self, parts: &[(&str, Style)]) {
        self.keyed("", self.t.muted, parts);
    }

    /// An answer: its key, then what it does, wrapped beside the key.
    fn keyed(&mut self, key: &str, key_style: Style, parts: &[(&str, Style)]) {
        let indent = if key.is_empty() { 0 } else { KEY };
        let cleaned: Vec<(String, Style)> = parts
            .iter()
            .map(|(text, style)| (clean(text).replace('\n', " "), *style))
            .collect();
        let parts: Vec<(&str, Style)> = cleaned.iter().map(|(s, st)| (s.as_str(), *st)).collect();
        let lines = wrap_styled(&parts, self.inner().saturating_sub(indent));
        for (i, line) in lines.into_iter().enumerate() {
            let lead = if i == 0 && !key.is_empty() {
                Span::styled(format!("{key:<KEY$}"), key_style)
            } else {
                Span::raw(" ".repeat(indent))
            };
            let mut spans = vec![lead];
            spans.extend(line.spans);
            self.push(Row::new(PAD, spans));
        }
    }

    /// The exact command or file action, in a box of its own.
    fn inset(&mut self, lead: &str, what: &str) {
        let (t, width) = (self.t, self.width);
        let inner = self.inner().saturating_sub(2);
        let what = clean(what).replace('\n', " ");
        let lines = wrap_styled(&[(lead, t.muted), (&what, t.text)], inner);
        for line in lines {
            let row = Row::new(PAD + 1, line.spans);
            self.rows.push(row.fill(0, width, t.panel).fill(
                PAD,
                width.saturating_sub(PAD * 2),
                t.inset,
            ));
        }
    }

    fn done(mut self) -> Vec<Row> {
        self.gap();
        self.rows
    }
}

/// The card for an ask, `width` columns wide.
pub(super) fn card(app: &App, a: &ApprovalInfo, t: &Theme, width: u16, room: Room) -> Vec<Row> {
    let mut card = Card {
        t,
        width,
        room,
        rows: Vec::new(),
    };
    card.gap();
    match &a.ask {
        Ask::Permission(p) => permission(&mut card, app, a, p),
        Ask::Budget(b) => budget(&mut card, a, b),
        Ask::Trust(ask) => {
            let (title, yes, no) = trust_words(ask);
            let why = "It decides what bots may do; the change isn't in the factory's last commit.";
            yes_no(&mut card, &[&title, why], [yes, no]);
        }
        Ask::Mention(m) => {
            let title = format!("{} mentioned you in #{}", clean(&m.bot), clean(&m.channel));
            let said = clean(&m.text);
            yes_no(&mut card, &[&title, &said], ["seen", "dismiss it"]);
        }
        Ask::RunStart(r) => {
            let (bot, by) = (clean(&r.bot), clean(&r.by));
            let title = format!("{by} asks {bot} for work in #{}", clean(&r.channel));
            let said = clean(&r.text);
            let channel = clean(&r.channel);
            let place = match r.project.as_deref() {
                Some(project) => format!("in your checkout of {}", clean(project)),
                None => "with no project folder".to_string(),
            };
            let would = match r.model.as_deref() {
                Some(model) => format!(
                    "would start {bot} on {} in #{channel}, {place}",
                    clean(model)
                ),
                None => format!("would start {bot} in #{channel}, {place}"),
            };
            let what = format!(
                "A bot can't start another bot: starting {bot} is yours to approve. It would \
                 read {by}'s message as {by}'s words, not yours."
            );
            yes_no(
                &mut card,
                &[&title, &said, &would, &what],
                ["start it", "start nothing"],
            );
        }
        Ask::Proposal(p) => proposal(&mut card, p),
    }
    card.done()
}

/// A permission ask (spec §8.4): what the bot wants, the exact command,
/// where and why, and the answers with what each keeps.
fn permission(card: &mut Card<'_>, app: &App, a: &ApprovalInfo, p: &PermissionAsk) {
    let t = card.t;
    let bot = a.requested_by.as_str();
    let (title, mut context) = match &p.target {
        AskTarget::Command { cwd, .. } => (
            format!("{bot} wants to run a command it isn't allowed yet"),
            format!("in {}", tilde_home(cwd)),
        ),
        AskTarget::File { op, .. } => (
            format!("{bot} wants to {op} a file it isn't allowed to yet"),
            "in the project".to_string(),
        ),
        AskTarget::Card { project, .. } => (
            format!("{bot} wants to create a card it isn't allowed to yet"),
            match project {
                Some(project) => format!("in Backlog of project {project}'s board · as {bot}"),
                None => format!("in Backlog of the factory's board · as {bot}"),
            },
        ),
        AskTarget::Comment { card, .. } => (
            format!("{bot} wants to comment on card #{card}, which it isn't allowed to yet"),
            format!("as {bot}"),
        ),
    };
    // An interactive run's commands and files are worked as you, not in a
    // sandbox (spec §8.6); a bot writes on the board as itself.
    let run = a.run.and_then(|n| app.runs.iter().find(|r| r.number == n));
    let on_board = p.target_is_board();
    if run.is_some_and(|r| r.mode == "interactive") && !on_board {
        context.push_str(" · as you");
    }
    if app.edit_for(a.id).is_some() {
        context.push_str(" · edited by you");
    }
    if let Some(reason) = p.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        let _ = write!(context, " · reason: {}", reason.trim());
    }
    card.text(&[(&title, t.strong)]);
    match &p.target {
        AskTarget::Command { line, .. } => card.inset("$ ", app.edit_for(a.id).unwrap_or(line)),
        AskTarget::File { op, path } => card.inset(&format!("{op} "), path),
        AskTarget::Card { title, .. } => card.inset("card ", title),
        AskTarget::Comment { text, .. } => card.inset("“", &format!("{text}”")),
    }
    card.text(&[(&context, t.muted)]);
    card.gap();
    card.keyed("1", t.muted, &[("allow once", t.text)]);
    match &p.keep {
        Keep::Rules(rules) => {
            let keep = rules.join(", ");
            card.keyed(
                "2",
                t.accent,
                &[("allow for this run", t.text), (" · recommended", t.accent)],
            );
            card.keyed(
                "3",
                t.muted,
                &[
                    ("always allow ", t.text),
                    (&keep, t.strong),
                    (&format!(" for {bot}, on this Mac"), t.text),
                ],
            );
            card.keyed(
                "4",
                t.muted,
                &[
                    ("always allow, and share with the team", t.text),
                    (&format!(" · proposes bots/{bot}/bot.toml"), t.muted),
                ],
            );
        }
        Keep::OnlyOnce(why) => card.text(&[(&format!("only once or deny: {why}"), t.muted)]),
    }
    card.keyed("n", t.muted, &[("deny", t.text)]);
    // Waiting answers it as asked; its command is edited where it was asked.
    if matches!(p.target, AskTarget::Command { .. }) && app.screen != Screen::Waiting {
        card.gap();
        card.text(&[
            ("you can edit the command first · ", t.muted),
            ("e", t.strong),
            (" edit", t.muted),
        ]);
    }
}

/// Rules proposed for the team (spec §8.4): what would be added to the
/// bot's `bot.toml`, as a diff, and what accepting does.
fn proposal(card: &mut Card<'_>, p: &ProposalAsk) {
    let t = card.t;
    let title = format!("{} proposes a rule for the team", p.bot);
    card.text(&[(&title, t.strong)]);
    card.text(&[(&p.file, t.muted)]);
    for rule in &p.rules {
        card.inset("+ ", &format!("{rule} = always"));
    }
    let what = "Accepting writes it into the file as yours, uncommitted: commit and push it to \
                share it. Rejecting changes nothing.";
    yes_no(card, &[what], ["accept it", "reject it"]);
}

/// A run that reached a budget, asking whether to go on (spec §7.3).
fn budget(card: &mut Card<'_>, a: &ApprovalInfo, b: &BudgetAsk) {
    let run = a.run.map(|n| format!(" · run #{n}")).unwrap_or_default();
    let title = format!("{} reached {}{run}", a.requested_by, b.reached);
    let more = format!("go on with {}", b.more);
    yes_no(card, &[&title], [&more, "stop the run"]);
}

/// An ask answered `y` or `n`: its title, any lines that explain it, then
/// what each key does.
fn yes_no(card: &mut Card<'_>, text: &[&str], [yes, no]: [&str; 2]) {
    let t = card.t;
    for (i, part) in text.iter().enumerate() {
        card.text(&[(part, if i == 0 { t.strong } else { t.muted })]);
    }
    card.gap();
    card.keyed("y", t.accent, &[(yes, t.text)]);
    card.keyed("n", t.muted, &[(no, t.text)]);
}

#[cfg(test)]
mod tests {
    use crate::tui::app::Msg;
    use crate::tui::keys::asks::tests::{ask, show};
    use crate::tui::keys::tests::run;
    use crate::tui::view::tests::{app, flat, screen};
    use forge_proto::{Ask, AskTarget, RunStatus};

    /// A board ask from qa's interactive run 1.
    fn board_ask(target: AskTarget) -> forge_proto::ApprovalInfo {
        let mut asked = ask(9, "all", "", &["board.create_card"]);
        asked.requested_by = "qa".into();
        if let Ask::Permission(p) = &mut asked.ask {
            p.tool = "create_card".into();
            p.target = target;
            p.reason = Some("the test fails one run in five".into());
        }
        asked
    }

    #[test]
    fn a_mention_shows_what_the_bot_said_without_escapes() {
        let mut app = app();
        show(
            &mut app,
            vec![crate::tui::keys::asks::tests::mention_ask(8)],
        );
        let text = screen(&app, 100, 30);
        let flat = flat(&text);
        for said in [
            "developer mentioned you in #all",
            "@you which format?",
            "CSV or Excel",
            "y seen",
            "n dismiss it",
        ] {
            assert!(flat.contains(said), "{said}:\n{text}");
        }
        assert!(!text.contains('\u{1b}'), "no escapes reach the terminal");
        assert!(
            flat.contains("@you which format? CSV or Excel"),
            "its lines wrap as one paragraph:\n{text}"
        );
    }

    #[test]
    fn a_proposal_in_the_chat_shows_the_rule_it_adds() {
        let mut app = app();
        show(
            &mut app,
            vec![crate::tui::keys::asks::tests::proposal_ask(4)],
        );
        let text = screen(&app, 100, 30);
        let flat = flat(&text);
        for said in [
            "developer proposes a rule for the team",
            "bots/developer/bot.toml",
            "+ cargo test = always",
            "uncommitted",
            "y accept it",
            "n reject it",
        ] {
            assert!(flat.contains(said), "{said}:\n{text}");
        }
    }

    #[test]
    fn a_board_ask_shows_what_the_bot_would_write_as_itself() {
        let card = board_ask(AskTarget::Card {
            project: None,
            title: "Flaky \u{1b}[2Jcheckout test".into(),
        });
        let comment = board_ask(AskTarget::Comment {
            card: 4,
            text: "Fixed in abc123:\nthe \u{1b}]8;;x\u{7}retry\u{1b}]8;;\u{7} was racing".into(),
        });
        for (asked, says) in [
            (
                card,
                [
                    "qa wants to create a card it isn't allowed to yet",
                    "card Flaky checkout test",
                    "in Backlog of the factory's board · as qa · reason: the test fails",
                ],
            ),
            (
                comment,
                [
                    "qa wants to comment on card #4, which it isn't allowed to yet",
                    "“Fixed in abc123: the retry was racing”",
                    "as qa · reason: the test fails one run in five",
                ],
            ),
        ] {
            let mut app = app();
            app.update(Msg::Runs(vec![run(1, "all", RunStatus::Waiting)]));
            show(&mut app, vec![asked]);
            let text = screen(&app, 100, 30);
            let flat = flat(&text);
            for said in says {
                assert!(flat.contains(said), "{said}:\n{text}");
            }
            assert!(!text.contains('\u{1b}'), "no escapes reach the terminal");
            assert!(!flat.contains("as you"), "a bot writes as itself:\n{text}");
            assert!(
                !flat.contains("e edit"),
                "only a command is edited:\n{text}"
            );
            assert!(flat.contains("3 always allow board.create_card for qa"));
        }
    }
}
