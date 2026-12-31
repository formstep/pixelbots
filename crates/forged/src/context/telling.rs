//! How Forge tells a bot what it knows from the store: facts in Forge's own
//! words, a line each, and after them, in one fence (spec §16.1), what others
//! than Forge wrote of them, each line named by what it's of.

use super::untrusted;
use crate::asks;
use crate::runs::trust;
use forge_core::approval::{Ask, TrustChange};
use forge_core::board::Who;
use forge_core::redact::Redactor;
use forge_core::run::{RunStatus, WaitReason};
use forge_core::text::{in_a_line, start};
use forge_store::cards::{Authors, Card};
use forge_store::runs::Run;
use std::fmt::Write as _;

/// The most of a text someone wrote, such as a title.
const MAX_TEXT: usize = 160;

/// What stands in the place of words that were left out.
pub(super) const LEFT_OUT: &str = "; its words are left out: it read outside content";

/// What stands in the place of a new factory file's name.
pub(super) const NAMELESS: &str =
    "; it's about a new file, whose name is left out: Forge doesn't know who chose it";

/// What becomes of words written after reading untrusted content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outside {
    /// They're told, and taint whoever reads them.
    Taints,
    /// They're left out, and whoever reads the rest stays clean.
    LeftOut,
}

/// The telling of it, as it's written.
pub(super) struct Telling<'a> {
    pub now_ms: i64,
    pub secrets: &'a Redactor,
    pub outside: Outside,
    /// Forge's own words.
    facts: String,
    /// What others wrote, a line each.
    written: Vec<String>,
    /// What in it taints whoever reads it.
    sources: Vec<String>,
}

impl<'a> Telling<'a> {
    pub fn new(now_ms: i64, secrets: &'a Redactor, outside: Outside) -> Self {
        Self {
            now_ms,
            secrets,
            outside,
            facts: String::new(),
            written: Vec::new(),
            sources: Vec::new(),
        }
    }

    /// All of it as one text, and what in it taints whoever reads it.
    pub fn told(self) -> (String, Vec<String>) {
        let mut text = self.facts;
        if !self.written.is_empty() {
            let _ = write!(
                text,
                "\nWhat others than Forge wrote of these. {}",
                untrusted(&self.written.join("\n"))
            );
        }
        (text.trim_end().to_string(), self.sources)
    }

    /// Take the secrets out of Forge's facts too, as a tool's result has
    /// them: a name in them, such as a column's, may be one. That words were
    /// left out stays said, whatever a `.env` file has.
    pub fn clear_facts(&mut self) {
        let clear = |facts: &str| {
            let facts = facts.split(NAMELESS).map(|text| self.secrets.redact(text));
            facts.collect::<Vec<_>>().join(NAMELESS)
        };
        let facts: Vec<_> = self.facts.split(LEFT_OUT).map(clear).collect();
        self.facts = facts.join(LEFT_OUT);
    }

    /// A line of Forge's by itself.
    pub fn line(&mut self, text: &str) {
        let _ = writeln!(self.facts, "{text}");
    }

    /// A list of Forge's facts: `lines`, the newest of `all`.
    pub fn newest(&mut self, of: &str, lines: Vec<String>, all: usize) {
        self.list(of, ", newest first", lines, all);
    }

    /// A list of Forge's facts: `lines`, the first of `all`, in the order
    /// `ordered` says.
    pub fn list(&mut self, of: &str, ordered: &str, lines: Vec<String>, all: usize) {
        if lines.is_empty() && all == 0 {
            let _ = writeln!(self.facts, "{of}: none.");
            return;
        }
        let _ = writeln!(self.facts, "{of}{ordered}:");
        let more = all - lines.len();
        for line in lines {
            let _ = writeln!(self.facts, "- {line}");
        }
        if more > 0 {
            let _ = writeln!(self.facts, "- and {more} more");
        }
    }

    /// Whether what `source` says taints a reader is read all the same.
    fn reads(&mut self, source: String) -> bool {
        match self.outside {
            Outside::Taints => {
                self.sources.push(source);
                true
            }
            Outside::LeftOut => false,
        }
    }

    /// What someone else than Forge wrote of `what`, with why it taints a
    /// reader, if it does. What it gives goes at the end of its fact.
    pub fn wrote(&mut self, what: &str, text: &str, tainted: Option<String>) -> &'static str {
        if tainted.is_some_and(|source| !self.reads(source)) {
            return LEFT_OUT;
        }
        let line = format!("{what}: {}", self.one_line(text));
        if !self.written.contains(&line) {
            self.written.push(line);
        }
        ""
    }

    /// `text` on one line, without secrets, and no longer than it needs to
    /// be to know it by. They're looked for on the line too: one space for
    /// each run of blanks may spell one that `text` didn't.
    pub fn one_line(&self, text: &str) -> String {
        let line = in_a_line(&self.secrets.redact(text));
        start(&self.secrets.redact(&line), MAX_TEXT)
    }

    /// `card` by its number and its title, which is among what bots wrote if
    /// one did, and what goes at the end of its fact.
    pub fn card(&mut self, card: &Card, by: &Authors) -> (String, &'static str) {
        let name = format!("card #{}", card.number);
        let tainted = trust::of_cards([card]).pop();
        if let Who::Bot(_) = by.title {
            let left_out = self.wrote(&format!("title of {name}"), &card.title, tainted);
            return (name, left_out);
        }
        if tainted.is_some_and(|source| !self.reads(source)) {
            return (name, LEFT_OUT);
        }
        (format!("{name} \"{}\"", self.one_line(&card.title)), "")
    }

    /// Why `run`, which `how` says ended, ended so, if that was written
    /// down.
    pub fn why(&mut self, run: &Run, how: &str) -> &'static str {
        let Some(why) = run.error.as_deref() else {
            return "";
        };
        let what = format!("why run #{} {how}", run.number);
        self.wrote(&what, why, trust::of_run(run))
    }

    /// What ask `id` of `by` asks, `tainted` if that was written after
    /// reading untrusted content.
    ///
    /// Of a factory file that no version you trusted has, not even the name
    /// is told: whoever made it chose that, and may have read such content.
    pub fn ask(&mut self, id: i64, by: &str, ask: &Ask, tainted: bool) -> &'static str {
        if matches!(ask, Ask::Trust(file) if file.change == TrustChange::New) {
            return NAMELESS;
        }
        let what = what_is_asked(by, ask, self.secrets);
        let tainted = tainted.then(|| format!("ask {id}, written after reading untrusted content"));
        self.wrote(&format!("ask {id}"), &what, tainted)
    }

    /// A run that was cut off, `of` whichever bot if that needs saying: as
    /// [`stands`] has it, with since when.
    pub fn cut_off(&self, run: &Run, of: &str) -> String {
        let since = self.ago(run.updated_at_ms);
        format!(
            "run #{}{of}{} was cut off {since}, and goes on once the person resumes it",
            run.number,
            on(run.card)
        )
    }

    /// How long before now `then_ms` was, in the largest whole unit.
    pub fn ago(&self, then_ms: i64) -> String {
        match lasted(self.now_ms - then_ms) {
            Some(passed) => format!("{passed} ago"),
            None => "just now".into(),
        }
    }
}

/// `ms` in its largest whole unit; `None` if that's less than a minute.
pub(super) fn lasted(ms: i64) -> Option<String> {
    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;
    const DAY: i64 = 24 * HOUR;
    let (n, unit) = match ms {
        ..MINUTE => return None,
        MINUTE..HOUR => (ms / MINUTE, "minute"),
        HOUR..DAY => (ms / HOUR, "hour"),
        _ => (ms / DAY, "day"),
    };
    let s = if n == 1 { "" } else { "s" };
    Some(format!("{n} {unit}{s}"))
}

/// How a run that hasn't ended stands.
pub(super) fn stands(run: &Run) -> &'static str {
    match (run.status, run.wait_reason) {
        (RunStatus::Waiting, Some(reason)) => match reason {
            WaitReason::Permission | WaitReason::Gate | WaitReason::Budget | WaitReason::You => {
                "waits for the person's answer"
            }
            WaitReason::Question => "waits for another bot's answer",
            WaitReason::Provider => "waits for the person's Claude limit to reset",
            WaitReason::GoOn => {
                "waits for the person's word that it may go on after their Claude limit"
            }
            WaitReason::Start => "waits for Claude Code to start",
        },
        (RunStatus::Queued, _) => "waits for its turn",
        (status, _) if waits_to_be_resumed(status) => {
            "was cut off, and goes on once the person resumes it"
        }
        _ => "is running",
    }
}

/// How a run that has ended did.
pub(super) fn ended(run: &Run) -> &'static str {
    match run.status {
        RunStatus::Completed => "completed",
        RunStatus::Failed => "failed",
        RunStatus::Rejected => "was rejected",
        _ => "was stopped",
    }
}

/// Whether a run at `status` goes on only once you resume it.
pub(super) fn waits_to_be_resumed(status: RunStatus) -> bool {
    matches!(status, RunStatus::Suspended | RunStatus::Interrupted)
}

/// ` on card #12`, for a card's own run or workflow run.
pub(super) fn on(card: Option<i64>) -> String {
    let on = card.map(|card| format!(" on card #{card}"));
    on.unwrap_or_default()
}

/// What `by` asks you with `ask`, on a line.
fn what_is_asked(by: &str, ask: &Ask, secrets: &Redactor) -> String {
    match ask {
        Ask::Permission(a) => asks::asking(by, a, secrets),
        Ask::Budget(a) => format!("{by} reached {} and asks for {}", a.reached, a.more),
        Ask::Mention(a) => format!("{by} wrote to the person: {}", a.text),
        Ask::RunStart(a) => format!("{by} asks {} for work: {}", a.bot, a.text),
        Ask::Proposal(a) => format!("{by} proposes the rules {}", a.rules.join(", ")),
        Ask::SkillChange(a) => {
            format!(
                "{by} proposes a change to the skill {}: {}",
                a.skill, a.reason
            )
        }
        Ask::Brief(a) => format!("{by} proposes the brief {}: {}", a.name, a.reason),
        Ask::Term(a) => format!("{by} proposes the term {}: {}", a.term, a.reason),
        Ask::Decision(a) => format!("{by} proposes the decision {}: {}", a.name, a.reason),
        Ask::Trust(a) => format!("the file {} changed", a.path),
        Ask::McpTools(a) => format!("the tools of the MCP server {}", a.server),
        Ask::Gate(a) => format!("a gate of the workflow {}, run #{}", a.workflow, a.run),
        // By its number alone: the title and what was said last may be a
        // tainted run's words, also if the run that asks is clean.
        Ask::Done(a) => format!("whether card #{} is done, as its work has ended", a.card),
        Ask::Question(a) => format!("{by} asks the person about {}: {}", a.about, a.question),
        Ask::Plan(a) => a.what(),
        Ask::ProjectChange(a) => a.what(),
        Ask::NewBot(a) => a.what(),
        Ask::BotChange(a) => a.what(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_one_line_spells_is_hidden_before_the_cut() {
        let secrets = Redactor::default().and_found(["correct horse battery".into()]);
        let telling = Telling::new(0, &secrets, Outside::LeftOut);
        let before = "x".repeat(MAX_TEXT - 15);
        for blanks in ["  ", "\u{a0}", "\u{2800}"] {
            let text = format!("{before} correct{blanks}horse battery");
            assert_eq!(telling.one_line(&text), format!("{before} [redacted]"));
        }
    }

    #[test]
    fn facts_are_cleared_but_say_still_that_words_were_left_out() {
        let found = [
            "developer",
            "outside content",
            "words are left out",
            "name is left out",
        ];
        let secrets = Redactor::default().and_found(found.map(String::from));
        let mut telling = Telling::new(0, &secrets, Outside::LeftOut);
        telling.line(&format!("- run #1 of developer failed{LEFT_OUT}"));
        telling.line(&format!("- ask 3 of developer{NAMELESS}"));
        telling.line("- card #2; its bot is developer");
        telling.clear_facts();
        let told = "- run #1 of [redacted] failed; its words are left out: it read outside \
                    content\n- ask 3 of [redacted]; it's about a new file, whose name is left \
                    out: Forge doesn't know who chose it\n- card #2; its bot is [redacted]";
        assert_eq!(telling.told().0, told);
    }
}
