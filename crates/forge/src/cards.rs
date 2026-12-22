//! A card in words (spec §10.1), the same in the CLI and the TUI: what its
//! run is doing, or why a card in Ready hasn't started, and its activity.
//!
//! Text a card holds is written by people and bots; callers pass it through
//! [`crate::text::clean`] before printing it (spec §16.8). What this module
//! returns is made from numbers, names and statuses only, cleaned too.

use crate::glyphs;
use crate::text::clean;
use forge_proto::{
    Actor, CardColumn, CardInfo, EventRecord, RunStatus, WaitReason, WorkflowStatus,
};
use std::ops::Range;

/// What shows under a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// Its newest run, and how it goes.
    Run { number: u64, status: RunStatus },
    /// Its newest workflow run, and how it goes, as a run's status says it.
    Workflow { number: u64, status: RunStatus },
    /// It waits for these cards to be done before it starts.
    WaitsFor(Vec<u64>),
    /// In Ready with nobody or you responsible: there's no bot to start.
    NoBot,
}

impl State {
    /// A glyph and words (spec §17.1): `● run #152`, `waits for #61`.
    pub fn words(&self) -> String {
        match self {
            Self::Run { number, status } => {
                let glyph = glyphs::run(*status).glyph;
                match status {
                    RunStatus::Running => format!("{glyph} run #{number}"),
                    RunStatus::Waiting => format!("{glyph} run #{number} asks you"),
                    _ => format!("{glyph} run #{number} {status}"),
                }
            }
            Self::Workflow { number, status } => {
                let glyph = glyphs::run(*status).glyph;
                match status {
                    RunStatus::Running => format!("{glyph} workflow run #{number}"),
                    RunStatus::Waiting => format!("{glyph} workflow run #{number} asks you"),
                    RunStatus::Suspended => format!("{glyph} workflow run #{number} paused"),
                    _ => format!("{glyph} workflow run #{number} {status}"),
                }
            }
            Self::WaitsFor(cards) => {
                let numbers: Vec<String> = cards.iter().map(|n| format!("#{n}")).collect();
                format!("waits for {}", numbers.join(", "))
            }
            Self::NoBot => "assign a bot to start it".into(),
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
            other => other.to_string(),
        };
        match self {
            Self::Run { status, .. } => {
                format!("{} {}", glyphs::run(*status).glyph, said(*status))
            }
            Self::Workflow { status, .. } => {
                let words = match status {
                    RunStatus::Suspended => "paused".to_string(),
                    other => said(*other),
                };
                format!("{} workflow {words}", glyphs::run(*status).glyph)
            }
            Self::WaitsFor(_) | Self::NoBot => self.words(),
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

/// What shows under a card, if anything: in Ready, a run that still goes,
/// else what it waits for, else that it has no bot; elsewhere its newest
/// run, and what a card not yet started waits for.
pub fn state(card: &CardInfo) -> Option<State> {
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
            let bot = matches!(card.assignee, Some(Actor::Bot(_)));
            if bot { run } else { Some(State::NoBot) }
        }),
        CardColumn::Backlog => waits.or(run),
        CardColumn::InProgress | CardColumn::Review | CardColumn::Done => run,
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

/// Whether work the card started still goes: until it ends, the card
/// starts no other.
pub fn at_work(card: &CardInfo) -> bool {
    live(card).contains(&true)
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

/// A column as the board names it: `in progress`.
pub fn column(c: CardColumn) -> &'static str {
    match c {
        CardColumn::Backlog => "backlog",
        CardColumn::Ready => "ready",
        CardColumn::InProgress => "in progress",
        CardColumn::Review => "review",
        CardColumn::Done => "done",
    }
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
            n.trim_start_matches('#')
                .parse()
                .map_err(|_bad| format!("`{n}` isn't a card number; write them as #61, #62"))
        })
        .collect()
}

/// Every `#62` in `text` that names a card, with where it is in bytes.
///
/// The client's copy of forge-core's `chat::card_spans`, the rule forged
/// gives bots a message's cards by (spec §6.2), so a card is drawn as a
/// link where a bot is given it: the client depends on forge-proto only.
/// A test in forged checks the two agree. A reference starts at the
/// beginning or after whitespace or `(`, is digits only, ends where a word
/// would (not before a letter, digit, `-`, `_` or `#`), and isn't a run's
/// number (after the word `run` or `runs`). Zero and more than 12 digits
/// are text.
pub fn card_spans(text: &str) -> Vec<(Range<usize>, u64)> {
    let mut out = Vec::new();
    // From one `#` to the next, not character by character: the chat reads
    // every message for its cards each time it's drawn.
    for (at, _) in text.match_indices('#') {
        let before = text[..at].chars().next_back();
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
/// the word `run` or `runs`, in any case, and then a space.
pub fn before_a_run_number(text: &str) -> bool {
    let before = text.trim_end();
    let word = before.rsplit(|c: char| !c.is_alphanumeric()).next();
    before.len() < text.len()
        && word.is_some_and(|w| w.eq_ignore_ascii_case("run") || w.eq_ignore_ascii_case("runs"))
}

/// One entry of a card's activity in words, e.g. `you moved it to ready`.
pub fn activity(e: &EventRecord) -> String {
    let by = e.data["by"]
        .as_str()
        .map_or("someone", |b| b.strip_prefix("bot:").unwrap_or(b));
    let named = |key: &str| {
        e.data[key]
            .as_str()
            .and_then(|c| serde_json::from_value::<CardColumn>(c.into()).ok())
            .map_or("?", column)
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
        "card.commented" => format!("{by} commented"),
        "card.mentioned" => {
            let channel = e.data["channel"].as_str().unwrap_or("?");
            format!("{by} mentioned it in {}", crate::text::place(channel))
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
        kind => match kind.strip_prefix("run.") {
            Some(status) => format!("run #{run} {status}"),
            None => kind.to_string(),
        },
    };
    clean(&text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{CardPriority, CardRun};
    use serde_json::json;

    /// [`card_spans`] read character by character, as forge-core reads a
    /// message: what it must give.
    fn card_spans_by_character(text: &str) -> Vec<(Range<usize>, u64)> {
        let mut out = Vec::new();
        let mut before: Option<char> = None;
        let mut chars = text.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let starts = c == '#' && before.is_none_or(|b| b.is_whitespace() || b == '(');
            before = Some(c);
            if !starts {
                continue;
            }
            let mut end = at + 1;
            while let Some((i, d)) = chars.peek().copied().filter(|(_, d)| d.is_ascii_digit()) {
                end = i + d.len_utf8();
                before = Some(d);
                chars.next();
            }
            let digits = &text[at + 1..end];
            let word_goes_on = chars
                .peek()
                .is_some_and(|(_, a)| a.is_alphanumeric() || "-_#".contains(*a));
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
                out.push((at..end, n));
            }
        }
        out
    }

    /// Texts of the pieces that start, end or break a card's number, in a
    /// fixed order that looks random.
    #[test]
    fn cards_are_found_as_if_read_character_by_character() {
        const PIECES: [&str; 20] = [
            "#",
            "##",
            "#0",
            "#7",
            "#62",
            "#1234567890123",
            "#000000000012",
            " ",
            "\n",
            "(",
            ")",
            "run ",
            "Runs ",
            "runs",
            "é",
            "\u{3000}",
            "-",
            "_",
            "a",
            "9",
        ];
        let mut state: u32 = 7;
        let mut next = |below: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            usize::try_from(state >> 16).expect("16 bits") % below
        };
        let mut found = 0;
        for _ in 0..20_000 {
            let text: String = (0..=next(12)).map(|_| PIECES[next(PIECES.len())]).collect();
            let spans = card_spans(&text);
            assert_eq!(spans, card_spans_by_character(&text), "{text:?}");
            found += spans.len();
        }
        assert!(found > 2_000, "{found}");
        for text in [
            "page#62 #62abc #62-x #62_x #62# ##62 &#62; # 62 #all # #",
            "run #5 Runs  #6 (run\n#7) overrun #8 run: #9 rerun #10 run#11",
            "é #62, ünï #63\t#64\n#65!",
            "x.#62 \"#63\" [#64] (#65)",
        ] {
            assert_eq!(card_spans(text), card_spans_by_character(text), "{text:?}");
        }
        assert_eq!(
            card_spans("é #62, (#7) #62"),
            [(3..6, 62), (9..11, 7), (13..16, 62)]
        );
        assert_eq!(card_spans("#0 #x ##5 a#5 #5a #5- run #5 Runs  #5 #5#6"), []);
    }

    fn card(column: CardColumn, assignee: Option<Actor>) -> CardInfo {
        CardInfo {
            number: 61,
            project: Some("shop".into()),
            column,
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
        }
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
        assert_eq!(words(&ended).as_deref(), Some("✓ run #152 completed"));
        let running = with_run(card(CardColumn::InProgress, dev), RunStatus::Running);
        assert_eq!(words(&running).as_deref(), Some("● run #152"));
        assert_eq!(state(&card(CardColumn::Done, None)), None);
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
                "✓ workflow completed",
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
        assert_eq!(said(&card).as_deref(), Some("✓ workflow run #3 completed"));
        // A run of its own that goes, once the workflow run is over.
        let card = with_run(card, RunStatus::Running);
        assert_eq!(said(&card).as_deref(), Some("● run #152"));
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
            event("card.commented", json!({ "by": "you\u{1b}[2J" })),
            event(
                "card.mentioned",
                json!({ "channel": "all", "message": "m1", "by": "you" }),
            ),
            event(
                "card.mentioned",
                json!({ "channel": "@developer", "message": "m2", "by": "bot:developer" }),
            ),
        ]
        .iter()
        .map(activity)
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
                "you commented",
                "you mentioned it in #all",
                "developer mentioned it in @developer",
            ]
        );
    }
}
