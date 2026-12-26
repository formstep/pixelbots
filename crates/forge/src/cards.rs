//! A card in words (spec §10.1), the same in the CLI and the TUI: what its
//! run is doing, or why a card in Ready hasn't started, and its activity.
//!
//! Text a card holds is written by people and bots; callers pass it through
//! [`crate::text::clean`] before printing it (spec §16.8). What this module
//! returns is made from numbers, names and statuses only, cleaned too.

use crate::arrivals::{CANT_START, your_folder};
use crate::glyphs::{self, Look, StatusTone};
use crate::runs::{asks_to_go_on, waits_for_claude};
use crate::text::{clean, one_line};
use forge_proto::{
    Actor, BoardColumn, CardColumn, CardInfo, ColumnInfo, ComingNow, EventRecord, RunStatus,
    Starts, WaitReason, WorkflowStatus,
};
use std::ops::Range;

/// What shows under a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Its newest run, and how it goes.
    Run { number: u64, status: RunStatus },
    /// This run of it stopped at your Claude limit, which has reset, and goes
    /// on once you say it may.
    CanGoOn(u64),
    /// This run of it stopped at your Claude limit, and goes on after the
    /// reset.
    WaitsForClaude(u64),
    /// Its newest workflow run, and how it goes, as a run's status says it.
    Workflow { number: u64, status: RunStatus },
    /// It waits for these cards to be done before it starts.
    WaitsFor(Vec<u64>),
    /// Where a card starts its bot, with nobody or you responsible: there's
    /// no bot to start.
    NoBot,
    /// This folder of yours is on no branch, so its copy can't be made.
    NoBranch(String),
    /// Its work comes into your branch, on your yes; behind this card's, if
    /// it waits its turn.
    ComesIn { after: Option<u64> },
    /// Its work didn't come in twice in a row, so you're asked what to do.
    DidntComeIn,
}

/// Before a card whose work ended by itself: it waits for your word that
/// it's done, as an ask waits for your answer.
const FINISHED: &str = "◆";

/// What a run says of itself that goes on once you say it may.
pub const CAN_GO_ON: &str = "can go on";

/// What a run says of itself that your Claude limit stopped, until the limit
/// resets.
pub const WAITS_FOR_CLAUDE: &str = "waits for Claude";

impl State {
    /// Whether the work ended by itself.
    fn finished(&self) -> bool {
        matches!(
            self,
            Self::Run {
                status: RunStatus::Completed,
                ..
            } | Self::Workflow {
                status: RunStatus::Completed,
                ..
            }
        )
    }

    /// Whether the card's work asks you something. One that only has no bot
    /// waits for one, but asks nothing; and whether runs may go on after your
    /// limit is one question for them all, which no card asks by itself.
    pub fn asks_you(&self) -> bool {
        let waits = matches!(
            self,
            Self::DidntComeIn
                | Self::Run {
                    status: RunStatus::Waiting,
                    ..
                }
                | Self::Workflow {
                    status: RunStatus::Waiting,
                    ..
                }
        );
        waits || self.finished()
    }

    /// A glyph and words (spec §17.1): `● run #152`, `waits for #61`.
    pub fn words(&self) -> String {
        match self {
            Self::Run { number, status } => {
                let glyph = glyphs::run(*status).glyph;
                match status {
                    RunStatus::Running => format!("{glyph} run #{number}"),
                    RunStatus::Waiting => format!("{glyph} run #{number} asks you"),
                    RunStatus::Completed => format!("{FINISHED} run #{number} finished"),
                    _ => format!("{glyph} run #{number} {status}"),
                }
            }
            Self::Workflow { number, status } => {
                let glyph = glyphs::run(*status).glyph;
                match status {
                    RunStatus::Running => format!("{glyph} workflow run #{number}"),
                    RunStatus::Waiting => format!("{glyph} workflow run #{number} asks you"),
                    RunStatus::Suspended => format!("{glyph} workflow run #{number} paused"),
                    RunStatus::Completed => {
                        format!("{FINISHED} workflow run #{number} finished")
                    }
                    _ => format!("{glyph} workflow run #{number} {status}"),
                }
            }
            Self::CanGoOn(number) => {
                let glyph = glyphs::run(RunStatus::Waiting).glyph;
                format!("{glyph} run #{number} {CAN_GO_ON}")
            }
            Self::WaitsForClaude(number) => format!("run #{number} {WAITS_FOR_CLAUDE}"),
            Self::WaitsFor(cards) => {
                let numbers: Vec<String> = cards.iter().map(|n| format!("#{n}")).collect();
                format!("waits for {}", numbers.join(", "))
            }
            Self::NoBot => "assign a bot to start it".into(),
            Self::NoBranch(folder) => {
                format!("{CANT_START}: {} is on no branch", your_folder(folder))
            }
            Self::ComesIn { after: Some(card) } => format!("● in after #{card}"),
            Self::ComesIn { after: None } => "● comes in…".into(),
            Self::DidntComeIn => "◆ didn't come in".into(),
        }
    }

    /// The same in words alone, without a run's or a workflow run's
    /// number (spec §17.1 "Overview first"): `● working`, `◆ asks you`,
    /// `■ workflow paused`. The cards it waits for are the work, so they
    /// stay.
    pub fn overview(&self) -> String {
        let said = |status: RunStatus| match status {
            RunStatus::Running => "working".to_string(),
            RunStatus::Waiting => "asks you".to_string(),
            RunStatus::Completed => "finished".to_string(),
            other => other.to_string(),
        };
        let glyph = |status: RunStatus| match status {
            RunStatus::Completed => FINISHED,
            other => glyphs::run(other).glyph,
        };
        match self {
            Self::Run { status, .. } => format!("{} {}", glyph(*status), said(*status)),
            Self::Workflow { status, .. } => {
                let words = match status {
                    RunStatus::Suspended => "paused".to_string(),
                    other => said(*other),
                };
                format!("{} workflow {words}", glyph(*status))
            }
            Self::CanGoOn(_) => format!("{} {CAN_GO_ON}", glyph(RunStatus::Waiting)),
            Self::WaitsForClaude(_) => WAITS_FOR_CLAUDE.into(),
            Self::NoBranch(_) => CANT_START.into(),
            Self::WaitsFor(_) | Self::NoBot | Self::ComesIn { .. } | Self::DidntComeIn => {
                self.words()
            }
        }
    }
}

/// The status a run shows: one that waits for another bot's answer to its
/// question is at work, not asking you.
pub fn shown(status: RunStatus, wait: Option<WaitReason>) -> RunStatus {
    match (status, wait) {
        (RunStatus::Waiting, Some(WaitReason::Question)) => RunStatus::Running,
        _ => status,
    }
}

/// The glyph and tone of a run that stands so. One that waits for Claude has
/// no mark, as a card has none that waits for another: neither asks you.
pub fn look(status: RunStatus, wait: Option<WaitReason>) -> Look {
    if waits_for_claude(status, wait) {
        return Look {
            glyph: " ",
            tone: StatusTone::Quiet,
        };
    }
    glyphs::run(shown(status, wait))
}

/// How the card stands if your Claude limit holds up its newest run. A step's
/// run too: its workflow run stands still as long as it does.
pub fn held_by_limit(card: &CardInfo) -> Option<State> {
    let run = card.run.as_ref()?;
    if asks_to_go_on(run.status, run.wait_reason) {
        return Some(State::CanGoOn(run.number));
    }
    waits_for_claude(run.status, run.wait_reason).then_some(State::WaitsForClaude(run.number))
}

/// What shows under a card, if anything.
///
/// That its work comes in, unless what that waits for asks you. In Ready
/// it's a run that still goes, else what it waits for, else that your
/// checkout is on no branch, else that it has no bot, unless a routine
/// starts one there; elsewhere its newest run, and what a card not yet
/// started waits for. A done card says nothing of work that went well: its
/// column does.
pub fn state(card: &CardInfo) -> Option<State> {
    match card.coming.as_ref().map(|coming| &coming.now) {
        None | Some(ComingNow::Once { asks: true, .. }) => {}
        Some(ComingNow::After(card)) => return Some(State::ComesIn { after: Some(*card) }),
        Some(_) => return Some(State::ComesIn { after: None }),
    }
    // What asks you says more than what only waits for the reset.
    let flow_asks = (card.workflow_run.as_ref()).is_some_and(|w| as_run(w) == RunStatus::Waiting);
    match held_by_limit(card) {
        Some(State::WaitsForClaude(_)) if flow_asks => {}
        Some(held) => return Some(held),
        None => {}
    }
    let run = card.run.as_ref().map(|r| State::Run {
        number: r.number,
        status: shown(r.status, r.wait_reason),
    });
    let workflow = card.workflow_run.as_ref().map(workflow_state);
    let [run_live, flow_live] = live(card);
    // Its workflow run, whose steps are its runs too, unless a run of its
    // own goes while the workflow run doesn't.
    let run = if flow_live || !run_live {
        workflow.or(run)
    } else {
        run
    };
    let waits = (!card.waits_for.is_empty()).then(|| State::WaitsFor(card.waits_for.clone()));
    match card.column {
        CardColumn::Ready if run_live || flow_live => run,
        CardColumn::Ready => waits.or_else(|| {
            if let Some(folder) = &card.on_no_branch {
                return Some(State::NoBranch(folder.clone()));
            }
            let bot = matches!(card.assignee, Some(Actor::Bot(_)));
            let only_its_bot = || card.place().starts == [Starts::ItsBot];
            if !bot && only_its_bot() {
                Some(State::NoBot)
            } else {
                run
            }
        }),
        CardColumn::Backlog => waits.or(run),
        CardColumn::InProgress | CardColumn::Review => run,
        CardColumn::Done => run.filter(|state| !state.finished()),
    }
}

/// Whether a run of the card's own goes, and whether a workflow run does.
fn live(card: &CardInfo) -> [bool; 2] {
    let (run, flow) = (card.run.as_ref(), card.workflow_run.as_ref());
    [
        run.is_some_and(|r| !ended(r.status)),
        flow.is_some_and(|w| !ended(as_run(w))),
    ]
}

/// A card's workflow run as the board says it.
pub fn workflow_state(run: &forge_proto::CardWorkflowRun) -> State {
    State::Workflow {
        number: run.number,
        status: as_run(run),
    }
}

/// A workflow run's status as a run's: one you paused is held, as a
/// suspended run is; one a step paused, or one at a gate, asks you.
fn as_run(run: &forge_proto::CardWorkflowRun) -> RunStatus {
    match run.status {
        WorkflowStatus::Running => RunStatus::Running,
        WorkflowStatus::Paused if run.you_paused => RunStatus::Suspended,
        WorkflowStatus::Paused | WorkflowStatus::WaitingGate => RunStatus::Waiting,
        WorkflowStatus::Completed => RunStatus::Completed,
        WorkflowStatus::Failed => RunStatus::Failed,
        WorkflowStatus::Cancelled => RunStatus::Cancelled,
    }
}

/// Whether a run is over: it won't go on by itself or by your answer.
pub fn ended(status: RunStatus) -> bool {
    matches!(
        status,
        RunStatus::Completed | RunStatus::Failed | RunStatus::Cancelled | RunStatus::Rejected
    )
}

/// Who a card is for, as the board shows it.
pub fn assignee(card: &CardInfo) -> String {
    card.assignee
        .as_ref()
        .map_or_else(|| "unassigned".into(), |a| clean(a.name()))
}

/// A column as its board heads it: one of the five in small letters (`in
/// progress`), one that the board names itself as it's written there.
pub fn column(c: &ColumnInfo) -> String {
    let name = one_line(&c.name);
    if *c == ColumnInfo::from(c.acts_as) {
        return name.to_lowercase();
    }
    name
}

/// What a card that comes into a column starts, if anything: `starts a
/// card's bot`, `starts writer, workflow feature, a card's bot`. Whose bot
/// it is is said, as this stands under the column's name.
pub fn starts(c: &BoardColumn) -> Option<String> {
    let each = c.starts.iter().map(|starts| match starts {
        Starts::ItsBot => "a card's bot".to_string(),
        Starts::Bot(bot) => one_line(bot),
        Starts::Workflow(workflow) => format!("workflow {}", one_line(workflow)),
    });
    let each: Vec<String> = each.collect();
    (!each.is_empty()).then(|| format!("starts {}", each.join(", ")))
}

/// The routines that would start something in a column and are off here:
/// `off: draft-posts`. That they're off comes first, as a narrow column cuts
/// a long name.
pub fn off(c: &BoardColumn) -> Option<String> {
    let names: Vec<String> = c.off.iter().map(|name| one_line(name)).collect();
    (!names.is_empty()).then(|| format!("off: {}", names.join(", ")))
}

/// A comma-separated list, as the CLI and the board's form take labels:
/// `none` or nothing is an empty one.
pub fn list(text: &str) -> Vec<String> {
    if text.trim() == "none" {
        return Vec::new();
    }
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// Card numbers in a [`list`], `#` optional: `#61, 62`.
pub fn numbers(text: &str) -> Result<Vec<u64>, String> {
    list(text)
        .iter()
        .map(|n| {
            crate::text::number(n)
                .ok_or_else(|| format!("`{n}` isn't a card number; write them as #61, #62"))
        })
        .collect()
}

/// Every `#62` in `text` that names a card, with where it is in bytes.
///
/// The client's copy of forge-core's `chat::card_spans`, the rule forged
/// gives bots a message's cards by (spec §6.2), so a card is drawn as a
/// link where a bot is given it: the client depends on forge-proto only.
/// A test in forged checks the two agree. A reference starts at the
/// beginning or after whitespace or `(`, or after stars of bold that start
/// there, is digits only, ends where a word would (not before a letter, digit, `-`, `_` or `#`), and isn't a run's
/// number (after the word `run` or `runs`). Zero and more than 12 digits
/// are text.
pub fn card_spans(text: &str) -> Vec<(Range<usize>, u64)> {
    let mut out = Vec::new();
    // From one `#` to the next, not character by character: the chat reads
    // every message for its cards each time it's drawn.
    for (at, _) in text.match_indices('#') {
        let before = text[..at].trim_end_matches('*').chars().next_back();
        if before.is_some_and(|b| !b.is_whitespace() && b != '(') {
            continue;
        }
        let rest = &text[at + 1..];
        let digits = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        let (digits, after) = rest.split_at(digits);
        let word_goes_on = after
            .chars()
            .next()
            .is_some_and(|a| a.is_alphanumeric() || "-_#".contains(a));
        if digits.is_empty()
            || digits.len() > 12
            || word_goes_on
            || before_a_run_number(&text[..at])
        {
            continue;
        }
        if let Ok(n) = digits.parse::<u64>()
            && n > 0
        {
            out.push((at..at + 1 + digits.len(), n));
        }
    }
    out
}

/// Whether a `#5` right after `text` is a run's number: `text` ends with
/// the word `run` or `runs`, in any case, and then a space, whatever stars
/// of bold stand between them.
pub fn before_a_run_number(text: &str) -> bool {
    let before = text.trim_end_matches(|c: char| c.is_whitespace() || c == '*');
    let word = before.rsplit(|c: char| !c.is_alphanumeric()).next();
    before.len() < text.len()
        && word.is_some_and(|w| w.eq_ignore_ascii_case("run") || w.eq_ignore_ascii_case("runs"))
}

/// Whether an entry of a card's activity says anything by itself: how far
/// its work is on its way in, the card and what Forge writes on it say.
pub fn says_something(e: &EventRecord) -> bool {
    e.kind != "card.arrival"
}

/// One entry of a card's activity in words, e.g. `you moved it to ready`;
/// `columns` are its board's, and `leads` the words for the lead's chat.
pub fn activity(e: &EventRecord, columns: &[ColumnInfo], leads: &str) -> String {
    let by = e.data["by"]
        .as_str()
        .map_or("someone", |b| b.strip_prefix("bot:").unwrap_or(b));
    // By its board's name for it, or by its id once the board has it no
    // more; without an id it's one of the five.
    let named = |key: &str| {
        if let Some(id) = e.data[format!("{key}_id")].as_str() {
            let own = columns.iter().find(|c| c.id == id);
            return own.map_or_else(|| id.to_string(), column);
        }
        serde_json::from_value::<CardColumn>(e.data[key].clone())
            .map_or_else(|_| "?".into(), |c| column(&c.into()))
    };
    let run = e.data["run"].as_u64().unwrap_or_default();
    let text = match e.kind.as_str() {
        "card.created" => format!("{by} made it in {}", named("column")),
        "card.moved" => format!("{by} moved it from {} to {}", named("from"), named("to")),
        "card.changed" => {
            let fields: Vec<&str> = e.data["changed"]
                .as_array()
                .map(|all| all.iter().filter_map(|f| f.as_str()).collect())
                .unwrap_or_default();
            let fields: Vec<String> = fields.iter().map(|f| f.replace('_', " ")).collect();
            format!("{by} changed its {}", fields.join(", "))
        }
        "card.mentioned" => {
            let channel = e.data["channel"].as_str().unwrap_or("?");
            let place = crate::text::at_place(channel, leads);
            format!("{by} mentioned it {place}")
        }
        "card.started" => {
            if let Some(n) = e.data["workflow_run"].as_u64() {
                let workflow = e.data["workflow"].as_str().unwrap_or("its workflow");
                format!("workflow {workflow} started on it as workflow run #{n}")
            } else {
                let bot = e.data["bot"].as_str().unwrap_or("its bot");
                format!("{bot} started on it as run #{run}")
            }
        }
        "card.copied" => format!("{by} made its copy, on the branch {}", branch(e)),
        "card.held" => "it can't start: your checkout is on no branch".into(),
        "card.copy_removed" => format!("{by} removed its copy; the branch {} stays", branch(e)),
        kind => match kind.strip_prefix("run.") {
            Some(status) => format!("run #{run} {status}"),
            None => kind.to_string(),
        },
    };
    clean(&text)
}

/// The branch an entry about a card's copy names.
fn branch(e: &EventRecord) -> &str {
    e.data["branch"].as_str().unwrap_or("?")
}

/// What an entry of a card's activity says it wrote over, as it was: the
/// title, then the description, each by its name. Forge keeps it when a bot
/// changes them, so nothing you wrote is lost.
pub fn replaced(e: &EventRecord) -> Vec<(&'static str, String)> {
    let was = |field: &'static str| {
        let text = e.data["was"][field].as_str()?;
        Some((field, clean(text)))
    };
    ["title", "description"]
        .into_iter()
        .filter_map(was)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{CardPriority, CardRun};
    use serde_json::json;

    /// What it finds in many texts is held against forge-core's answer in
    /// forged's scenarios (`the_tui_links_the_cards_forged_reads`).
    #[test]
    fn a_card_is_found_where_it_stands() {
        assert_eq!(
            card_spans("é #62, (#7) #62"),
            [(3..6, 62), (9..11, 7), (13..16, 62)]
        );
        assert_eq!(card_spans("**#1, a** a*#2 run **#3**"), [(2..4, 1)]);
        assert_eq!(card_spans("#0 #x ##5 a#5 #5a #5- run #5 Runs  #5 #5#6"), []);
    }

    fn card(column: CardColumn, assignee: Option<Actor>) -> CardInfo {
        CardInfo {
            number: 61,
            project: "shop".into(),
            column,
            place: None,
            title: "Export endpoint".into(),
            description: String::new(),
            priority: CardPriority::Normal,
            labels: Vec::new(),
            assignee,
            due: None,
            blocked_by: Vec::new(),
            version: 1,
            created_by: Actor::You,
            created_at_ms: 0,
            updated_at_ms: 0,
            run: None,
            waits_for: Vec::new(),
            workflow: None,
            workflow_run: None,
            coming: None,
            on_no_branch: None,
        }
    }

    fn draft_it() -> ColumnInfo {
        ColumnInfo {
            id: "draft-it".into(),
            name: "Draft it".into(),
            acts_as: CardColumn::Ready,
        }
    }

    /// Where a routine starts a bot, a card needs none of its own.
    #[test]
    fn a_card_with_no_bot_says_so_only_where_its_bot_would_start() {
        let mut nobodys = card(CardColumn::Ready, None);
        assert_eq!(state(&nobodys), Some(State::NoBot));
        let starting = |starts| BoardColumn {
            column: draft_it(),
            starts,
            off: vec!["draft-posts".into()],
        };
        nobodys.place = Some(starting(vec![Starts::ItsBot]));
        assert_eq!(state(&nobodys), Some(State::NoBot));
        let writer = Starts::Bot("writer".into());
        nobodys.place = Some(starting(vec![writer, Starts::ItsBot]));
        assert_eq!(state(&nobodys), None);
        nobodys.waits_for = vec![62];
        assert_eq!(state(&nobodys), Some(State::WaitsFor(vec![62])));
    }

    #[test]
    fn activity_names_a_boards_own_columns_and_one_that_is_gone_by_its_id() {
        let moved = |data| EventRecord {
            seq: 1,
            factory: "acme".into(),
            ts_ms: 0,
            kind: "card.moved".into(),
            subject: "card:61".into(),
            data,
        };
        let e = moved(json!({
            "by": "bot:writer", "from": "ready", "from_id": "draft-it",
            "to": "in_progress", "to_id": "to-send",
        }));
        assert_eq!(
            activity(&e, &[draft_it()], ""),
            "writer moved it from Draft it to to-send"
        );
        // From before the board named them.
        let e = moved(json!({ "by": "you", "from": "backlog", "to": "in_progress" }));
        assert_eq!(
            activity(&e, &[draft_it()], ""),
            "you moved it from backlog to in progress"
        );
    }

    #[test]
    fn activity_says_when_a_cards_copy_came_and_went() {
        for (kind, says) in [
            (
                "card.copied",
                "forge made its copy, on the branch forge/card-61",
            ),
            (
                "card.copy_removed",
                "forge removed its copy; the branch forge/card-61 stays",
            ),
        ] {
            let e = EventRecord {
                seq: 1,
                factory: "acme".into(),
                ts_ms: 0,
                kind: kind.into(),
                subject: "card:61".into(),
                data: json!({ "number": 61, "by": "forge", "branch": "forge/card-61" }),
            };
            assert_eq!(activity(&e, &[], ""), says);
        }
    }

    fn coming(now: ComingNow) -> CardInfo {
        let dev = Some(Actor::Bot("developer".into()));
        let mut card = with_run(card(CardColumn::InProgress, dev), RunStatus::Waiting);
        card.coming = Some(forge_proto::CardComing {
            onto: "main".into(),
            folder: "/code/shop".into(),
            files: forge_proto::YourFiles::Along,
            now,
        });
        card
    }

    /// Its work comes in, whatever its last run came to; what that waits
    /// for asks you all the same.
    #[test]
    fn a_card_whose_work_comes_in_says_so() {
        let once = |asks| ComingNow::Once {
            bots: vec!["qa".into()],
            asks,
        };
        for (now, words) in [
            (ComingNow::After(80), "● in after #80"),
            (ComingNow::Merging { again: false }, "● comes in…"),
            (ComingNow::Checking("cargo test".into()), "● comes in…"),
            (once(false), "● comes in…"),
            (once(true), "◆ asks you"),
        ] {
            let said = state(&coming(now)).map(|state| state.overview());
            assert_eq!(said.as_deref(), Some(words));
        }
    }

    /// A card without a bot has the shape of what waits for you, but it
    /// isn't counted with what asks.
    #[test]
    fn a_state_asks_you_or_not() {
        let run = |status| State::Run { number: 7, status };
        let flow = |status| State::Workflow { number: 7, status };
        for (state, asks) in [
            (run(RunStatus::Running), false),
            (run(RunStatus::Waiting), true),
            (flow(RunStatus::Waiting), true),
            (run(RunStatus::Completed), true),
            (run(RunStatus::Failed), false),
            (State::DidntComeIn, true),
            (State::ComesIn { after: None }, false),
            (State::NoBranch("/code".into()), false),
            (State::NoBot, false),
            (State::CanGoOn(7), false),
            (State::WaitsForClaude(7), false),
            (State::WaitsFor(vec![62]), false),
        ] {
            assert_eq!(state.asks_you(), asks, "{state:?}");
        }
    }

    #[test]
    fn a_card_that_found_no_branch_says_which_folder_is_on_none() {
        let mut held = card(CardColumn::Ready, Some(Actor::Bot("developer".into())));
        held.on_no_branch = Some("/code/shop".into());
        let state_of = |card: &CardInfo| state(card).expect("a state");
        let words = "! can't start: /code/shop is on no branch";
        assert_eq!(state_of(&held).words(), words);
        assert_eq!(state_of(&held).overview(), "! can't start");
        held.waits_for = vec![62];
        assert_eq!(state_of(&held), State::WaitsFor(vec![62]), "first of all");
    }

    fn with_run(mut card: CardInfo, status: RunStatus) -> CardInfo {
        card.run = Some(CardRun {
            number: 152,
            bot: "developer".into(),
            status,
            wait_reason: None,
        });
        card
    }

    #[test]
    fn a_card_in_ready_says_why_it_hasnt_started() {
        let dev = Some(Actor::Bot("developer".into()));
        let words = |c: &CardInfo| state(c).map(|s| s.words());
        let mut waiting = card(CardColumn::Ready, dev.clone());
        waiting.waits_for = vec![60, 59];
        assert_eq!(words(&waiting).as_deref(), Some("waits for #60, #59"));
        assert_eq!(
            words(&card(CardColumn::Ready, None)).as_deref(),
            Some("assign a bot to start it")
        );
        assert_eq!(
            words(&card(CardColumn::Ready, Some(Actor::You))).as_deref(),
            Some("assign a bot to start it")
        );
        let live = with_run(waiting.clone(), RunStatus::Waiting);
        assert_eq!(
            words(&live).as_deref(),
            Some("◆ run #152 asks you"),
            "a run that goes says most"
        );
        let mut asking = with_run(waiting.clone(), RunStatus::Waiting);
        asking.run.as_mut().expect("a run").wait_reason = Some(WaitReason::Question);
        assert_eq!(
            words(&asking).as_deref(),
            Some("● run #152"),
            "a bot waiting for another's answer is at work"
        );
        let ended = with_run(card(CardColumn::Ready, dev.clone()), RunStatus::Completed);
        assert_eq!(words(&ended).as_deref(), Some("◆ run #152 finished"));
        let done = |status| with_run(card(CardColumn::Done, None), status);
        assert_eq!(state(&done(RunStatus::Completed)), None, "done says it");
        let failed = done(RunStatus::Failed);
        assert_eq!(words(&failed).as_deref(), Some("× run #152 failed"));
        let running = with_run(card(CardColumn::InProgress, dev), RunStatus::Running);
        assert_eq!(words(&running).as_deref(), Some("● run #152"));
        assert_eq!(state(&card(CardColumn::Done, None)), None);
    }

    /// Wherever the card is, and whether the run is its own or a step's of its
    /// workflow run. It asks nothing by itself: one item with the lead does.
    #[test]
    fn a_card_whose_run_a_limit_stopped_waits_for_claude_then_can_go_on() {
        let dev = Some(Actor::Bot("developer".into()));
        for column in [CardColumn::Ready, CardColumn::InProgress, CardColumn::Done] {
            let mut card = with_run(card(column, dev.clone()), RunStatus::Waiting);
            card.waits_for = vec![62];
            for workflow_run in [
                None,
                Some(forge_proto::CardWorkflowRun {
                    number: 3,
                    workflow: "feature".into(),
                    status: WorkflowStatus::Running,
                    you_paused: false,
                }),
            ] {
                card.workflow_run = workflow_run;
                for (why, words, overview) in [
                    (
                        WaitReason::Provider,
                        "run #152 waits for Claude",
                        "waits for Claude",
                    ),
                    (WaitReason::GoOn, "◆ run #152 can go on", "◆ can go on"),
                ] {
                    card.run.as_mut().expect("a run").wait_reason = Some(why);
                    let state = state(&card).expect("a state");
                    assert_eq!(state.words(), words);
                    assert_eq!(state.overview(), overview);
                    assert!(!state.asks_you());
                }
            }
        }
        // A workflow run that asks you says more than a limit does.
        let mut card = with_run(card(CardColumn::InProgress, dev), RunStatus::Waiting);
        card.run.as_mut().expect("a run").wait_reason = Some(WaitReason::Provider);
        card.workflow_run = Some(forge_proto::CardWorkflowRun {
            number: 3,
            workflow: "feature".into(),
            status: WorkflowStatus::WaitingGate,
            you_paused: false,
        });
        let state = state(&card).expect("a state");
        assert_eq!(state.overview(), "◆ workflow asks you");
    }

    #[test]
    fn a_cards_state_in_overview_has_no_run_numbers() {
        let run = |status| State::Run {
            number: 152,
            status,
        };
        let flow = |status| State::Workflow { number: 3, status };
        let said: Vec<String> = [
            run(RunStatus::Running),
            run(RunStatus::Waiting),
            run(RunStatus::Queued),
            run(RunStatus::Failed),
            flow(RunStatus::Running),
            flow(RunStatus::Waiting),
            flow(RunStatus::Suspended),
            flow(RunStatus::Completed),
            State::WaitsFor(vec![61]),
            State::NoBot,
        ]
        .iter()
        .map(State::overview)
        .collect();
        assert_eq!(
            said,
            [
                "● working",
                "◆ asks you",
                format!("{} queued", glyphs::run(RunStatus::Queued).glyph).as_str(),
                "× failed",
                "● workflow working",
                "◆ workflow asks you",
                "■ workflow paused",
                "◆ workflow finished",
                "waits for #61",
                "assign a bot to start it",
            ]
        );
    }

    #[test]
    fn lists_and_card_numbers_read_as_typed() {
        assert_eq!(list(" a, b,, "), ["a", "b"]);
        assert_eq!(list("none"), Vec::<String>::new());
        assert_eq!(numbers("#61, 62"), Ok(vec![61, 62]));
        assert_eq!(numbers(""), Ok(Vec::new()));
        assert_eq!(
            numbers("61, next"),
            Err("`next` isn't a card number; write them as #61, #62".into())
        );
    }

    #[test]
    fn a_card_shows_its_workflow_run_over_its_steps_runs() {
        let mut card = with_run(card(CardColumn::InProgress, None), RunStatus::Completed);
        card.workflow_run = Some(forge_proto::CardWorkflowRun {
            number: 3,
            workflow: "feature".into(),
            status: WorkflowStatus::Paused,
            you_paused: false,
        });
        let said = |c: &CardInfo| state(c).map(|s| s.words());
        assert_eq!(said(&card).as_deref(), Some("◆ workflow run #3 asks you"));
        card.workflow_run.as_mut().expect("it").you_paused = true;
        assert_eq!(said(&card).as_deref(), Some("■ workflow run #3 paused"));
        let flow = card.workflow_run.as_mut().expect("it");
        (flow.status, flow.you_paused) = (WorkflowStatus::WaitingGate, false);
        assert_eq!(
            said(&card).as_deref(),
            Some("◆ workflow run #3 asks you"),
            "at a gate"
        );
        card.workflow_run.as_mut().expect("it").status = WorkflowStatus::Completed;
        assert_eq!(said(&card).as_deref(), Some("◆ workflow run #3 finished"));
        // A run of its own that goes, once the workflow run is over.
        let card = with_run(card, RunStatus::Running);
        assert_eq!(said(&card).as_deref(), Some("● run #152"));
    }

    #[test]
    fn a_bots_edit_says_what_it_wrote_over() {
        let changed = |data: serde_json::Value| EventRecord {
            seq: 1,
            factory: "acme".into(),
            ts_ms: 0,
            kind: "card.changed".into(),
            subject: "card:61".into(),
            data,
        };
        let edit = changed(
            json!({ "changed": ["title", "description"], "by": "bot:lead",
            "was": { "description": "GET\n\u{1b}[2J/orders", "title": "Export" } }),
        );
        assert_eq!(
            activity(&edit, &[], ""),
            "lead changed its title, description"
        );
        assert_eq!(
            replaced(&edit),
            [
                ("title", "Export".to_string()),
                ("description", "GET\n/orders".into())
            ]
        );
        let yours = changed(json!({ "changed": ["title"], "by": "you" }));
        assert_eq!(replaced(&yours), []);
    }

    #[test]
    fn activity_reads_as_words() {
        let event = |kind: &str, data: serde_json::Value| EventRecord {
            seq: 1,
            factory: "acme".into(),
            ts_ms: 0,
            kind: kind.into(),
            subject: "card:61".into(),
            data,
        };
        let said: Vec<String> = [
            event("card.created", json!({ "column": "backlog", "by": "you" })),
            event(
                "card.moved",
                json!({ "from": "ready", "to": "in_progress", "by": "forge" }),
            ),
            event(
                "card.changed",
                json!({ "changed": ["title", "blocked_by"], "by": "bot:qa" }),
            ),
            event(
                "card.started",
                json!({ "run": 152, "bot": "developer", "by": "forge" }),
            ),
            event("run.completed", json!({ "run": 152 })),
            event(
                "card.started",
                json!({ "workflow_run": 3, "workflow": "build-feature", "by": "forge" }),
            ),
            event(
                "card.mentioned",
                json!({ "channel": "all", "message": "m1", "by": "you\u{1b}[2J" }),
            ),
            event(
                "card.mentioned",
                json!({ "channel": "#62", "message": "m3", "by": "you" }),
            ),
            event(
                "card.mentioned",
                json!({ "channel": "@developer", "message": "m2", "by": "bot:developer" }),
            ),
        ]
        .iter()
        .map(|e| activity(e, &[], "Travis's chat"))
        .collect();
        assert_eq!(
            said,
            [
                "you made it in backlog",
                "forge moved it from ready to in progress",
                "qa changed its title, blocked by",
                "developer started on it as run #152",
                "run #152 completed",
                "workflow build-feature started on it as workflow run #3",
                "you mentioned it in Travis's chat",
                "you mentioned it on #62",
                "developer mentioned it in @developer",
            ]
        );
    }
}
