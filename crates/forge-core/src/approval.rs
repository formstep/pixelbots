//! Things waiting on you (spec §3 *Waiting item*, §8.4, Appendix A).
//!
//! An approval is created when a run needs your answer: a permission ask, a
//! budget that ran out, a factory file that changed outside Forge. Its ask
//! says what is asked; your answer says what is allowed and for how long.

mod bot;
mod cards;
mod done;
mod ending;
mod permission;
pub mod plan;
mod question;
mod read_code;
mod references;
mod via;

pub use bot::{BotChangeAsk, NewBotAsk};
pub use cards::{CardAsked, EditAsk, MoveAsk, SetsOff, StartAsk, Was};
pub use done::{
    AfterDone, Agreed, DoneAsk, DoneBranch, DoneChanged, EditedFile, LastSaid, StaysAsk,
};
pub use ending::{AskEnded, Ending};
pub use permission::{AskTarget, AskedWrite, Keep, PermissionAsk, ReadyAsk};
pub use plan::{PlanAsk, ProjectChangeAsk};
pub use question::{MAX_IN_A_RUN as MAX_QUESTIONS, QuestionAsk, Said, Unasked};
pub use read_code::ReadCodeAsk;
pub use references::References;
pub use via::{Signed, Via};

use crate::budget::Exhausted;
use crate::chat::Trust;
use crate::text::start;
use crate::trust::DiskState;
use serde::{Deserialize, Serialize};

str_enum!(
    /// What an approval asks.
    ApprovalKind {
        /// A run start you must confirm (a mention written by a bot, M2).
        RunStart => "run_start",
        /// A command, file, git or board action the bot's rules don't allow.
        Permission => "permission",
        /// A workflow gate (M5).
        Gate => "gate",
        /// A run interrupted by a crash.
        Interrupted => "interrupted",
        /// A proposed change to a shared file (M2).
        Proposal => "proposal",
        /// A factory file that changed outside Forge (spec §8.6).
        Trust => "trust",
        /// A connection that needs signing in again (M3).
        Reconnect => "reconnect",
        /// A workflow step that failed its attempts (M5).
        Escalation => "escalation",
        /// A run that reached a budget and asks to continue (spec §7.3).
        Budget => "budget",
        /// A bot that mentioned you in what it said (spec §6.2): to read,
        /// then clear.
        Mention => "mention",
        /// A change a bot proposes to one of its skills (spec §5.4).
        SkillChange => "skill_change",
        /// An MCP server's tools bots aren't offered until you OK them
        /// (spec §11).
        McpTools => "mcp_tools",
        /// A new brief a bot proposes for `knowledge/briefs/` (ADR 19).
        Brief => "brief",
        /// A glossary term a bot proposes for `knowledge/GLOSSARY.md`
        /// (spec §5.4, ADR 24).
        Term => "term",
        /// A decision record a bot proposes for `knowledge/adr/` (ADR 24).
        Decision => "decision",
        /// A card whose work ended by itself: whether it's done (ADR 46).
        Done => "done",
        /// A bot's question to you (spec §5.5): it's answered, never
        /// allowed or denied.
        Question => "question",
        /// A project a bot proposes, with its first cards (ADR 50).
        Plan => "plan",
        /// A change a bot proposes to a project's bots or instructions.
        ProjectChange => "project_change",
        /// A new bot a bot proposes, by itself (ADR 51).
        NewBot => "new_bot",
        /// New instructions a bot proposes for a bot there is.
        BotChange => "bot_change",
        /// Whether a new factory's lead may read your code (spec §13.1).
        ReadCode => "read_code",
    }
);

str_enum!(
    ApprovalStatus {
        Pending => "pending",
        Approved => "approved",
        Rejected => "rejected",
        /// Nobody answered before the run ended, or, for one about a card,
        /// before the card was moved or worked on again.
        Expired => "expired",
        /// A newer approval took its place.
        Superseded => "superseded",
    }
);

str_enum!(
    /// Your answer to a permission ask (spec §8.4). Approving a run never adds
    /// a permission; only these answers do.
    GrantScope {
        /// This one call.
        Once => "once",
        /// Every matching call in this run.
        Run => "run",
        /// Always, for this bot, on this Mac (`local.toml`).
        Mac => "mac",
        /// Always, for everyone: a proposal to the bot's `bot.toml`.
        Team => "team",
        /// No.
        Deny => "deny",
    }
);

str_enum!(
    /// How a factory file changed outside Forge.
    TrustChange {
        Changed => "changed",
        New => "new",
        Deleted => "deleted",
    }
);

/// What an approval asks, by kind. The kinds not here (run starts, gates,
/// reconnects, escalations) come with the milestones that build them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    Permission(PermissionAsk),
    Budget(BudgetAsk),
    Trust(TrustAsk),
    Proposal(ProposalAsk),
    Mention(MentionAsk),
    RunStart(RunStartAsk),
    /// A change a bot proposes to one of its skills: a proposal too.
    SkillChange(SkillChangeAsk),
    /// An MCP server's tools to OK before bots are offered them.
    McpTools(McpToolsAsk),
    /// A workflow run waiting for your OK at a gate.
    Gate(GateAsk),
    /// A new brief a bot proposes: a proposal too.
    Brief(BriefAsk),
    /// A glossary term a bot proposes: a proposal too.
    Term(TermAsk),
    /// A decision record a bot proposes: a proposal too.
    Decision(DecisionAsk),
    /// Whether a card whose work ended is done.
    Done(Box<DoneAsk>),
    /// A bot's question, which its run waits for your answer to.
    Question(QuestionAsk),
    /// A project a bot proposes: made whole by your yes, or not at all.
    Plan(Box<PlanAsk>),
    /// A change a bot proposes to a project.
    ProjectChange(Box<ProjectChangeAsk>),
    /// A new bot a bot proposes: your yes writes its files.
    NewBot(Box<NewBotAsk>),
    /// New instructions a bot proposes for a bot there is.
    BotChange(Box<BotChangeAsk>),
    /// Whether a new factory's lead may read your code: Forge's own ask.
    ReadCode(ReadCodeAsk),
}

impl Ask {
    pub fn kind(&self) -> ApprovalKind {
        match self {
            Self::Permission(_) => ApprovalKind::Permission,
            Self::Budget(_) => ApprovalKind::Budget,
            Self::Trust(_) => ApprovalKind::Trust,
            Self::Proposal(_) => ApprovalKind::Proposal,
            Self::SkillChange(_) => ApprovalKind::SkillChange,
            Self::Mention(_) => ApprovalKind::Mention,
            Self::RunStart(_) => ApprovalKind::RunStart,
            Self::McpTools(_) => ApprovalKind::McpTools,
            Self::Gate(_) => ApprovalKind::Gate,
            Self::Brief(_) => ApprovalKind::Brief,
            Self::Term(_) => ApprovalKind::Term,
            Self::Decision(_) => ApprovalKind::Decision,
            Self::Done(_) => ApprovalKind::Done,
            Self::Question(_) => ApprovalKind::Question,
            Self::Plan(_) => ApprovalKind::Plan,
            Self::ProjectChange(_) => ApprovalKind::ProjectChange,
            Self::NewBot(_) => ApprovalKind::NewBot,
            Self::BotChange(_) => ApprovalKind::BotChange,
            Self::ReadCode(_) => ApprovalKind::ReadCode,
        }
    }
}

/// A workflow run at a gate (ADR 17): `once` passes the step, `deny` fails
/// it. Forge's words and facts only: no step's output is in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateAsk {
    pub workflow: String,
    /// The workflow run, by number.
    pub run: i64,
    pub step: String,
    /// The attempt at the step it asks for.
    pub attempt: u32,
    /// The card it works on, by number.
    #[serde(default)]
    pub card: Option<i64>,
    /// The commit its branch is at, if it works in one.
    #[serde(default)]
    pub commit: Option<String>,
}

/// An MCP server's tools that bots aren't offered until you OK them.
///
/// Every tool of a server you haven't OK'd as `mcp/servers.toml` now has
/// it, else the tools that are new or changed since you did (spec §11).
/// Without tools, a server you haven't OK'd that Forge hasn't started:
/// its tools are listed, and asked about, once you OK it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpToolsAsk {
    pub server: String,
    /// Where it is: its command line or address.
    pub reach: String,
    /// The rest of its entry, a line each (`env = ["SSH_AUTH_SOCK"]`),
    /// which an OK covers too.
    #[serde(default)]
    pub settings: Vec<String>,
    /// The hash of its entry asked about: an OK is for this entry only.
    pub entry: String,
    /// Whether you OK'd the server as its entry now is; if not, every tool
    /// it has is asked about.
    pub known: bool,
    pub tools: Vec<McpToolAsked>,
}

impl McpToolsAsk {
    /// Whether it asks about the server alone, before it's started.
    pub fn server_only(&self) -> bool {
        !self.known && self.tools.is_empty()
    }
}

/// One tool asked about, as the model would be shown it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpToolAsked {
    pub name: String,
    /// The version asked about (the tool's hash).
    pub hash: String,
    pub description: String,
    /// Its arguments' names.
    pub arguments: Vec<String>,
    /// Its input schema, as the model is given it.
    #[serde(default)]
    pub schema: String,
    /// Whether you OK'd another version of it.
    pub changed: bool,
}

/// A bot that mentioned you (`@you`, or your handle) in what it said.
///
/// Spec §6.2: what it said, to read. Answering only clears it: it starts
/// and resumes nothing. One per run, however often the run mentions you.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MentionAsk {
    pub bot: String,
    pub channel: String,
    /// The run that said it, by number.
    pub run: i64,
    /// What it said, whole.
    pub text: String,
    /// The message it says it in, by id; `None` for an ask stored before
    /// this was kept.
    #[serde(default)]
    pub message: Option<String>,
    /// The run had read untrusted content when it said it (spec §16.1).
    #[serde(default)]
    pub tainted: bool,
}

/// A request for work from one bot to another: an `@bot` a bot wrote
/// (spec §5.5, §6.2).
///
/// Approving it starts `bot` in `channel` with your approval (spec §7.5),
/// asked by the message that mentions it; rejecting it starts nothing. A
/// run asks each bot once, however often it mentions it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunStartAsk {
    /// The bot it would start.
    pub bot: String,
    /// The bot whose message mentions it.
    pub by: String,
    pub channel: String,
    /// The run that wrote the message, by number.
    pub run: i64,
    /// The message, by id: the run it starts is asked by it.
    pub message: String,
    /// What the message says, whole: the bot it starts reads all of it.
    pub text: String,
    /// Whose words the message is: a bot's, or from outside.
    pub trust: Trust,
    /// The run had read untrusted content when it wrote the message (spec
    /// §16.1).
    #[serde(default)]
    pub tainted: bool,
}

impl RunStartAsk {
    /// `by`'s message `message` in `channel`, from its run `run`, asking
    /// `bot` for work.
    pub fn new(bot: &str, by: &str, channel: &str, run: i64, message: &str, said: &str) -> Self {
        Self {
            bot: bot.into(),
            by: by.into(),
            channel: channel.into(),
            run,
            message: message.into(),
            text: said.into(),
            trust: Trust::Bot,
            tainted: false,
        }
    }
}

/// A run that reached one of its budgets (spec §7.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetAsk {
    pub budget: Exhausted,
    /// What it reached, e.g. "its tool-call budget (150 calls)".
    pub reached: String,
    /// What continuing grants, e.g. "150 more tool calls".
    pub more: String,
}

/// A factory file that decides what bots may do changed in a way Forge
/// didn't write and the factory's last commit doesn't hold (spec §8.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrustAsk {
    /// The file, from the factory folder: `bots/developer/bot.toml`.
    pub path: String,
    pub change: TrustChange,
    /// The version asked about (its SHA-256, or `deleted` for a deletion):
    /// only that version is applied.
    pub sha256: DiskState,
}

/// An `always for the team` answer, proposed as rules for a bot's
/// `bot.toml` (spec §8.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalAsk {
    pub bot: String,
    /// The file the rules go in, from the factory folder.
    pub file: String,
    pub rules: Vec<String>,
    /// The permission ask whose answer proposed it.
    pub from_approval: i64,
}

/// A change a bot proposes to a skill it uses (spec §5.2).
///
/// Accepting it writes the proposed text as `skills/<skill>/SKILL.md`, if
/// the file is still the one the change was made to; rejecting it changes
/// nothing. The text and that file's version are kept with the proposal,
/// not here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillChangeAsk {
    /// Create a previously absent factory skill. Older asks are edits.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub create: bool,
    pub bot: String,
    pub skill: String,
    /// Why, in the bot's words, at most [`MAX_WHY`] characters.
    pub reason: String,
    /// Whether the run that proposed it had read content from outside
    /// (spec §16.1).
    pub tainted: bool,
    /// The installed template whose skill it is; the factory's own if
    /// none (ADR 21).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
}

/// The most of a bot's reason for a skill change that's kept.
const MAX_WHY: usize = 500;

impl SkillChangeAsk {
    pub fn new(bot: &str, skill: &str, reason: &str, tainted: bool) -> Self {
        Self {
            bot: bot.into(),
            skill: skill.into(),
            reason: start(reason, MAX_WHY),
            create: false,
            tainted,
            template: None,
        }
    }

    /// The file it changes, from the factory folder.
    pub fn file(&self) -> String {
        let top = self
            .template
            .as_deref()
            .map_or_else(String::new, |t| format!("{}/{t}/", crate::template::FOLDER));
        format!("{top}skills/{}/SKILL.md", self.skill)
    }
}

/// A new brief a bot proposes (ADR 19). Accepting it makes
/// `knowledge/briefs/<name>.md`, if no file has that name; rejecting it
/// changes nothing. The text is kept with the proposal, not here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BriefAsk {
    pub bot: String,
    /// A slug: the file's name without `.md`.
    pub name: String,
    /// Why, in the bot's words, at most [`MAX_WHY`] characters.
    pub reason: String,
    /// Whether the run that proposed it had read content from outside
    /// (spec §16.1).
    pub tainted: bool,
}

impl BriefAsk {
    pub fn new(bot: &str, name: &crate::Slug, reason: &str, tainted: bool) -> Self {
        Self {
            bot: bot.into(),
            name: name.to_string(),
            reason: start(reason, MAX_WHY),
            tainted,
        }
    }

    /// The file it makes, from the factory folder.
    pub fn file(&self) -> String {
        brief_file(&self.name)
    }
}

/// Where the brief `name` is, from the factory folder.
pub fn brief_file(name: &str) -> String {
    format!("{}/briefs/{name}.md", crate::files::KNOWLEDGE)
}

/// A glossary term a bot proposes (spec §5.4, ADR 24).
///
/// Accepting it writes its row into `knowledge/GLOSSARY.md` as the file is
/// then; rejecting it changes nothing. What it means is kept with the
/// proposal, and shown as the row's diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TermAsk {
    pub bot: String,
    pub term: String,
    /// The words it avoids for the term, which the wording check blocks on
    /// (ADR 18): said on the ask's one line.
    pub avoid: Vec<String>,
    /// Why, in the bot's words, at most [`MAX_WHY`] characters.
    pub reason: String,
    /// Whether the run that proposed it had read content from outside
    /// (spec §16.1).
    pub tainted: bool,
}

impl TermAsk {
    pub fn new(
        bot: &str,
        entry: &crate::glossary::entry::Entry,
        reason: &str,
        tainted: bool,
    ) -> Self {
        Self {
            bot: bot.into(),
            term: entry.term.clone(),
            avoid: entry.avoid.clone(),
            reason: start(reason, MAX_WHY),
            tainted,
        }
    }

    /// The file it changes, from the factory folder.
    pub fn file(&self) -> String {
        crate::files::GLOSSARY.into()
    }
}

/// A decision record a bot proposes (ADR 24).
///
/// Accepting it makes `knowledge/adr/<number>-<name>.md`, numbered then,
/// one after the highest there; rejecting it changes nothing. The text is
/// kept with the proposal, not here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionAsk {
    pub bot: String,
    /// A slug: the file's name without its number and `.md`.
    pub name: String,
    /// Why, in the bot's words, at most [`MAX_WHY`] characters.
    pub reason: String,
    /// Whether the run that proposed it had read content from outside
    /// (spec §16.1).
    pub tainted: bool,
}

impl DecisionAsk {
    pub fn new(bot: &str, name: &crate::Slug, reason: &str, tainted: bool) -> Self {
        Self {
            bot: bot.into(),
            name: name.to_string(),
            reason: start(reason, MAX_WHY),
            tainted,
        }
    }

    /// The file it makes, its number to come: `knowledge/adr/NNNN-<name>.md`.
    pub fn file(&self) -> String {
        format!("{}/NNNN-{}.md", decisions(), self.name)
    }
}

/// The factory's folder of decision records, from the factory folder.
pub fn decisions() -> String {
    format!("{}/adr", crate::files::KNOWLEDGE)
}

/// Where the decision `number`, `name`, is, from the factory folder.
pub fn decision_file(number: u32, name: &str) -> String {
    format!("{}/{number:04}-{name}.md", decisions())
}

/// The number of a decision record's file name (`0023-a-title.md`), if it
/// has one: its digits before the first `-`.
pub fn decision_number(file_name: &str) -> Option<u32> {
    let (digits, rest) = file_name.split_once('-')?;
    let numbered = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    (numbered && !rest.is_empty())
        .then(|| digits.parse().ok())
        .flatten()
}

/// The name of a decision record's file name, if it's `<number>-<name>.md`.
pub fn decision_name(file_name: &str) -> Option<&str> {
    decision_number(file_name)?;
    let (_, rest) = file_name.split_once('-')?;
    rest.strip_suffix(".md")
}

/// Your answer, as stored with the approval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resolution {
    pub answer: GrantScope,
    /// The command as you edited it, if you did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The rules the answer granted (run, Mac or team).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// Why you said no, without secrets, if you said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    /// What you answered, if it's a question's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<Said>,
}

impl Resolution {
    /// The answer to a question: it allows nothing, and nothing reads its
    /// `answer` but [`Resolution::status`].
    pub fn said(said: Said) -> Self {
        Self {
            said: Some(said),
            ..Self::yes_no(YesNo::Yes)
        }
    }

    /// The answer to a yes-or-no ask: nothing edited, no rules, no words.
    pub fn yes_no(answer: YesNo) -> Self {
        Self {
            answer: match answer {
                YesNo::Yes => GrantScope::Once,
                YesNo::No => GrantScope::Deny,
            },
            command: None,
            rules: Vec::new(),
            words: None,
            said: None,
        }
    }

    /// The status an approval with this answer has.
    pub fn status(&self) -> ApprovalStatus {
        if self.answer.allows() {
            ApprovalStatus::Approved
        } else {
            ApprovalStatus::Rejected
        }
    }
}

/// The approval one of Forge's notices in chat asks, or the one it answers.
///
/// An ask is posted where it arose (spec §8.4). This is stored with the
/// message, beside its words; clients key on it, never on the text. On the
/// wire it is `forge_proto::ApprovalNotice`, the same JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Notice {
    /// It asks approval `id`; `what` is what it asks in a line, without
    /// the bot's reason or how to answer: ``developer asks to run `ls` ``.
    Asks { id: i64, what: String },
    /// It is your answer to approval `id`.
    Answers { id: i64 },
}

impl Notice {
    /// The approval it is about.
    pub fn id(&self) -> i64 {
        match self {
            Self::Asks { id, .. } | Self::Answers { id } => *id,
        }
    }
}

/// The answer to an ask that is only yes or no (a budget, a trust ask).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum YesNo {
    Yes,
    No,
}

/// How an ask was closed without an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    /// Its run ended first, or its card was moved or worked on again.
    Expired,
    /// A newer ask took its place.
    Superseded,
}

impl Closed {
    pub fn status(self) -> ApprovalStatus {
        match self {
            Self::Expired => ApprovalStatus::Expired,
            Self::Superseded => ApprovalStatus::Superseded,
        }
    }
}

impl ApprovalKind {
    /// Whether an open ask of this kind stays open when the run that made
    /// it ends: a proposal, a skill change, a brief, a term or a decision is
    /// about a file, not the run, a plan or a change is about a project or a
    /// bot, whether a card is done is asked because its run ended, and
    /// whether the lead may read your code is asked before any run.
    pub fn outlives_its_run(self) -> bool {
        matches!(
            self,
            Self::Proposal
                | Self::SkillChange
                | Self::Brief
                | Self::Term
                | Self::Decision
                | Self::Done
                | Self::Plan
                | Self::ProjectChange
                | Self::NewBot
                | Self::BotChange
                | Self::ReadCode
        )
    }
}

impl GrantScope {
    pub fn allows(self) -> bool {
        self != Self::Deny
    }

    /// Whether the answer keeps a rule beyond this one call.
    pub fn keeps(self) -> bool {
        matches!(self, Self::Run | Self::Mac | Self::Team)
    }

    /// The answer as yes or no: `once` or `deny`; others don't fit.
    pub fn yes_no(self) -> Option<YesNo> {
        match self {
            Self::Once => Some(YesNo::Yes),
            Self::Deny => Some(YesNo::No),
            Self::Run | Self::Mac | Self::Team => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_round_trip() {
        for k in ApprovalKind::ALL {
            assert_eq!(ApprovalKind::parse(k.as_str()), Some(*k));
        }
        for s in GrantScope::ALL {
            assert_eq!(GrantScope::parse(s.as_str()), Some(*s));
        }
        assert_eq!(ApprovalStatus::parse("nope"), None);
        assert!(!GrantScope::Deny.allows() && GrantScope::Once.allows());
    }

    #[test]
    fn only_once_and_deny_answer_yes_or_no() {
        assert_eq!(GrantScope::Once.yes_no(), Some(YesNo::Yes));
        assert_eq!(GrantScope::Deny.yes_no(), Some(YesNo::No));
        for keeps in [GrantScope::Run, GrantScope::Mac, GrantScope::Team] {
            assert_eq!(keeps.yes_no(), None, "{keeps}");
            assert!(keeps.keeps());
        }
        assert_eq!(
            Resolution::yes_no(YesNo::No).status(),
            ApprovalStatus::Rejected
        );
    }

    /// One that waits from before Forge kept it still reads.
    #[test]
    fn a_mention_keeps_which_message_it_is_in() {
        use serde_json::json;
        let old = json!({ "bot": "qa", "channel": "all", "run": 3, "text": "@you?" });
        let old: MentionAsk = serde_json::from_value(old).unwrap();
        assert_eq!(old.message, None);
        let ask = MentionAsk {
            message: Some("m1".into()),
            ..old
        };
        let kept = serde_json::to_value(&ask).unwrap();
        assert_eq!(kept["message"], "m1");
        assert_eq!(serde_json::from_value::<MentionAsk>(kept).unwrap(), ask);
    }

    #[test]
    fn a_notice_says_which_approval_it_asks_or_answers() {
        use serde_json::json;
        let asks = Notice::Asks {
            id: 7,
            what: "developer asks to run `ls`".into(),
        };
        let stored = json!({ "asks": { "id": 7, "what": "developer asks to run `ls`" } });
        assert_eq!(serde_json::to_value(&asks).unwrap(), stored);
        assert_eq!(serde_json::from_value::<Notice>(stored).unwrap(), asks);
        let answers = json!({ "answers": { "id": 7 } });
        assert_eq!(
            serde_json::from_value::<Notice>(answers).unwrap(),
            Notice::Answers { id: 7 }
        );
        for bad in [
            json!({ "closes": { "id": 7 } }),
            json!({ "asks": { "id": 7 } }),
            json!({ "answers": 7 }),
        ] {
            serde_json::from_value::<Notice>(bad.clone()).expect_err(&bad.to_string());
        }
    }
}
