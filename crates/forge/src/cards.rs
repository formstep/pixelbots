//! A card in words (spec §10.1), the same in the CLI and the TUI: what its
//! run is doing, or why a card in Ready hasn't started, and its activity.
//!
//! Text a card holds is written by people and bots; callers pass it through
//! [`crate::text::clean`] before printing it (spec §16.8). What this module
//! returns is made from numbers, names and statuses only, cleaned too.

use crate::arrivals::{CANT_START, your_folder};
use crate::glyphs;
use crate::text::{clean, one_line};
use forge_proto::{
    BoardColumn, CardColumn, CardInfo, ColumnInfo, ComingNow, EventRecord, RunStatus, Standing,
    Starts,
};
use std::ops::Range;

/// What shows under a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// A run of it, its newest or an older one that asks you, and how that
    /// stands. `None` for an older one's number: the card doesn't say it.
    Run {
        number: Option<u64>,
        standing: Standing,
    },
    /// Its newest workflow run, and how that stands.
    Workflow { number: u64, standing: Standing },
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

/// `standing` in a word or two, of a card's run or workflow run.
pub fn word(standing: Standing) -> &'static str {
    match standing {
        Standing::Working => "working",
        // What macOS may be asking is yours to answer too.
        Standing::AsksYou | Standing::NotStarting => "asks you",
        Standing::CanGoOn => CAN_GO_ON,
        Standing::WaitsForClaude => WAITS_FOR_CLAUDE,
        Standing::Stopped => "cancelled",
        Standing::NotStarted => "rejected",
        other => other.as_str(),
    }
}

/// `words` after the mark of what stands so, if it has one.
fn marked(standing: Standing, words: &str) -> String {
    match standing {
        Standing::Finished => format!("{FINISHED} {words}"),
        Standing::WaitsForClaude => words.into(),
        other => format!("{} {words}", glyphs::standing(other).glyph),
    }
}

impl State {
    /// Whether the card's work asks you something. One that only has no bot
    /// waits for one, but asks nothing; and whether runs may go on after your
    /// limit is one question for them all, which no card asks by itself.
    pub fn asks_you(&self) -> bool {
        match self {
            Self::DidntComeIn => true,
            Self::Run { standing, .. } | Self::Workflow { standing, .. } => matches!(
                standing,
                Standing::AsksYou | Standing::NotStarting | Standing::Finished
            ),
            _ => false,
        }
    }

    /// A glyph and words (spec §17.1): `● run #152`, `waits for #61`.
    pub fn words(&self) -> String {
        let of = |what: &str, standing: Standing| match standing {
            Standing::Working => marked(standing, what),
            _ => marked(standing, &format!("{what} {}", word(standing))),
        };
        match self {
            Self::Run { number, standing } => {
                let run = number.map(|number| format!("run #{number}"));
                of(run.as_deref().unwrap_or("an older run"), *standing)
            }
            Self::Workflow { number, standing } => {
                of(&format!("workflow run #{number}"), *standing)
            }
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
        match self {
            Self::Run { standing, .. } => marked(*standing, word(*standing)),
            Self::Workflow { standing, .. } => {
                marked(*standing, &format!("workflow {}", word(*standing)))
            }
            Self::NoBranch(_) => CANT_START.into(),
            Self::WaitsFor(_) | Self::NoBot | Self::ComesIn { .. } | Self::DidntComeIn => {
                self.words()
            }
        }
    }
}

/// What shows under a card, if anything: how forged says it stands, with
/// what the card holds of that.
pub fn state(card: &CardInfo) -> Option<State> {
    Some(match card.standing? {
        Standing::ComingIn => {
            let after = card.coming.as_ref().and_then(|coming| match coming.now {
                ComingNow::After(card) => Some(card),
                _ => None,
            });
            State::ComesIn { after }
        }
        Standing::DidntComeIn => State::DidntComeIn,
        Standing::WaitsForCards => State::WaitsFor(card.waits_for.clone()),
        Standing::NeedsABot => State::NoBot,
        Standing::OnNoBranch => State::NoBranch(card.on_no_branch.clone().unwrap_or_default()),
        standing => work(card, standing),
    })
}

/// The work of the card that stands so.
fn work(card: &CardInfo, standing: Standing) -> State {
    if let Some(flow) = card.workflow_run.as_ref()
        && flow.standing == standing
    {
        return State::Workflow {
            number: flow.number,
            standing,
        };
    }
    let run = card.run.as_ref().filter(|run| run.standing == standing);
    State::Run {
        number: run.map(|run| run.number),
        standing,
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
/// `columns` are its board's.
pub fn activity(e: &EventRecord, columns: &[ColumnInfo]) -> String {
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
            let place = crate::text::at_place(channel);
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
    use forge_proto::{Actor, CardPriority, CardRun};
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

    /// Card #61, which forged says stands so.
    fn card(standing: Option<Standing>) -> CardInfo {
        CardInfo {
            number: 61,
            project: "shop".into(),
            column: CardColumn::Ready,
            standing,
            place: None,
            title: "Export endpoint".into(),
            description: String::new(),
            priority: CardPriority::Normal,
            labels: Vec::new(),
            assignee: None,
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
            activity(&e, &[draft_it()]),
            "writer moved it from Draft it to to-send"
        );
        // From before the board named them.
        let e = moved(json!({ "by": "you", "from": "backlog", "to": "in_progress" }));
        assert_eq!(
            activity(&e, &[draft_it()]),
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
            assert_eq!(activity(&e, &[]), says);
        }
    }

    fn coming(now: ComingNow) -> CardInfo {
        let mut card = card(Some(Standing::ComingIn));
        card.coming = Some(forge_proto::CardComing {
            onto: "main".into(),
            folder: "/code/shop".into(),
            files: forge_proto::YourFiles::Along,
            now,
        });
        card
    }

    #[test]
    fn a_card_whose_work_comes_in_says_after_which() {
        for (now, words) in [
            (ComingNow::After(80), "● in after #80"),
            (ComingNow::Merging { again: false }, "● comes in…"),
            (ComingNow::Checking("cargo test".into()), "● comes in…"),
        ] {
            let said = state(&coming(now)).map(|state| state.overview());
            assert_eq!(said.as_deref(), Some(words));
        }
    }

    fn run(standing: Standing) -> State {
        State::Run {
            number: Some(152),
            standing,
        }
    }

    fn flow(standing: Standing) -> State {
        State::Workflow {
            number: 3,
            standing,
        }
    }

    /// A card without a bot has the shape of what waits for you, but it
    /// isn't counted with what asks. Nor is one that may go on: one item with
    /// the lead asks that for all.
    #[test]
    fn a_state_asks_you_or_not() {
        for (state, asks) in [
            (run(Standing::Working), false),
            (run(Standing::AsksYou), true),
            (run(Standing::NotStarting), true),
            (flow(Standing::AsksYou), true),
            (run(Standing::Finished), true),
            (run(Standing::Failed), false),
            (State::DidntComeIn, true),
            (State::ComesIn { after: None }, false),
            (State::NoBranch("/code".into()), false),
            (State::NoBot, false),
            (run(Standing::CanGoOn), false),
            (run(Standing::WaitsForClaude), false),
            (State::WaitsFor(vec![62]), false),
        ] {
            assert_eq!(state.asks_you(), asks, "{state:?}");
        }
    }

    #[test]
    fn a_card_that_hasnt_started_says_what_it_waits_for() {
        let mut held = card(Some(Standing::OnNoBranch));
        held.on_no_branch = Some("/code/shop".into());
        held.waits_for = vec![60, 59];
        let state_of = |card: &CardInfo| state(card).expect("a state");
        let words = "! can't start: /code/shop is on no branch";
        assert_eq!(state_of(&held).words(), words);
        assert_eq!(state_of(&held).overview(), "! can't start");
        held.standing = Some(Standing::WaitsForCards);
        assert_eq!(state_of(&held).words(), "waits for #60, #59");
        held.standing = Some(Standing::NeedsABot);
        assert_eq!(state_of(&held).words(), "assign a bot to start it");
        held.standing = Some(Standing::DidntComeIn);
        assert_eq!(state_of(&held).words(), "◆ didn't come in");
        held.standing = None;
        assert_eq!(state(&held), None);
    }

    #[test]
    fn a_cards_state_says_which_run_and_in_overview_not() {
        for (state, words, overview) in [
            (run(Standing::Working), "● run #152", "● working"),
            (run(Standing::AsksYou), "◆ run #152 asks you", "◆ asks you"),
            (
                run(Standing::NotStarting),
                "◆ run #152 asks you",
                "◆ asks you",
            ),
            (run(Standing::Queued), "● run #152 queued", "● queued"),
            (run(Standing::Failed), "× run #152 failed", "× failed"),
            (
                run(Standing::Stopped),
                "○ run #152 cancelled",
                "○ cancelled",
            ),
            (run(Standing::Finished), "◆ run #152 finished", "◆ finished"),
            (
                run(Standing::WaitsForClaude),
                "run #152 waits for Claude",
                "waits for Claude",
            ),
            (
                run(Standing::CanGoOn),
                "◆ run #152 can go on",
                "◆ can go on",
            ),
            (
                flow(Standing::Working),
                "● workflow run #3",
                "● workflow working",
            ),
            (
                flow(Standing::AsksYou),
                "◆ workflow run #3 asks you",
                "◆ workflow asks you",
            ),
            (
                flow(Standing::Paused),
                "■ workflow run #3 paused",
                "■ workflow paused",
            ),
            (
                flow(Standing::Finished),
                "◆ workflow run #3 finished",
                "◆ workflow finished",
            ),
        ] {
            assert_eq!(state.words(), words);
            assert_eq!(state.overview(), overview);
        }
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
    fn a_cards_standing_is_said_of_the_run_that_stands_so() {
        use Standing::{AsksYou, Finished, WaitsForClaude, Working};
        let mut card = card(None);
        let mut said = |stands, its_run, its_flow| {
            card.standing = Some(stands);
            card.run = Some(CardRun {
                number: 152,
                bot: "developer".into(),
                status: RunStatus::Running,
                wait_reason: None,
                standing: its_run,
            });
            card.workflow_run = Some(forge_proto::CardWorkflowRun {
                number: 3,
                workflow: "feature".into(),
                status: forge_proto::WorkflowStatus::Running,
                you_paused: false,
                standing: its_flow,
            });
            state(&card).expect("a state")
        };
        assert_eq!(said(AsksYou, Finished, AsksYou), flow(AsksYou));
        assert_eq!(said(Finished, Finished, Finished), flow(Finished));
        assert_eq!(said(Working, Working, Finished), run(Working));
        assert_eq!(
            said(WaitsForClaude, WaitsForClaude, Working),
            run(WaitsForClaude)
        );
        let older = said(AsksYou, WaitsForClaude, Working);
        assert_eq!(older.words(), "◆ an older run asks you");
        assert_eq!(older.overview(), "◆ asks you");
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
        assert_eq!(activity(&edit, &[]), "lead changed its title, description");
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
        .map(|e| activity(e, &[]))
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
                "you mentioned it in the factory's chat",
                "you mentioned it on #62",
                "developer mentioned it in @developer",
            ]
        );
    }
}
