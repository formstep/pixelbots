//! Approvals (spec §3, §8.4): what waits on you, what it asks, and your
//! answers (`approval.*`).

mod bot;
mod cards;
mod done;
mod plan;
mod question;
mod read_code;

pub use bot::{BotChangeAsk, NewBot, NewBotAsk};
pub use cards::{EditAsk, MoveAsk, SetsOff, StartAsk, Was};
pub use done::{
    BranchFile, ComesIn, DoneAsk, DoneBranch, DoneChanged, EditedFile, FilesChanged, LastSaid,
    LineCount, StaysAsk,
};
pub use plan::{PlanAsk, PlanCard, PlanSetsOff, PlanThen, ProjectChangeAsk};
pub use question::{Answered, QuestionAnswerParams, QuestionAsk, Said};
pub use read_code::ReadCodeAsk;

use crate::methods::default_limit;
use crate::status::{
    ApprovalKind, ApprovalStatus, Budget, CardPriority, FileOp, GrantScope, Trust, TrustChange,
};
use serde::{Deserialize, Serialize};

/// Something waiting on you (spec §3, §8.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalInfo {
    pub id: u64,
    pub status: ApprovalStatus,
    /// The run that waits for it, as in `run #152`.
    #[serde(default)]
    pub run: Option<u64>,
    /// The bot that asked, or `forge`.
    pub requested_by: String,
    /// Where it was asked.
    #[serde(default)]
    pub channel: Option<String>,
    /// What is asked.
    pub ask: Ask,
    /// The answer given, once answered; a question's is in `said`.
    #[serde(default)]
    pub answer: Option<GrantScope>,
    /// What you answered a question, once you did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub said: Option<Said>,
    pub created_at_ms: i64,
}

/// What an approval asks, tagged with its kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Ask {
    /// A call the bot's rules don't allow: answered with any grant scope.
    Permission(PermissionAsk),
    /// A budget reached: `once` continues with one more allotment, `deny`
    /// stops the run.
    Budget(BudgetAsk),
    /// A factory file changed: `once` applies the change, `deny` keeps the
    /// version in force.
    Trust(TrustAsk),
    /// Rules proposed for the team.
    Proposal(ProposalAsk),
    /// A bot mentioned you: `once` (seen) or `deny` (dismissed) clears it,
    /// and nothing else happens.
    Mention(MentionAsk),
    /// A bot asked another bot for work: `once` starts that bot with your
    /// approval, `deny` starts nothing.
    RunStart(RunStartAsk),
    /// A change a bot proposes to one of its skills, a proposal: `once`
    /// writes it, `deny` changes nothing.
    SkillChange(SkillChangeAsk),
    /// An MCP server's tools: `once` offers these versions to bots, `deny`
    /// leaves them out.
    McpTools(crate::McpToolsAsk),
    /// A workflow run at a gate.
    Gate(GateAsk),
    /// A new brief a bot proposes for `knowledge/briefs/`.
    Brief(BriefAsk),
    /// A glossary term a bot proposes, a row of `knowledge/GLOSSARY.md`:
    /// `once` writes it, `deny` changes nothing.
    Term(TermAsk),
    /// A decision record a bot proposes for `knowledge/adr/`: `once` makes
    /// it, numbered then, `deny` changes nothing.
    Decision(DecisionAsk),
    /// Whether a card whose work ended is done: `once` puts it in Done,
    /// `deny` with your words has its bot work on.
    Done(Box<DoneAsk>),
    /// A bot's question: `question.answer` answers it, with a choice or
    /// your own words.
    Question(QuestionAsk),
    /// A project a bot proposes, with its first cards: `once` makes all of
    /// it, `deny` nothing.
    Plan(Box<PlanAsk>),
    /// A change a bot proposes to a project: `once` makes it, `deny`
    /// leaves the project as it is.
    ProjectChange(Box<ProjectChangeAsk>),
    /// A new bot a bot proposes: `once` makes it, `deny` nothing.
    NewBot(Box<NewBotAsk>),
    /// New instructions a bot proposes for a bot there is: `once` writes
    /// them, `deny` leaves it as it is.
    BotChange(Box<BotChangeAsk>),
    /// Whether a new factory's lead may read your code: `once` lets it, and
    /// `deny` leaves it to ask. Answered on the Mac alone.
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
            Self::McpTools(_) => ApprovalKind::McpTools,
            Self::Mention(_) => ApprovalKind::Mention,
            Self::RunStart(_) => ApprovalKind::RunStart,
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

/// A workflow run waiting for your OK at a gate (ADR 17): `once` passes the
/// step and the run goes on, `deny` fails it and the run pauses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateAsk {
    pub workflow: String,
    /// The workflow run, by number.
    pub run: u64,
    pub step: String,
    pub attempt: u32,
    /// The card it works on, by number.
    #[serde(default)]
    pub card: Option<u64>,
    /// The commit its branch is at, if it works in one.
    #[serde(default)]
    pub commit: Option<String>,
}

/// A change a bot proposes to a skill it uses (spec §5.2): what it would
/// change in the file as it is now, as a diff, folded around the changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillChangeAsk {
    pub bot: String,
    pub skill: String,
    /// The file it changes, from the factory folder.
    pub file: String,
    /// Why, in the bot's words.
    pub reason: String,
    /// Whether the run that proposed it had read content from outside.
    pub tainted: bool,
    /// From the file as it is to the proposed text: the changed lines with
    /// a few around them; `gap` lines stand for unchanged ones left out.
    #[serde(default)]
    pub diff: Vec<DiffLine>,
    /// Changed lines left out of `diff`, which is cut when long.
    #[serde(default)]
    pub more: u32,
    /// Whether the file changed since the proposal was made: accepting it
    /// is refused then.
    #[serde(default)]
    pub stale: bool,
}

/// A new brief a bot proposes (ADR 19): the file it would make and its
/// text, as a diff from nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BriefAsk {
    pub bot: String,
    pub name: String,
    /// The file it makes, from the factory folder.
    pub file: String,
    /// Why, in the bot's words.
    pub reason: String,
    /// Whether the run that proposed it had read content from outside.
    pub tainted: bool,
    /// The text, as lines added; cut when long.
    #[serde(default)]
    pub diff: Vec<DiffLine>,
    /// Lines left out of `diff`.
    #[serde(default)]
    pub more: u32,
    /// Whether a file has the name now: accepting it is refused then.
    #[serde(default)]
    pub stale: bool,
}

/// A glossary term a bot proposes (spec §5.4, ADR 24): its row in the
/// glossary as the file is now, as a diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TermAsk {
    pub bot: String,
    pub term: String,
    /// The words it avoids for the term, which the wording check blocks on.
    pub avoid: Vec<String>,
    /// The file it changes, from the factory folder.
    pub file: String,
    /// Why, in the bot's words.
    pub reason: String,
    /// Whether the run that proposed it had read content from outside.
    pub tainted: bool,
    /// The glossary's change, as the file is now; cut when long.
    #[serde(default)]
    pub diff: Vec<DiffLine>,
    /// Lines left out of `diff`.
    #[serde(default)]
    pub more: u32,
    /// Whether the glossary can't take the row now: accepting it is
    /// refused then.
    #[serde(default)]
    pub stale: bool,
}

/// A decision record a bot proposes (ADR 24): its file, numbered when it's
/// accepted, and its text, as a diff from nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecisionAsk {
    pub bot: String,
    pub name: String,
    /// The file it makes, from the factory folder: `knowledge/adr/` and the
    /// number it would have now.
    pub file: String,
    /// Why, in the bot's words.
    pub reason: String,
    /// Whether the run that proposed it had read content from outside.
    pub tainted: bool,
    /// The text, as lines added; cut when long.
    #[serde(default)]
    pub diff: Vec<DiffLine>,
    /// Lines left out of `diff`.
    #[serde(default)]
    pub more: u32,
    /// Whether a decision has the name now: accepting it is refused then.
    #[serde(default)]
    pub stale: bool,
}

/// One line of a diff.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiffLine {
    pub kind: DiffKind,
    /// Its number in the new text (`kept`, `added`) or the old (`removed`);
    /// for a `gap`, how many unchanged lines it stands for.
    pub line: u32,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    Kept,
    Added,
    Removed,
    Gap,
}

/// What a write a bot asks to do would change in its file, or in a card's
/// description.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskedWrite {
    /// Whether there's no such file yet, or the card has no description.
    pub new: bool,
    /// Whether the file, or the description, would hold nothing.
    pub empty: bool,
    /// How many lines are new, and how many of the old go.
    pub added: u32,
    pub removed: u32,
    /// Like [`SkillChangeAsk::diff`].
    pub diff: Vec<DiffLine>,
    /// Changed lines left out of `diff`, which is cut when long:
    /// `proposal.get` has the whole text.
    pub more: u32,
}

/// The text a skill change, a file a bot asks to write, or a card's
/// description it asks to change, would have (`proposal.get`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalText {
    /// The proposal's approval.
    pub id: u64,
    /// The file it would write, from the factory folder or the run's; for a
    /// description, the card, as in `card #12`.
    pub file: String,
    pub content: String,
}

/// Your text for a skill change (`proposal.edit`): it replaces the bot's,
/// checked as the bot's was, and the proposal still waits for your answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalEditParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// The proposal's approval.
    pub id: u64,
    pub content: String,
}

/// A bot that mentioned you (`@you`, or your handle) in what it said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MentionAsk {
    pub bot: String,
    /// Where it said it: `all`, a project, or a card as `#62`.
    pub channel: String,
    /// The message it said it in, by id; `None` for a mention stored before
    /// this was kept.
    #[serde(default)]
    pub message: Option<String>,
    /// The run that said it, by number.
    pub run: i64,
    /// What it said, whole.
    pub text: String,
    /// The run had read untrusted content when it said it: shown as `!`.
    #[serde(default)]
    pub tainted: bool,
}

/// A request for work from one bot to another: an `@bot` a bot wrote
/// (spec §5.5, §6.2). Approving it starts `bot` in `channel`, asked by the
/// message that mentions it.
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
    /// What the message says: all of it while the ask waits for you, as the
    /// bot it starts reads all of it; its first 500 characters after.
    pub text: String,
    /// Whose words the message is: a bot's, or from outside.
    pub trust: Trust,
    /// The model the bot would run on, as a confirm line says it.
    #[serde(default)]
    pub model: Option<String>,
    /// The project the run would be for; none when forged can't read which.
    #[serde(default)]
    pub project: Option<String>,
    /// The folder it would work in; without one it works without files.
    #[serde(default)]
    pub folder: Option<AskedFolder>,
    /// The run had read untrusted content when it wrote the message: shown
    /// as `!`.
    #[serde(default)]
    pub tainted: bool,
}

/// The folder a run that's asked for would work in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskedFolder {
    pub name: String,
    /// Whether it's linked on this Mac: a run can't start in one that isn't.
    pub linked: bool,
}

/// Rules an `always for the team` answer proposes for a bot's `bot.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalAsk {
    pub bot: String,
    /// The file the rules go in, from the factory folder.
    pub file: String,
    pub rules: Vec<String>,
    /// The permission ask whose answer proposed them.
    pub from_approval: u64,
}

/// A run that reached one of its budgets (spec §7.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BudgetAsk {
    pub budget: Budget,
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
    /// The SHA-256 of the version asked about (`deleted` for a deletion):
    /// only that version is applied.
    pub sha256: String,
    /// What the change is: from the version in force to the one asked
    /// about, like [`SkillChangeAsk::diff`]. Empty if it can't be shown.
    #[serde(default)]
    pub diff: Vec<DiffLine>,
    /// Changed lines left out of `diff`, which is cut when long.
    #[serde(default)]
    pub more: u32,
    /// Whether the file changed again since it was asked about: trusting it
    /// is refused then, and it's asked about anew.
    #[serde(default)]
    pub stale: bool,
}

/// A bot asking for something its rules don't allow (spec §8.4): what it
/// would do, the bot's reason, and what an `always` answer would keep.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PermissionAsk {
    /// The tool called, e.g. `run_command` or `delete_file`.
    pub tool: String,
    pub target: AskTarget,
    /// Why the bot says it needs it.
    #[serde(default)]
    pub reason: Option<String>,
    pub keep: Keep,
}

impl PermissionAsk {
    /// Whether an answer that keeps a rule (run, Mac, team) can be given.
    pub fn keepable(&self) -> bool {
        matches!(self.keep, Keep::Rules(_))
    }

    /// Whether it works on this Mac as whoever the run works as: you, in
    /// an interactive run (spec §8.6). A bot writes on the board as itself,
    /// and an MCP server's tool acts as the server does.
    pub fn works_as_the_run(&self) -> bool {
        matches!(
            self.target,
            AskTarget::Command { .. } | AskTarget::File { .. }
        )
    }
}

/// A command of an asked line, and the secrets it would be given, by name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GivenTo {
    pub command: String,
    pub secrets: Vec<String>,
}

/// What a permission ask would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum AskTarget {
    /// A command line as Forge parsed it and would run it, in `cwd`, with
    /// its own line breaks and tabs: a client shows where they are;
    /// `asking` are the commands in it that aren't allowed yet, `given`
    /// the ones that would be given a secret. Only a command can be edited
    /// before it's answered.
    Command {
        line: String,
        asking: Vec<String>,
        cwd: String,
        #[serde(default)]
        given: Vec<GivenTo>,
    },
    /// A file action on a path in the run's workspace; of a write, what it
    /// would change there, unless forged can't tell.
    File {
        op: FileOp,
        path: String,
        #[serde(default)]
        write: Option<AskedWrite>,
    },
    /// A card the bot would make on `project`'s board, as the bot, with its
    /// whole description. In Backlog, or in Ready when `ready` says for whom
    /// and what it starts.
    Card {
        project: String,
        title: String,
        #[serde(default)]
        description: String,
        #[serde(default)]
        labels: Vec<String>,
        #[serde(default)]
        priority: Option<CardPriority>,
        /// Left out for a card in Backlog, as before protocol 16.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ready: Option<ReadyAsk>,
    },
    /// A comment the bot would write on card `card`, as the bot, whole.
    Comment { card: u64, text: String },
    /// A card of the run's board the bot would move, as the bot.
    Move(Box<MoveAsk>),
    /// A card of the run's board the bot would edit, as the bot.
    Edit(Box<EditAsk>),
    /// A call of an MCP server's tool, with its arguments as JSON, whole:
    /// an OK covers all of them.
    Tool {
        server: String,
        tool: String,
        arguments: String,
    },
}

/// What a card a bot would make in Ready starts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadyAsk {
    /// The bot responsible for it.
    pub assignee: String,
    /// What it starts, in words: `workflow build-feature`, or `a run of
    /// developer`.
    pub starts: String,
}

/// What an answer that keeps a rule would keep.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Keep {
    /// These rules, e.g. `npx playwright test …` or `files.delete`.
    Rules(Vec<String>),
    /// Nothing: only once or deny can be answered, for this reason.
    OnlyOnce(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalListParams {
    #[serde(default)]
    pub factory: Option<String>,
    /// Only pending ones unless set.
    #[serde(default)]
    pub all: bool,
    #[serde(default = "default_limit")]
    pub limit: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApprovalParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
}

/// Your answer to an ask (spec §8.4).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalResolveParams {
    #[serde(default)]
    pub factory: Option<String>,
    pub id: u64,
    pub answer: GrantScope,
    /// The command as you edited it; it runs instead, checked again.
    #[serde(default)]
    pub command: Option<String>,
    /// Your words with a `deny`. Of a permission ask, why, which the bot
    /// reads in the call's result. Of whether a card is done, what's
    /// missing: it's written on the card as your message, and its bot works
    /// on. A yes, or an ask of another kind, is refused with them.
    #[serde(default)]
    pub words: Option<String>,
}
