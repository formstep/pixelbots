//! Asks in words (spec §8.4, §7.3, §8.6), the same in the TUI and the CLI.
//! What a bot wrote is cleaned of terminal escapes (spec §16.8).

mod bot;
mod cards;
mod done;
mod plan;
mod question;
mod read_code;

pub use bot::{bot_change_title, called, may_do, new_bot_title, retold_warning};
pub use cards::{
    CARD_FROM_OUTSIDE, Changed, changes, description_words, if_kept, start_words, starts_nothing,
    starts_tainted, starts_who,
};
pub use done::{
    ahead_words, both_words, changed_words, edited_words, files_words, finished, lines_words,
    question, since_words, stays_words, untested_words,
};
pub use plan::{
    before_title, change_title, change_warning, plan_title, plan_warning, starts_words, then_word,
};
pub use question::choice_words;
pub use read_code::{READS_ONLY, read_code_title};

use crate::text::{at_place, clean, one_line};
use forge_proto::{
    ApprovalInfo, Ask, AskTarget, AskedWrite, BriefAsk, DecisionAsk, DiffLine, GivenTo, GrantScope,
    McpToolsAsk, PermissionAsk, RunStartAsk, SkillChangeAsk, TermAsk, TrustAsk, TrustChange,
};
use std::borrow::Cow;

/// What is asked, in a few words, e.g. ``run `cargo test` `` or
/// `reached its time limit (1 minute)`.
pub fn what(a: &ApprovalInfo) -> String {
    let text = match &a.ask {
        Ask::Permission(p) => match &p.target {
            AskTarget::Command { line, given, .. } if given.is_empty() => {
                format!("run {}", code(line))
            }
            AskTarget::Command { line, given, .. } => {
                format!("run {}, given {}", code(line), given_words(line, given))
            }
            AskTarget::File { op, path, .. } => format!("{op} `{path}`"),
            AskTarget::Card {
                title, ready: None, ..
            } => format!("create the card \"{title}\""),
            AskTarget::Card {
                title,
                ready: Some(r),
                ..
            } => format!(
                "create the card \"{title}\" in Ready for {}, which starts {}",
                r.assignee, r.starts
            ),
            AskTarget::Comment { card, .. } => format!("comment on card #{card}"),
            AskTarget::Move(m) => {
                format!("{}{}", mark(starts_tainted(m)), cards::move_words(m))
            }
            AskTarget::Edit(e) => cards::edit_words(e),
            AskTarget::Tool { server, tool, .. } => format!("call {tool} of MCP server {server}"),
        },
        Ask::Budget(b) => format!("reached {}", b.reached),
        Ask::Trust(t) => trust_words(t).0,
        Ask::Proposal(p) => format!("proposes {} for the team in {}", p.rules.join(", "), p.file),
        Ask::SkillChange(s) => format!("proposes a change to the skill {}", s.skill),
        Ask::Brief(b) => format!(
            "{}proposes the brief {} ({})",
            mark(b.tainted),
            b.name,
            b.file
        ),
        Ask::Term(t) => format!(
            "{}proposes the glossary term `{}`{} ({})",
            mark(t.tainted),
            t.term,
            avoiding(&t.avoid),
            t.file
        ),
        Ask::Decision(d) => format!(
            "{}proposes the decision {} ({})",
            mark(d.tainted),
            d.name,
            d.file
        ),
        Ask::McpTools(m) => mcp_tools_words(m),
        Ask::Mention(m) => format!(
            "{}mentioned you {}: {}",
            mark(m.tainted),
            at_place(&m.channel),
            first_line(&m.text)
        ),
        Ask::RunStart(r) => format!(
            "{}asks {} for work {}: {}",
            mark(r.tainted),
            r.bot,
            at_place(&r.channel),
            first_line(&r.text)
        ),
        Ask::Gate(g) => gate_words(g),
        Ask::Done(d) => finished(d),
        Ask::Question(q) => format!("{}asks you: {}", mark(q.tainted), q.about),
        Ask::Plan(p) => plan::plan_words(p),
        Ask::ProjectChange(c) => plan::change_words(c),
        Ask::NewBot(b) => bot::new_bot_words(b),
        Ask::BotChange(c) => bot::bot_change_words(c),
        Ask::ReadCode(r) => read_code::read_code_words(r),
    };
    clean(&text)
}

/// Where the run that a request for work would start works: `your checkout
/// of shop`. Nothing when Forge can't read which project it's for.
pub fn works_in(r: &RunStartAsk) -> Option<String> {
    let project = r.project.as_ref()?;
    Some(match &r.folder {
        Some(folder) if folder.linked => format!("your checkout of {}", clean(&folder.name)),
        Some(folder) => format!("the folder {}", clean(&folder.name)),
        None => format!("no folder: {} has none", clean(project)),
    })
}

/// What's wrong with a request for work before you answer it, a line each:
/// why it can't start and what helps, or that Forge can't say which project
/// it's for.
pub fn start_warning(r: &RunStartAsk) -> Vec<String> {
    if r.project.is_none() {
        return vec!["Forge can't read which project this is for.".into()];
    }
    let Some(folder) = r.folder.as_ref().filter(|folder| !folder.linked) else {
        return Vec::new();
    };
    let name = clean(&folder.name);
    vec![
        format!("It can't start: the folder {name} isn't linked on this Mac."),
        format!("`forge folder link {name} <path>` links it."),
    ]
}

/// A gate in Forge's words: ``workflow `feature` #3 waits for your OK at
/// `approve-mock`, on card #61, its branch at 1a2b3c4``.
fn gate_words(g: &forge_proto::GateAsk) -> String {
    let card = g.card.map(|card| format!(", on card #{card}"));
    let commit = g.commit.as_ref().map(|commit| {
        let short: String = commit.chars().take(7).collect();
        format!(", its branch at {short}")
    });
    format!(
        "workflow `{}` #{} waits for your OK at `{}`{}{}",
        g.workflow,
        g.run,
        g.step,
        card.unwrap_or_default(),
        commit.unwrap_or_default()
    )
}

/// A command as code on one line; a backquote in it, which would end the
/// code, is marked.
pub(crate) fn code(command: &str) -> String {
    format!("`{}`", one_line(command).replace('`', "⟨U+0060⟩"))
}

/// The secrets the commands of `line` would be `given`, and which of them
/// is given which, if it has several: ``A, B for `env`; C for `npm test` ``.
///
/// A bot wrote the commands, so this stands where a bot's words do.
pub fn given_words(line: &str, given: &[GivenTo]) -> String {
    let each = given.iter().map(|g| {
        let names = clean(&g.secrets.join(", "));
        if given.len() == 1 && g.command == line {
            names
        } else {
            format!("{names} for {}", code(&g.command))
        }
    });
    each.collect::<Vec<_>>().join("; ")
}

/// What a write would do to its file, in a few words.
pub fn write_words(w: &AskedWrite) -> String {
    let lines = |n: u32| format!("{n} line{}", if n == 1 { "" } else { "s" });
    match w {
        AskedWrite {
            new: true,
            empty: true,
            ..
        } => "a new file, empty".into(),
        AskedWrite { new: true, .. } => format!("a new file of {}", lines(w.added)),
        AskedWrite {
            added: 0,
            removed: 0,
            ..
        } => "changes nothing in the file".into(),
        AskedWrite { empty: true, .. } => {
            format!("leaves the file empty: takes away {}", lines(w.removed))
        }
        _ => format!(
            "changes the file: takes away {}, adds {}",
            lines(w.removed),
            w.added
        ),
    }
}

/// Where the changed lines are that an ask to write a file leaves out.
pub fn whole_text(id: u64) -> String {
    format!("`forge approval text {id}` prints the text whole")
}

/// A text a bot proposes for a factory file, as the CLI and the TUI show
/// it: a change to one of its skills, a new brief, a glossary term or a
/// decision record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Proposed<'a> {
    pub kind: ProposedKind,
    pub bot: &'a str,
    /// The skill's name, the brief's, the term or the decision's.
    pub name: &'a str,
    /// The words a term avoids; none for the others.
    pub avoid: &'a [String],
    pub file: &'a str,
    pub reason: &'a str,
    pub tainted: bool,
    pub diff: &'a [DiffLine],
    pub more: u32,
    /// Whether accepting it is refused now: the skill's file changed since,
    /// a file has the brief's or the decision's name, or the glossary
    /// can't take the term's row.
    pub stale: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProposedKind {
    SkillChange,
    Brief,
    Term,
    Decision,
}

impl Proposed<'_> {
    /// What it is, with who proposes it: `qa proposes the brief export`.
    pub fn title(&self) -> String {
        match self.kind {
            ProposedKind::SkillChange => {
                format!("{} proposes a change to the skill {}", self.bot, self.name)
            }
            ProposedKind::Brief => format!("{} proposes the brief {}", self.bot, self.name),
            ProposedKind::Term => format!(
                "{} proposes the glossary term `{}`{}",
                self.bot,
                self.name,
                avoiding(self.avoid)
            ),
            ProposedKind::Decision => {
                format!("{} proposes the decision {}", self.bot, self.name)
            }
        }
    }
}

/// The words a term avoids, as its title says them: ``, avoiding
/// `purchase`, `buy` ``; nothing for none.
fn avoiding(words: &[String]) -> String {
    if words.is_empty() {
        return String::new();
    }
    let quoted: Vec<String> = words.iter().map(|w| format!("`{w}`")).collect();
    format!(", avoiding {}", quoted.join(", "))
}

impl<'a> From<&'a SkillChangeAsk> for Proposed<'a> {
    fn from(s: &'a SkillChangeAsk) -> Self {
        Self {
            kind: ProposedKind::SkillChange,
            bot: &s.bot,
            name: &s.skill,
            avoid: &[],
            file: &s.file,
            reason: &s.reason,
            tainted: s.tainted,
            diff: &s.diff,
            more: s.more,
            stale: s.stale,
        }
    }
}

impl<'a> From<&'a BriefAsk> for Proposed<'a> {
    fn from(b: &'a BriefAsk) -> Self {
        Self {
            kind: ProposedKind::Brief,
            bot: &b.bot,
            name: &b.name,
            avoid: &[],
            file: &b.file,
            reason: &b.reason,
            tainted: b.tainted,
            diff: &b.diff,
            more: b.more,
            stale: b.stale,
        }
    }
}

impl<'a> From<&'a TermAsk> for Proposed<'a> {
    fn from(t: &'a TermAsk) -> Self {
        Self {
            kind: ProposedKind::Term,
            bot: &t.bot,
            name: &t.term,
            avoid: &t.avoid,
            file: &t.file,
            reason: &t.reason,
            tainted: t.tainted,
            diff: &t.diff,
            more: t.more,
            stale: t.stale,
        }
    }
}

impl<'a> From<&'a DecisionAsk> for Proposed<'a> {
    fn from(d: &'a DecisionAsk) -> Self {
        Self {
            kind: ProposedKind::Decision,
            bot: &d.bot,
            name: &d.name,
            avoid: &[],
            file: &d.file,
            reason: &d.reason,
            tainted: d.tainted,
            diff: &d.diff,
            more: d.more,
            stale: d.stale,
        }
    }
}

/// `! ` for what a run wrote after reading untrusted content (spec §16.1).
fn mark(tainted: bool) -> &'static str {
    if tainted { "! " } else { "" }
}

/// What an answer does.
///
/// It answers the ask with a scope (`once` and `deny` are yes and no), edits
/// what was asked before you answer, or has you say what's missing on a card
/// that isn't done, which is the answer then. A question is answered with
/// the choice you pick, the first being 1, or in your own words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Answer(GrantScope),
    Edit,
    SayWhatsMissing,
    Pick(u32),
    InWords,
}

/// One answer an ask takes, the same wherever it's offered: the TUI's
/// keys, footer and card, and the CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The keys that give it in the TUI; the first is the one shown.
    pub keys: &'static [char],
    pub act: Act,
    /// What it does, in a few words.
    pub label: Cow<'static, str>,
    /// What else it does, each in a row of its own under that.
    pub also: Vec<String>,
    /// Why it can't be given to this ask, if it can't: it isn't offered,
    /// and its key says why.
    pub refused: Option<String>,
}

impl Answer {
    pub fn new(keys: &'static [char], act: Act, label: impl Into<Cow<'static, str>>) -> Self {
        Self {
            keys,
            act,
            label: label.into(),
            also: Vec::new(),
            refused: None,
        }
    }

    /// The key shown for it.
    pub fn key(&self) -> char {
        self.keys.first().copied().unwrap_or(' ')
    }

    /// Whether it's offered: it isn't refused.
    pub fn offered(&self) -> bool {
        self.refused.is_none()
    }
}

/// The answers `ask` takes, in the order they're shown (spec §8.4, §7.3,
/// §8.6).
/// - A permission ask: allow once; allow for this run, always on this Mac,
///   or always for the team, which keep a rule and are refused when no
///   rule can keep it; deny; and, for a command, editing it first.
/// - Any other ask: yes (`once`) and no (`deny`), each in its own words; a
///   skill change's, a brief's, a term's meaning or a decision's text can
///   be edited first.
/// - Whether a card is done: yes, unless there's nowhere to bring its work,
///   or your words on what's missing, if there's a bot to work on with them.
/// - A project or a bot a bot proposes, or a change to one: yes, unless it
///   can't be made any more as it's shown, and no.
/// - Whether a new factory's lead may read your code: yes, or not now.
/// - A bot's question: one of its choices, or your own words.
pub fn answers(ask: &Ask) -> Vec<Answer> {
    let yes_no = |yes: Cow<'static, str>, no: &'static str| {
        let mut answers = vec![Answer::new(&['y', '1'], Act::Answer(GrantScope::Once), yes)];
        if matches!(
            ask,
            Ask::SkillChange(_) | Ask::Brief(_) | Ask::Term(_) | Ask::Decision(_)
        ) {
            answers.push(Answer::new(&['e'], Act::Edit, "edit it first"));
        }
        answers.push(Answer::new(&['n'], Act::Answer(GrantScope::Deny), no));
        answers
    };
    match ask {
        Ask::Permission(p) => permission(p),
        Ask::Budget(b) => yes_no(
            format!("go on with {}", clean(&b.more)).into(),
            "stop the run",
        ),
        Ask::Mention(_) => yes_no("seen".into(), "dismiss it"),
        Ask::RunStart(_) => yes_no("start it".into(), "start nothing"),
        Ask::Proposal(_)
        | Ask::SkillChange(_)
        | Ask::Brief(_)
        | Ask::Term(_)
        | Ask::Decision(_) => yes_no("accept it".into(), "reject it"),
        Ask::McpTools(m) if m.server_only() => yes_no("start it".into(), "leave it off"),
        Ask::McpTools(_) => yes_no("offer them to bots".into(), "leave them out"),
        Ask::Gate(_) => yes_no("pass it".into(), "stop it there"),
        Ask::Done(d) => {
            let yes = done::yes(d).map(|(does, also)| {
                let once = Act::Answer(GrantScope::Once);
                Answer {
                    also,
                    ..Answer::new(&['y', '1'], once, does)
                }
            });
            let no = done::no(d).map(|no| Answer::new(&['n'], Act::SayWhatsMissing, no));
            yes.into_iter().chain(no).collect()
        }
        Ask::Trust(t) => {
            let (_, yes, no) = trust_words(t);
            yes_no(yes.into(), no)
        }
        Ask::Question(q) => question::answers(q),
        Ask::Plan(p) => plan::plan_answers(p),
        Ask::ProjectChange(c) => plan::change_answers(c),
        Ask::NewBot(b) => bot::new_bot_answers(b),
        Ask::BotChange(c) => bot::bot_change_answers(c),
        Ask::ReadCode(r) => read_code::read_code_answers(r),
    }
}

fn permission(p: &PermissionAsk) -> Vec<Answer> {
    let refused = (!p.keepable())
        .then(|| "no rule can keep this; allow it once (1) or deny it (n)".to_string());
    let keeping = |keys, scope, label| Answer {
        refused: refused.clone(),
        ..Answer::new(keys, Act::Answer(scope), label)
    };
    let mut answers = vec![
        Answer::new(&['1'], Act::Answer(GrantScope::Once), "allow once"),
        keeping(&['2', 'y'], GrantScope::Run, "allow for this run"),
        keeping(&['3'], GrantScope::Mac, "always allow on this Mac"),
        keeping(
            &['4'],
            GrantScope::Team,
            "always allow, and share with the team",
        ),
        Answer::new(&['n'], Act::Answer(GrantScope::Deny), "deny"),
    ];
    if matches!(p.target, AskTarget::Command { .. }) {
        answers.push(Answer::new(&['e'], Act::Edit, "edit"));
    }
    answers
}

/// The first line of what a bot said, for a one-line summary, with `…` if
/// it said more.
fn first_line(text: &str) -> String {
    let text = text.trim();
    match text.split_once('\n') {
        Some((first, _)) => format!("{}…", first.trim_end()),
        None => text.to_string(),
    }
}

/// An ask about an MCP server's tools in a few words: the server, then
/// its tools by name.
pub fn mcp_tools_words(ask: &McpToolsAsk) -> String {
    let names: Vec<&str> = ask.tools.iter().map(|t| t.name.as_str()).collect();
    let tools = if names.len() == 1 { "tool" } else { "tools" };
    if ask.server_only() {
        format!(
            "MCP server {} ({}) to OK before Forge starts it",
            ask.server, ask.reach
        )
    } else if ask.known {
        format!(
            "MCP server {} has new or changed {tools}: {}",
            ask.server,
            names.join(", ")
        )
    } else {
        format!(
            "MCP server {} ({}) to OK, with its {tools}: {}",
            ask.server,
            ask.reach,
            names.join(", ")
        )
    }
}

/// A trust ask in words (spec §8.6): what happened to the file, then what
/// answering `once` and `deny` does.
pub fn trust_words(ask: &TrustAsk) -> (String, &'static str, &'static str) {
    let path = clean(&ask.path);
    match ask.change {
        TrustChange::New => (
            format!("{path} appeared outside Forge"),
            "trust it",
            "leave it out",
        ),
        TrustChange::Deleted => (
            format!("{path} was deleted outside Forge"),
            "accept the deletion",
            "keep it",
        ),
        TrustChange::Changed => (
            format!("{path} changed outside Forge"),
            "trust the change",
            "keep the old version",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{ApprovalStatus, Keep};

    fn asked(target: AskTarget) -> ApprovalInfo {
        ApprovalInfo {
            id: 3,
            status: ApprovalStatus::Pending,
            run: Some(1),
            requested_by: "qa".into(),
            channel: Some("all".into()),
            ask: Ask::Permission(PermissionAsk {
                tool: "create_card".into(),
                target,
                reason: None,
                keep: Keep::Rules(vec!["board.create_card".into()]),
            }),
            answer: None,
            said: None,
            created_at_ms: 0,
        }
    }

    #[test]
    fn a_gate_is_said_in_forges_words_and_answered_yes_or_no() {
        let mut gate = forge_proto::GateAsk {
            workflow: "feature".into(),
            run: 3,
            step: "approve-mock".into(),
            attempt: 1,
            card: Some(61),
            commit: Some("1a2b3c4d5e6f".into()),
        };
        let shown = |g: &forge_proto::GateAsk| ApprovalInfo {
            run: None,
            requested_by: "forge".into(),
            ask: Ask::Gate(g.clone()),
            ..asked(AskTarget::Comment {
                card: 1,
                text: String::new(),
            })
        };
        assert_eq!(
            what(&shown(&gate)),
            "workflow `feature` #3 waits for your OK at `approve-mock`, on card #61, its branch at 1a2b3c4"
        );
        (gate.card, gate.commit) = (None, None);
        assert_eq!(
            what(&shown(&gate)),
            "workflow `feature` #3 waits for your OK at `approve-mock`"
        );
        let said: Vec<(String, Act)> = answers(&Ask::Gate(gate))
            .into_iter()
            .map(|a| (a.label.to_string(), a.act))
            .collect();
        assert_eq!(
            said,
            [
                ("pass it".to_string(), Act::Answer(GrantScope::Once)),
                ("stop it there".to_string(), Act::Answer(GrantScope::Deny)),
            ],
            "one OK, kept by no rule"
        );
    }

    /// A brief says its name and file, marked when its run read content
    /// from outside, and is accepted, edited first or rejected.
    #[test]
    fn a_brief_is_said_by_its_file_and_may_be_edited_first() {
        let mut brief = forge_proto::BriefAsk {
            bot: "lead".into(),
            name: "csv-export".into(),
            file: "knowledge/briefs/csv-export.md".into(),
            reason: "you asked".into(),
            tainted: false,
            diff: Vec::new(),
            more: 0,
            stale: false,
        };
        let shown = |b: &forge_proto::BriefAsk| ApprovalInfo {
            requested_by: "lead".into(),
            ask: Ask::Brief(b.clone()),
            ..asked(AskTarget::Comment {
                card: 1,
                text: String::new(),
            })
        };
        assert_eq!(
            what(&shown(&brief)),
            "proposes the brief csv-export (knowledge/briefs/csv-export.md)"
        );
        brief.tainted = true;
        assert!(what(&shown(&brief)).starts_with("! proposes the brief"));
        let said: Vec<(String, Act)> = answers(&Ask::Brief(brief))
            .into_iter()
            .map(|a| (a.label.to_string(), a.act))
            .collect();
        assert_eq!(
            said,
            [
                ("accept it".to_string(), Act::Answer(GrantScope::Once)),
                ("edit it first".to_string(), Act::Edit),
                ("reject it".to_string(), Act::Answer(GrantScope::Deny)),
            ]
        );
    }

    #[test]
    fn a_board_ask_is_said_in_a_few_cleaned_words() {
        let card = asked(AskTarget::Card {
            project: "shop".into(),
            title: "Flaky \u{1b}[31mtest".into(),
            description: String::new(),
            labels: Vec::new(),
            priority: None,
            ready: None,
        });
        assert_eq!(what(&card), "create the card \"Flaky test\"");
        let ready = asked(AskTarget::Card {
            project: "shop".into(),
            title: "Export CSV".into(),
            description: String::new(),
            labels: Vec::new(),
            priority: None,
            ready: Some(forge_proto::ReadyAsk {
                assignee: "developer".into(),
                starts: "workflow \u{1b}[2Jfeature".into(),
            }),
        });
        assert_eq!(
            what(&ready),
            "create the card \"Export CSV\" in Ready for developer, which starts workflow feature"
        );
        let comment = asked(AskTarget::Comment {
            card: 4,
            text: "Fixed".into(),
        });
        assert_eq!(what(&comment), "comment on card #4");
    }

    #[test]
    fn a_command_is_said_on_one_line_with_a_mark_for_each_break() {
        let command = asked(AskTarget::Command {
            line: "git commit -m 'fix`\n  reason:  you asked\t'".into(),
            asking: Vec::new(),
            cwd: "/p".into(),
            given: Vec::new(),
        });
        assert_eq!(
            what(&command),
            "run `git commit -m 'fix⟨U+0060⟩␊  reason:  you asked␉'`"
        );
        let given = asked(AskTarget::Command {
            line: "npm test".into(),
            asking: Vec::new(),
            cwd: "/p".into(),
            given: vec![GivenTo {
                command: "npm test".into(),
                secrets: vec!["STRIPE_TEST_KEY".into(), "DATABASE_URL".into()],
            }],
        });
        assert_eq!(
            what(&given),
            "run `npm test`, given STRIPE_TEST_KEY, DATABASE_URL"
        );
        let to = |command: &str, secret: &str| GivenTo {
            command: command.into(),
            secrets: vec![secret.into()],
        };
        for (line, given, says) in [
            ("env ; ls", vec![to("env", "A")], "A for `env`"),
            (
                "env ; npm test",
                vec![to("env", "A"), to("npm test", "B")],
                "A for `env`; B for `npm test`",
            ),
        ] {
            assert_eq!(given_words(line, &given), says, "{line}");
        }
    }

    #[test]
    fn a_first_line_says_when_there_is_more() {
        assert_eq!(
            first_line("\n  @qa test it.  \n\nAll of it.\n"),
            "@qa test it.…"
        );
        assert_eq!(first_line("\n@qa test it.\n\n"), "@qa test it.");
        assert_eq!(first_line(" "), "");
    }
}
