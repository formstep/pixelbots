//! Routines (spec §9.1): what starts a bot without you typing.
//!
//! A [`Routine`] is a checked `routines/<name>.toml`. Forge tells it
//! what happened (an [`Event`]), and [`Routine::key`] says whether that
//! starts it and which event it counts as: the same key never starts it
//! twice. A schedule has no event; it's due by the clock.

use crate::board::columns::{BoardColumn, ColumnId};
use crate::board::{Column, Who};
use crate::ids::Slug;
use crate::run::RunStatus;
use crate::schedule::Schedule;
use serde::Serialize;

/// Failures in a row after which a routine switches itself off.
pub const BREAKER: u32 = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Routine {
    pub name: Slug,
    /// The project it watches, every one if none is named; on a schedule,
    /// the one it works in, the main one if none is named.
    pub project: Option<Slug>,
    pub trigger: Trigger,
    pub action: Action,
    /// What its bot is told to do; empty for a workflow, whose file says
    /// what each step does.
    pub instruction: String,
    pub guards: Guards,
    /// The installed template it's from; the factory's own if none.
    pub template: Option<Slug>,
}

impl Routine {
    /// How it's switched on a Mac that has never switched it: on, or off
    /// if it's a template's, which you switch on yourself (spec §13.2,
    /// ADR 21).
    pub fn first_switch(&self) -> Switch {
        if self.template.is_some() {
            Switch::Off
        } else {
            Switch::On
        }
    }
}

/// What a routine starts (spec §9.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Action {
    Bot(Slug),
    /// A run of this workflow, as the factory says it when it starts.
    Workflow(Slug),
}

impl Action {
    /// What it starts, in words: a bot's id, or "the workflow" and its id.
    pub fn words(&self) -> String {
        match self {
            Self::Bot(bot) => bot.to_string(),
            Self::Workflow(workflow) => format!("the workflow `{workflow}`"),
        }
    }

    /// Whose own work doesn't start it, in words.
    fn own(&self) -> &'static str {
        match self {
            Self::Bot(_) => "its own bot",
            Self::Workflow(_) => "its own workflow runs",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Trigger {
    /// A branch has a new commit.
    Commit {
        branches: Vec<Branches>,
    },
    PullRequest {
        on: Vec<PullEvent>,
    },
    Schedule(Schedule),
    /// Take one eligible card with this label when the bot is free.
    Backlog {
        label: String,
    },
    /// An error source reports an issue.
    ErrorSource {
        levels: Vec<Level>,
    },
    Card {
        on: Vec<CardEvent>,
        /// Only a card that comes into this column.
        to: Option<ToColumn>,
    },
    RunFinished {
        bot: Option<Slug>,
        ended: Vec<RunStatus>,
    },
}

/// The column a card trigger waits at (spec §9.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum ToColumn {
    /// Every column that acts as this one, on any board: a move into it
    /// comes from one that acts as another.
    As(Column),
    /// This one, on the board of the routine's project.
    One(ColumnId),
}

impl ToColumn {
    fn as_str(&self) -> &str {
        match self {
            Self::As(column) => column.as_str(),
            Self::One(id) => id.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct Guards {
    /// Which events count as the same one.
    pub once_per: OncePer,
    /// The tokens its runs may use in a day.
    pub daily_tokens: Option<u64>,
    /// Bots whose work doesn't start it; its own bot's never does.
    pub skip_if_author: Vec<Slug>,
}

impl Guards {
    /// What holds `action` back, in words, the breaker every routine
    /// has among them.
    pub fn words(&self, action: &Action) -> Vec<String> {
        let mut words = Vec::new();
        words.push(match self.once_per {
            OncePer::Event => "once for each event".into(),
            OncePer::Subject => "once for each pull request or card".into(),
        });
        let own = action.own();
        let by = match self.skip_if_author.as_slice() {
            [] => format!("skips what {own} did"),
            others => {
                let others = either(others.iter().map(Slug::as_str));
                format!("skips what {own} or {others} did")
            }
        };
        words.push(by);
        if let Some(most) = self.daily_tokens {
            words.push(format!("{} tokens a day", grouped(most)));
        }
        words.push(format!("off after {BREAKER} failures in a row"));
        words
    }
}

/// Which events count as the same one, so start it once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub enum OncePer {
    /// Each commit, each push to a pull request, each change of a card.
    #[default]
    Event,
    /// The pull request or the card, however often it changes.
    Subject,
}

str_enum!(
    /// What happened to a pull request.
    PullEvent {
        Opened => "opened",
        /// New commits were pushed to it.
        Updated => "updated",
        Reviewed => "reviewed",
        Merged => "merged",
        Closed => "closed",
    }
);

str_enum!(
    /// What happened to a card.
    CardEvent {
        Created => "created",
        Moved => "moved",
        Assigned => "assigned",
    }
);

str_enum!(
    /// How bad an error source says an issue is.
    Level {
        Warning => "warning",
        Error => "error",
        Fatal => "fatal",
    }
);

str_enum!(
    /// Whether a routine runs on this Mac.
    #[derive(Default)]
    Switch {
        #[default]
        On => "on",
        /// You switched it off.
        Off => "off",
        /// It switched itself off after [`BREAKER`] failures in a row.
        Tripped => "tripped",
    }
);

str_enum!(
    /// What an event did to a routine it's for.
    FireOutcome {
        /// It started a run.
        Started => "started",
        /// Its runs had used what they may in a day.
        OverBudget => "over_budget",
        /// The run that caused it was [`crate::run::MAX_DEPTH`] deep.
        TooDeep => "too_deep",
        /// The factory's runs had used what they may in a day.
        FactoryOverBudget => "factory_over_budget",
        /// Its project isn't there, or its folder isn't on this Mac.
        NoProject => "no_project",
        /// Its workflow couldn't start a run, as forged said why.
        Refused => "refused",
    }
);

/// Branch names, `*` for any text: `main`, `release/*`, `*`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Branches(String);

impl Branches {
    pub fn new(pattern: impl Into<String>) -> Self {
        Self(pattern.into())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn holds(&self, branch: &str) -> bool {
        let mut parts = self.0.split('*');
        let first = parts.next().unwrap_or_default();
        let Some(mut rest) = branch.strip_prefix(first) else {
            return false;
        };
        let Some(last) = parts.next_back() else {
            // No `*`: the name itself.
            return rest.is_empty();
        };
        for part in parts {
            let Some(at) = rest.find(part) else {
                return false;
            };
            rest = &rest[at + part.len()..];
        }
        rest.ends_with(last)
    }
}

/// Something that happened, which may start a routine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// The projects it's about, the oldest first: a card's or a run's own,
    /// or each one that works in the folder it happened in, where it's
    /// still one event.
    pub projects: Vec<Slug>,
    /// Who did it, as far as Forge can tell.
    pub by: Option<Who>,
    /// The routine whose workflow run did it, if a step of one did.
    pub workflow_of: Option<Slug>,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Commit {
        /// The folder it came to, by its name on this Mac.
        folder: Slug,
        branch: String,
        sha: String,
    },
    PullRequest {
        /// The folder whose GitHub repository it's in.
        folder: Slug,
        number: u64,
        head: String,
        on: PullEvent,
        /// GitHub's number for the review, if it was one: one of the same
        /// commit as another is another event.
        review: Option<u64>,
    },
    Error {
        /// The folder whose code reported it.
        folder: Slug,
        issue: String,
        level: Level,
    },
    Card {
        number: i64,
        /// The number of its event in the log, so each change is its own.
        change: i64,
        on: CardEvent,
        /// What the column it was in acted as, if it moved.
        from: Option<Column>,
        /// The column of its board it's in now.
        id: ColumnId,
        acts_as: Column,
    },
    RunFinished {
        number: i64,
        bot: Slug,
        ended: RunStatus,
    },
}

/// The key of a start you asked for, `id` being its own.
pub fn by_hand(id: &str) -> String {
    format!("hand:{id}")
}

/// What an event's key says happened, in words: `commit c41e7a2`.
pub fn happened(key: &str) -> String {
    let mut parts = key.split(':');
    let kind = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    match (kind, rest.as_slice()) {
        ("commit", [_, sha]) => format!("commit {}", sha.get(..7).unwrap_or(sha)),
        ("pull", [_, number, ..]) => format!("pull request #{number}"),
        // An issue is named as its source names it, colons and all.
        ("error", [_, issue @ ..]) if !issue.is_empty() => format!("issue {}", issue.join(":")),
        ("card", [number, ..]) => format!("card #{number}"),
        ("backlog", [number]) => format!("card #{number} from Backlog"),
        ("run", [number]) => format!("run #{number}"),
        ("schedule", _) => "on schedule".into(),
        ("hand", _) => "by hand".into(),
        _ => key.into(),
    }
}

impl Routine {
    /// The project `event` starts it in: the one it names, else the oldest
    /// the event is about; none if it's about none of those.
    pub fn starts_in<'e>(&self, event: &'e Event) -> Option<&'e Slug> {
        let mut about = event.projects.iter();
        about.find(|p| self.project.as_ref().is_none_or(|named| named == *p))
    }

    /// The key `event` starts it under; none if it doesn't start it.
    pub fn key(&self, event: &Event) -> Option<String> {
        self.starts_in(event)?;
        if let Some(Who::Bot(by)) = &event.by
            && (self.action == Action::Bot(by.clone()) || self.guards.skip_if_author.contains(by))
        {
            return None;
        }
        // A workflow's own commits and cards don't start it again.
        if matches!(self.action, Action::Workflow(_))
            && event.workflow_of.as_ref() == Some(&self.name)
        {
            return None;
        }
        self.trigger
            .takes(&event.what)
            .then(|| event.what.key(self.guards.once_per))
    }
}

impl Trigger {
    /// As the file names it.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Commit { .. } => "commit",
            Self::PullRequest { .. } => "pull_request",
            Self::Schedule(_) => "schedule",
            Self::Backlog { .. } => "backlog",
            Self::ErrorSource { .. } => "error_source",
            Self::Card { .. } => "card",
            Self::RunFinished { .. } => "run_finished",
        }
    }

    /// When it starts its bot, in words: `on a commit to main`.
    pub fn words(&self) -> String {
        match self {
            Self::Commit { branches } if branches.iter().any(|b| b.0 == "*") => {
                "on a commit to any branch".into()
            }
            Self::Commit { branches } => {
                format!(
                    "on a commit to {}",
                    either(branches.iter().map(Branches::as_str))
                )
            }
            Self::PullRequest { on } => {
                let on = either(on.iter().map(|on| on.as_str()));
                format!("on a pull request {on}")
            }
            Self::Schedule(schedule) => schedule.words(),
            Self::Backlog { label } => format!("when free, take a Backlog card labelled {label}"),
            Self::ErrorSource { levels } => {
                let levels = either(levels.iter().map(|level| level.as_str()));
                format!("on a new issue of level {levels}")
            }
            Self::Card { on, to } => {
                let on = either(on.iter().map(|on| on.as_str()));
                let to = to
                    .as_ref()
                    .map_or(String::new(), |to| format!(", into {}", to.as_str()));
                format!("on a card {on}{to}")
            }
            Self::RunFinished { bot, ended } => {
                let of = bot.as_ref().map_or("any bot", Slug::as_str);
                let ended = either(ended.iter().map(|ended| ended.as_str()));
                format!("on a run of {of} {ended}")
            }
        }
    }

    /// Whether a card moved into `column` of a board it watches starts it,
    /// from whichever other column.
    pub fn waits_at(&self, column: &BoardColumn) -> bool {
        let Self::Card { on, to } = self else {
            return false;
        };
        on.contains(&CardEvent::Moved)
            && match to {
                None => true,
                Some(ToColumn::As(to)) => *to == column.acts_as,
                Some(ToColumn::One(to)) => *to == column.id,
            }
    }

    fn takes(&self, what: &What) -> bool {
        match (self, what) {
            (Self::Commit { branches }, What::Commit { branch, .. }) => {
                branches.iter().any(|b| b.holds(branch))
            }
            (Self::PullRequest { on }, What::PullRequest { on: happened, .. }) => {
                on.contains(happened)
            }
            (Self::ErrorSource { levels }, What::Error { level, .. }) => levels.contains(level),
            (
                Self::Card { on, to },
                What::Card {
                    on: happened,
                    from,
                    id,
                    acts_as,
                    ..
                },
            ) => {
                on.contains(happened)
                    && match to {
                        None => true,
                        // From Customer to Declined isn't reaching Done
                        // again.
                        Some(ToColumn::As(to)) => to == acts_as && *from != Some(*to),
                        Some(ToColumn::One(to)) => to == id,
                    }
            }
            (
                Self::RunFinished { bot, ended },
                What::RunFinished {
                    bot: of,
                    ended: how,
                    ..
                },
            ) => bot.as_ref().is_none_or(|bot| bot == of) && ended.contains(how),
            _ => false,
        }
    }
}

/// `900,000`.
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `a`, `a or b`, `a, b or c`.
fn either<'a>(each: impl Iterator<Item = &'a str>) -> String {
    let each: Vec<&str> = each.collect();
    match each.split_last() {
        Some((last, [])) => (*last).into(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
        None => String::new(),
    }
}

impl What {
    /// Made of what happened alone, so a duplicate can be told on GitHub
    /// too (spec §9.1).
    fn key(&self, once_per: OncePer) -> String {
        match (self, once_per) {
            (Self::Commit { folder, sha, .. }, _) => format!("commit:{folder}:{sha}"),
            (Self::PullRequest { folder, number, .. }, OncePer::Subject) => {
                format!("pull:{folder}:{number}")
            }
            (
                Self::PullRequest {
                    folder,
                    number,
                    head,
                    on,
                    review,
                },
                OncePer::Event,
            ) => match review {
                Some(review) => format!("pull:{folder}:{number}:{on}:{head}:{review}"),
                None => format!("pull:{folder}:{number}:{on}:{head}"),
            },
            (Self::Error { folder, issue, .. }, _) => format!("error:{folder}:{issue}"),
            (Self::Card { number, .. }, OncePer::Subject) => format!("card:{number}"),
            (Self::Card { number, change, .. }, OncePer::Event) => {
                format!("card:{number}:{change}")
            }
            (Self::RunFinished { number, .. }, _) => format!("run:{number}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slug(s: &str) -> Slug {
        Slug::new(s).expect(s)
    }

    fn routine(trigger: Trigger) -> Routine {
        Routine {
            name: slug("watch"),
            project: None,
            trigger,
            action: Action::Bot(slug("reviewer")),
            instruction: "Look at it.".into(),
            guards: Guards::default(),
            template: None,
        }
    }

    fn commit(branch: &str, sha: &str) -> Event {
        Event {
            projects: vec![slug("app")],
            by: None,
            workflow_of: None,
            what: What::Commit {
                folder: slug("app"),
                branch: branch.into(),
                sha: sha.into(),
            },
        }
    }

    fn on_branches(patterns: &[&str]) -> Routine {
        routine(Trigger::Commit {
            branches: patterns.iter().map(|p| Branches::new(*p)).collect(),
        })
    }

    #[test]
    fn a_commit_starts_it_once_whatever_branch_it_comes_on() {
        let any = on_branches(&["*"]);
        let key = any.key(&commit("main", "abc"));
        assert_eq!(key.as_deref(), Some("commit:app:abc"));
        assert_eq!(any.key(&commit("feature/x", "abc")), key);
        assert_ne!(any.key(&commit("main", "def")), key);
    }

    #[test]
    fn a_branch_is_named_whole_or_with_stars() {
        for (pattern, branch, holds) in [
            ("main", "main", true),
            ("main", "maintenance", false),
            ("main", "Main", false),
            ("release/*", "release/1.0", true),
            ("release/*", "pre-release/1.0", false),
            ("*-fix", "login-fix", true),
            ("*-fix", "login-fixed", false),
            ("a*b*c", "a-b-c", true),
            ("a*b*c", "a-c-b", false),
            ("ab*ba", "aba", false),
            ("*", "anything/at/all", true),
        ] {
            assert_eq!(
                Branches::new(pattern).holds(branch),
                holds,
                "{pattern} {branch}"
            );
        }
    }

    #[test]
    fn only_its_own_project_starts_it() {
        let mut one = on_branches(&["*"]);
        one.project = Some(slug("app"));
        assert!(one.key(&commit("main", "abc")).is_some());
        one.project = Some(slug("web"));
        assert_eq!(one.key(&commit("main", "abc")), None);
        one.project = None;
        let of_none = Event {
            projects: Vec::new(),
            ..commit("main", "abc")
        };
        assert_eq!(one.key(&of_none), None);
    }

    /// Three projects share the folder `shop`: a commit there is one event
    /// for them all.
    #[test]
    fn what_happens_in_a_folder_starts_it_once_in_its_oldest_project() {
        let shared = Event {
            projects: ["shop", "csv-export", "faq"].map(slug).to_vec(),
            what: What::Commit {
                folder: slug("shop"),
                branch: "main".into(),
                sha: "abc".into(),
            },
            ..commit("main", "abc")
        };
        let mut any = on_branches(&["*"]);
        for (named, starts_in) in [
            (None, Some("shop")),
            (Some("faq"), Some("faq")),
            (Some("web"), None),
        ] {
            any.project = named.map(slug);
            assert_eq!(any.starts_in(&shared).map(Slug::as_str), starts_in);
            let key = starts_in.map(|_| "commit:shop:abc".to_string());
            assert_eq!(any.key(&shared), key, "{named:?}");
        }
    }

    /// Or a bot would start itself for ever.
    #[test]
    fn its_own_bots_work_never_starts_it() {
        let mut any = on_branches(&["*"]);
        let by = |who| Event {
            by: Some(who),
            ..commit("main", "abc")
        };
        assert_eq!(any.key(&by(Who::Bot(slug("reviewer")))), None);
        let developers = by(Who::Bot(slug("developer")));
        assert!(any.key(&developers).is_some());
        any.guards.skip_if_author = vec![slug("developer")];
        assert_eq!(any.key(&developers), None);
        assert!(any.key(&by(Who::You)).is_some());
    }

    /// Or a workflow's commits would start it again for ever.
    #[test]
    fn its_own_workflow_runs_work_never_starts_it() {
        let mut flow = on_branches(&["*"]);
        flow.action = Action::Workflow(slug("heal"));
        let of = |routine: &str| Event {
            by: Some(Who::Bot(slug("developer"))),
            workflow_of: Some(slug(routine)),
            ..commit("main", "abc")
        };
        assert_eq!(flow.key(&of("watch")), None);
        assert!(flow.key(&of("other")).is_some());
        // A bot's routine goes by its bot, as before.
        let mut bots = on_branches(&["*"]);
        bots.action = Action::Bot(slug("qa"));
        assert!(bots.key(&of("watch")).is_some());
        assert_eq!(
            flow.guards.words(&flow.action)[1],
            "skips what its own workflow runs did"
        );
    }

    #[test]
    fn a_card_starts_it_for_each_change_or_once() {
        let mut ready = routine(Trigger::Card {
            on: vec![CardEvent::Moved],
            to: Some(ToColumn::As(Column::Review)),
        });
        let change = |on, change, column: Column| Event {
            workflow_of: None,
            projects: vec![slug("app")],
            by: Some(Who::You),
            what: What::Card {
                number: 7,
                change,
                on,
                from: None,
                id: column.into(),
                acts_as: column,
            },
        };
        let first = change(CardEvent::Moved, 2, Column::Review);
        let again = change(CardEvent::Moved, 4, Column::Review);
        assert_eq!(ready.key(&first).as_deref(), Some("card:7:2"));
        assert_eq!(ready.key(&again).as_deref(), Some("card:7:4"));
        assert_eq!(ready.key(&change(CardEvent::Moved, 3, Column::Done)), None);
        assert_eq!(
            ready.key(&change(CardEvent::Assigned, 3, Column::Review)),
            None
        );
        ready.guards.once_per = OncePer::Subject;
        assert_eq!(ready.key(&first), ready.key(&again));
    }

    /// Sent and Follow up both act as `review`, Customer and Declined as
    /// `done` (ADR 39).
    #[test]
    fn a_card_starts_it_at_one_column_or_at_any_that_acts_the_same() {
        let id = |id: &str| ColumnId::new(id).expect(id);
        let moved = |from, to: &str, acts_as| {
            let what = What::Card {
                number: 7,
                change: 2,
                on: CardEvent::Moved,
                from: Some(from),
                id: id(to),
                acts_as,
            };
            Event {
                workflow_of: None,
                projects: vec![slug("prospects")],
                by: Some(Who::You),
                what,
            }
        };
        let at = |to| Routine {
            project: Some(slug("prospects")),
            ..routine(Trigger::Card {
                on: vec![CardEvent::Moved],
                to,
            })
        };
        let sent = moved(Column::InProgress, "sent", Column::Review);
        let followed_up = moved(Column::Review, "follow-up", Column::Review);
        let customer = moved(Column::Review, "customer", Column::Done);
        let declined = moved(Column::Done, "closed", Column::Done);
        for (to, starts) in [
            (None, [true, true, true, true]),
            (
                Some(ToColumn::As(Column::Review)),
                [true, false, false, false],
            ),
            (
                Some(ToColumn::As(Column::Done)),
                [false, false, true, false],
            ),
            (
                Some(ToColumn::One(id("follow-up"))),
                [false, true, false, false],
            ),
            (
                Some(ToColumn::One(id("closed"))),
                [false, false, false, true],
            ),
        ] {
            let watch = at(to);
            let events = [&sent, &followed_up, &customer, &declined];
            let started = events.map(|event| watch.key(event).is_some());
            assert_eq!(started, starts, "{:?}", watch.trigger);
        }
    }

    #[test]
    fn a_column_says_what_a_card_that_comes_into_it_starts() {
        let sent = BoardColumn::new("Sent", None, Column::Review).expect("a column");
        let called = BoardColumn::new("Called", None, Column::Review).expect("a column");
        let on = |on: &[CardEvent], to| Trigger::Card {
            on: on.to_vec(),
            to,
        };
        let moved = &[CardEvent::Moved][..];
        for (trigger, waits) in [
            (on(moved, None), [true, true]),
            (on(moved, Some(ToColumn::As(Column::Review))), [true, true]),
            (on(moved, Some(ToColumn::As(Column::Done))), [false, false]),
            (
                on(moved, Some(ToColumn::One(sent.id.clone()))),
                [true, false],
            ),
            (
                on(&[CardEvent::Created, CardEvent::Moved], None),
                [true, true],
            ),
            // They start when a card is made or gets a bot, not when it's
            // moved there.
            (on(&[CardEvent::Created], None), [false, false]),
            (on(&[CardEvent::Assigned], None), [false, false]),
            (
                Trigger::Commit {
                    branches: vec![Branches::new("*")],
                },
                [false, false],
            ),
        ] {
            let said = [&sent, &called].map(|column| trigger.waits_at(column));
            assert_eq!(said, waits, "{trigger:?}");
        }
    }

    #[test]
    fn a_pull_request_starts_it_for_each_push_or_once() {
        let mut pulls = routine(Trigger::PullRequest {
            on: vec![PullEvent::Opened, PullEvent::Updated],
        });
        let happened = |head: &str, on, review| Event {
            workflow_of: None,
            projects: vec![slug("app")],
            by: None,
            what: What::PullRequest {
                folder: slug("app"),
                number: 12,
                head: head.into(),
                on,
                review,
            },
        };
        let pushed = |head: &str, on| happened(head, on, None);
        let (first, again) = (
            pushed("abc", PullEvent::Updated),
            pushed("def", PullEvent::Updated),
        );
        assert_ne!(pulls.key(&first), pulls.key(&again));
        assert_eq!(pulls.key(&pushed("def", PullEvent::Merged)), None);
        // Two reviews of one commit are two events.
        let mut reviewed = routine(Trigger::PullRequest {
            on: vec![PullEvent::Reviewed],
        });
        let review = |id| happened("def", PullEvent::Reviewed, Some(id));
        assert_ne!(reviewed.key(&review(4)), reviewed.key(&review(5)));
        reviewed.guards.once_per = OncePer::Subject;
        assert_eq!(reviewed.key(&review(4)), reviewed.key(&review(5)));
        pulls.guards.once_per = OncePer::Subject;
        assert_eq!(pulls.key(&first).as_deref(), Some("pull:app:12"));
        assert_eq!(pulls.key(&first), pulls.key(&again));
    }

    /// A key says what happened in words, whatever its last part holds:
    /// an issue is named by its source, and a colon is part of the name.
    #[test]
    fn a_key_says_what_happened_in_words() {
        for (key, said) in [
            ("commit:shop:c41e7a2b9d", "commit c41e7a2"),
            ("pull:shop:12", "pull request #12"),
            ("pull:shop:12:pushed:def", "pull request #12"),
            ("error:shop:4411", "issue 4411"),
            ("error:shop:SHOP-12:web", "issue SHOP-12:web"),
            ("card:7", "card #7"),
            ("card:7:moved", "card #7"),
            ("run:31", "run #31"),
            ("schedule:2026-12-22T09:00", "on schedule"),
            ("hand:01J", "by hand"),
            ("error:shop", "error:shop"),
            ("something else", "something else"),
        ] {
            assert_eq!(happened(key), said, "{key}");
        }
    }

    #[test]
    fn a_finished_run_or_an_issue_starts_it_once() {
        let finished = |bot: &str, ended| Event {
            workflow_of: None,
            projects: vec![slug("app")],
            by: Some(Who::Bot(slug(bot))),
            what: What::RunFinished {
                number: 31,
                bot: slug(bot),
                ended,
            },
        };
        let after_dev = routine(Trigger::RunFinished {
            bot: Some(slug("developer")),
            ended: vec![RunStatus::Completed],
        });
        let done = finished("developer", RunStatus::Completed);
        assert_eq!(after_dev.key(&done).as_deref(), Some("run:31"));
        assert_eq!(
            after_dev.key(&finished("developer", RunStatus::Failed)),
            None
        );
        assert_eq!(after_dev.key(&finished("qa", RunStatus::Completed)), None);

        let errors = routine(Trigger::ErrorSource {
            levels: vec![Level::Error, Level::Fatal],
        });
        let issue = |level| Event {
            workflow_of: None,
            projects: vec![slug("app")],
            by: None,
            what: What::Error {
                folder: slug("app"),
                issue: "4411".into(),
                level,
            },
        };
        assert_eq!(
            errors.key(&issue(Level::Fatal)).as_deref(),
            Some("error:app:4411")
        );
        assert_eq!(errors.key(&issue(Level::Warning)), None);
        assert_eq!(errors.key(&done), None, "another kind of event");
    }
}
