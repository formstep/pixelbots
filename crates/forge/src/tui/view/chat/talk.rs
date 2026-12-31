//! What's said in a place, as rows in time order (spec §17.4): its messages,
//! what each running bot is doing, and how many still read for your `@all`.
//! A bot that writes several messages in a row says who it is once, and
//! what it did stands in one line under the last of them. What a message's
//! own rows are is [`message`](super::message)'s to say, and which rows a
//! pane shows [`flow`](super::flow)'s.

use super::flow::Flow;
use super::message::{Block, Page, busy_with};
use super::runs::{Runs, Stands};
use super::{HANG, Theme, arrival, card, steps};
use crate::tui::app::App;
use crate::tui::folds::Line;
use crate::tui::messages::{Author, ChatLog, Entry, Older, Spot};
use crate::tui::roll_call;
use crate::tui::view::rows::Row;
use crate::tui::view::text::wrap;
use forge::text::clean;
use forge_proto::{EventRecord, LEAD_CHAT, RunStatus, RunSummary};
use std::collections::HashMap;

/// What stands for what was said until it's here.
const LOADING: &str = "loading…";
/// The same once it's known that nothing was.
const NOTHING_YET: &str = "Nothing here yet.";

/// How long after a bot last said who it is its next message says it again,
/// so a long run's messages still tell when they came.
const HEAD_AGAIN_MS: i64 = 5 * 60 * 1000;

/// Every message of the open chat as rows of text `width` wide, after
/// the columns marks hang in.
pub(super) fn message_rows(app: &App, t: &Theme, width: u16) -> Flow {
    app.laid.next_layout();
    let width = usize::from(width).max(10);
    let page = Page {
        app,
        t,
        width,
        level: app.details,
    };
    match app.card_page() {
        Some(number) => on_card(page, number),
        None => in_a_chat(page),
    }
}

/// What was said in the open chat, or what stands there while nothing is.
fn in_a_chat(page: Page<'_>) -> Flow {
    let Page { app, t, width, .. } = page;
    if app.entries().is_empty() && app.streams_here().next().is_none() {
        return nothing_said(app, t, width);
    }
    let flow = said_here(page);
    // Why nothing loaded stands where the messages would begin.
    let unread = |e: &Entry| e.kind == Author::Unread;
    if app.entries().iter().all(unread) && app.streams_here().next().is_none() {
        return flow;
    }
    flow.at_the_end()
}

/// What was said in the place you're in, in the order it came.
fn said_here(page: Page<'_>) -> Flow {
    let Page { app, t, width, .. } = page;
    let entries = app.entries();
    let mut talk = Talk::on(page, Runs::here(app, entries));
    talk.flow.older(app.older(), t, width);
    talk.messages(entries, 0..entries.len(), &[]);
    talk.at_work();
    talk.flow
}

/// All of card `number` as rows: what it asks for, what was said and done
/// on it, and last what you wrote that its bot has yet to read.
fn on_card(page: Page<'_>, number: u64) -> Flow {
    let Page { app, t, width, .. } = page;
    // A card that has left its project closes, so what's missing comes.
    let here = app.board.card(number).filter(|_| app.has_all_of(number));
    let alone = |says: &str| Flow::of(vec![Row::text(HANG, says, t.muted)]);
    let Some(card) = here else {
        // Why it didn't load, and what came by itself since.
        if app.on_card(number).is_none() && app.log_here().is_some_and(ChatLog::is_unread) {
            return said_here(page);
        }
        return alone(LOADING);
    };
    let entries = app.entries();
    let order = app.order_on(number);
    let text = card::text(&page, card);
    let changes = if page.details() {
        card::changes(app, card)
    } else {
        Vec::new()
    };
    let mut talk = Talk::on(page, Runs::here(app, entries));
    if let Some(text) = text {
        talk.under_text = Some(card::rule(&talk.page));
        talk.flow.push(Some(Spot::Text), text);
    }
    if *app.older() != Older::None {
        talk.gap();
        talk.flow.older(app.older(), t, width);
    }
    talk.messages(entries, order.read, &changes);
    talk.at_work();
    if let Some(coming) = &card.coming {
        if talk.last == Last::Nothing {
            talk.gap();
        }
        let rows = arrival::coming(coming, t, width);
        talk.flow.push(None, rows.into());
    }
    for (index, unread) in &order.unread {
        let e = &entries[*index];
        talk.put(e, talk.page.yours(e, Some(unread)));
    }
    if talk.flow.is_empty() {
        return alone("It has only its title.");
    }
    talk.flow
}

/// What stands where the messages would begin while there are none: whether
/// they load or nothing was said yet, unless a form, an ask or a bot at work
/// already shows that something goes on.
fn nothing_said(app: &App, t: &Theme, width: usize) -> Flow {
    let form = app.install_form().is_some();
    let loaded = app.log_here().is_some_and(ChatLog::is_loaded);
    // Also one that makes room for what you write. The factory's chat has none.
    let asked = || app.current != LEAD_CHAT && app.asks.card_in(&app.here()).is_some();
    let at_work = || working(app).next().is_some() || app.readers_here() > 0;
    if form || (loaded && (asked() || at_work())) {
        return Flow::of(Vec::new());
    }
    // The factory's chat is its lead's; another is no one bot's.
    let lead = || app.lead().filter(|_| app.current == LEAD_CHAT);
    if let Some(bot) = (!loaded).then(lead).flatten() {
        return Flow::of(vec![busy_with(app, t, bot, LOADING)]);
    }
    let begins = lead().map(|lead| {
        format!(
            "Say what you want, and {} proposes the work and the bots for it.",
            clean(lead)
        )
    });
    let says = match (loaded, &begins) {
        (true, Some(begins)) => begins,
        (true, None) => NOTHING_YET,
        (false, _) => LOADING,
    };
    let lines = wrap(says, width).into_iter();
    Flow::of(lines.map(|l| Row::text(HANG, l, t.muted)).collect())
}

/// The one line about your `@all` while it goes on (spec §6.1): how many
/// `bots` haven't finished. It names none, not even the last, as that one
/// may finish and say nothing.
fn still_reading(bots: usize) -> Option<String> {
    match bots {
        0 => None,
        1 => Some("1 bot hasn't finished reading".into()),
        n => Some(format!("{n} bots haven't finished reading")),
    }
}

/// The runs that work in the open chat and aren't writing now. Those that
/// read for your `@all` are only counted ([`still_reading`]).
fn working(app: &App) -> impl Iterator<Item = &RunSummary> {
    let writes = |run: &RunSummary| app.streams_here().any(|s| s.reply.run_id == run.id);
    let place = app.here();
    let here = app.runs.iter().filter(move |r| r.channel == *place);
    let here = here.filter(|r| !roll_call::is_of_one(r));
    here.filter(move |run| run.status == RunStatus::Running && !writes(run))
}

/// What the last message drawn was, which the next one's gap and head go
/// by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Last<'a> {
    Nothing,
    Notice,
    /// A bot's, in its run, and when it last said who it is.
    Run {
        id: &'a str,
        bot: &'a str,
        head_ms: i64,
    },
    Other,
}

impl<'a> Last<'a> {
    fn of(e: &'a Entry) -> Self {
        match (e.kind, e.run_id.as_deref()) {
            (Author::Forge | Author::Local | Author::Unread, _) => Self::Notice,
            (Author::Bot, Some(id)) => Self::Run {
                id,
                bot: &e.author,
                head_ms: e.ts_ms,
            },
            _ => Self::Other,
        }
    }

    /// Whether it's what `writer` wrote in run `run_id`.
    fn is_from(self, run_id: &str, writer: &str) -> bool {
        matches!(self, Self::Run { id, bot, .. } if id == run_id && bot == writer)
    }

    /// Whether the bot's message `e` goes on from it: the same run's, soon
    /// after its name, so nobody needs telling again who writes.
    fn goes_on(self, e: &Entry) -> bool {
        let (Self::Run { head_ms, .. }, Some(run)) = (self, e.run_id.as_deref()) else {
            return false;
        };
        self.is_from(run, &e.author) && e.ts_ms - head_ms < HEAD_AGAIN_MS
    }
}

/// What a run did under one name in the chat: its steps from the first of
/// the messages there, before the next one elsewhere.
struct Did<'a> {
    run: &'a str,
    from: i64,
    until: Option<i64>,
    /// How many of its messages came before the last, where that one stands
    /// for them all.
    earlier: usize,
    /// It's the last the run did here.
    ends: bool,
    /// The message it's said under.
    under: Option<Spot>,
}

/// What stands among the messages without being one.
enum Among<'a> {
    /// A run that ended without a word.
    Silent(&'a RunSummary),
    /// A change to the card.
    Changed(&'a EventRecord),
}

impl Among<'_> {
    fn at_ms(&self) -> i64 {
        match self {
            Self::Silent(run) => run.created_at_ms,
            Self::Changed(change) => change.ts_ms,
        }
    }
}

/// The rows so far, and what the next ones go by.
struct Talk<'a> {
    page: Page<'a>,
    runs: Runs<'a>,
    flow: Flow,
    last: Last<'a>,
    /// What the run that wrote last did, not said yet.
    did: Option<Did<'a>>,
    /// The rule between a card's text and what's said on it, until something
    /// is.
    under_text: Option<Row>,
}

impl<'a> Talk<'a> {
    fn on(page: Page<'a>, runs: Runs<'a>) -> Self {
        Self {
            page,
            runs,
            flow: Flow::default(),
            last: Last::Nothing,
            did: None,
            under_text: None,
        }
    }

    /// A blank row, unless nothing is above it, and the rule under a card's
    /// text before the first of what's said there.
    fn gap(&mut self) {
        if self.flow.is_empty() {
            return;
        }
        self.flow.gap();
        if let Some(rule) = self.under_text.take() {
            self.flow.under([rule]);
            self.flow.gap();
        }
    }

    /// Those of the messages `entries` that `order` names, in its order, and
    /// among them the runs that ended without one, each from when it began,
    /// and the `changes` to the card they're on.
    fn messages(
        &mut self,
        entries: &'a [Entry],
        order: impl IntoIterator<Item = usize>,
        changes: &'a [&'a EventRecord],
    ) {
        let before = self.page.app.older();
        let parts = parts(entries, before);
        let first = entries.first().map(|e| e.ts_ms);
        let silent = self.runs.silent(before, first);
        // What came before the oldest loaded message has its place among
        // those still to load.
        let from = first.filter(|_| *before != Older::None);
        let changes = changes.iter().map(|change| Among::Changed(change));
        let changes = changes.filter(|c| from.is_none_or(|from| c.at_ms() >= from));
        let mut among: Vec<Among<'a>> = silent.iter().map(|run| Among::Silent(run)).collect();
        among.extend(changes);
        among.sort_by_key(Among::at_ms);
        let mut next = among.into_iter().peekable();
        for i in order {
            let (e, part) = (&entries[i], &parts[i]);
            while let Some(it) = next.next_if(|it| it.at_ms() < e.ts_ms) {
                self.among(&it);
            }
            match e.kind {
                Author::Bot => self.reply(e, part),
                Author::You => self.put(e, self.page.yours(e, None)),
                Author::Shell => self.put(e, self.page.shell(e)),
                Author::Forge if e.news.is_some() => self.news(e),
                Author::Forge if self.runs.says_it(e, &silent) => {}
                Author::Forge | Author::Local => self.put(e, self.page.notice(i, e)),
                Author::Unread => self.put(e, self.page.unread(e)),
            }
        }
        for it in next {
            self.among(&it);
        }
    }

    fn among(&mut self, it: &Among<'a>) {
        match it {
            Among::Silent(run) => self.silent(run),
            Among::Changed(change) => {
                self.tell();
                if self.last != Last::Notice {
                    self.gap();
                }
                self.last = Last::Notice;
                self.flow.push(None, card::changed(&self.page, change));
            }
        }
    }

    /// What came of a card's work, `e` has it, right under the run whose
    /// work it was.
    fn news(&mut self, e: &'a Entry) {
        let under_it = self.did.is_some() || self.last == Last::Notice;
        self.tell();
        if !under_it {
            self.gap();
        }
        self.last = Last::Notice;
        self.flow.push(e.spot(), self.page.news(e));
    }

    /// `block`, the rows of `e`, after what the last run did.
    fn put(&mut self, e: &'a Entry, block: Block) {
        if !block.rows.is_empty() {
            self.tell();
            let now = Last::of(e);
            // Notices are one line each and stand together; messages stand
            // apart.
            if now != Last::Notice || self.last != Last::Notice {
                self.gap();
            }
            self.last = now;
        }
        self.flow.push(e.spot(), block);
    }

    /// The bot's message `e`, which is `part` of its run.
    fn reply(&mut self, e: &'a Entry, part: &Part) {
        let app = self.page.app;
        let stands = self.runs.stands(e);
        let run = e.run_id.as_deref().filter(|_| stands != Stands::Elsewhere);
        let open = self.page.details() || run.is_some_and(|run| app.folds.is_open(run));
        if stands == Stands::AsOne && !part.is_last && !open {
            // It has no rows, and keeps the place of who reads there.
            return self.flow.push(e.spot(), Vec::new().into());
        }
        let calls: Vec<_> = run
            .filter(|_| open)
            .into_iter()
            .flat_map(|run| app.activity.between(run, part.from, part.until))
            .collect();
        // With details on each message says when it came and in which run.
        let goes_on = run.is_some() && !self.page.details() && self.last.goes_on(e);
        let block = self.page.reply(e, &calls, goes_on);
        if goes_on {
            self.gap();
            self.flow.push(e.spot(), block);
        } else {
            self.put(e, block);
        }
        let Some(run) = run else {
            // What the same run writes next has a head of its own.
            self.last = Last::Other;
            return;
        };
        let did = match stands {
            Stands::AsOne if !part.is_last => return,
            Stands::AsOne => Did {
                run,
                from: i64::MIN,
                until: None,
                earlier: part.earlier,
                ends: true,
                under: e.spot(),
            },
            Stands::Whole | Stands::Elsewhere => Did {
                run,
                from: self.did.take().map_or(part.from, |did| did.from),
                until: part.until,
                earlier: 0,
                ends: part.is_last,
                under: e.spot(),
            },
        };
        self.did = Some(did);
    }

    /// `run`, which ended without a word here.
    fn silent(&mut self, run: &'a RunSummary) {
        self.tell();
        self.gap();
        let app = self.page.app;
        let open = self.page.details() || app.folds.is_open(&run.id);
        let calls: Vec<_> = app.activity.between(&run.id, i64::MIN, None).collect();
        let shown = if open { calls.as_slice() } else { &[] };
        let spot = Spot::Run(run.id.clone());
        let block = self.page.silent(run, shown);
        self.flow.push(Some(spot.clone()), block);
        self.did = Some(Did {
            run: &run.id,
            from: i64::MIN,
            until: None,
            earlier: 0,
            ends: true,
            under: Some(spot),
        });
        self.last = Last::Other;
    }

    /// The replies being written, the bots at work that aren't writing, and
    /// how many still read.
    fn at_work(&mut self) {
        let app = self.page.app;
        for s in app.streams_here() {
            let goes_on = !self.page.details() && self.last.is_from(&s.reply.run_id, &s.bot);
            if !goes_on {
                self.tell();
            }
            self.gap();
            let block = self.page.stream(s, goes_on);
            self.flow.push(Some(Spot::Reply(s.reply.clone())), block);
        }
        self.tell();
        for run in working(app) {
            let goes_on = self.last.is_from(&run.id, &run.bot);
            if !goes_on {
                self.gap();
            }
            self.flow.push(None, self.page.working(run, goes_on));
        }
        if let Some(line) = still_reading(app.readers_here()) {
            self.gap();
            let line = Row::text(HANG, line, self.page.t.muted);
            self.flow.push(None, vec![line].into());
        }
    }

    /// What the run that wrote last did: with details off, what's folded of
    /// it in one line under the last of its messages in a row, and how the
    /// run ended if it didn't by itself.
    fn tell(&mut self) {
        let Some(did) = self.did.take() else {
            return;
        };
        let Page { app, t, width, .. } = self.page;
        if let Some(under) = did.under.filter(|_| !self.page.details()) {
            let calls = app.activity.between(did.run, did.from, did.until);
            let calls: Vec<_> = calls.collect();
            if let Some(row) = steps::told(app, &calls, did.earlier, t, width) {
                let run = did.run.to_string();
                self.flow.count(Line { run, under }, row);
            }
        }
        let run = self.runs.get(did.run).filter(|_| did.ends);
        if let Some(run) = run.filter(|run| Runs::end_is_said(run)) {
            self.flow.under(self.page.ended(run));
        }
    }
}

/// What a bot's message is of its run's.
#[derive(Debug, Clone, Copy, Default)]
struct Part {
    /// The time from the message to its run's next one here: what the run
    /// did in between belongs under this one.
    from: i64,
    until: Option<i64>,
    /// How many of its run's messages came before it.
    earlier: usize,
    is_last: bool,
}

/// What each of `entries` is of its run, if a run wrote it. The run's first
/// message also takes what it did before writing anything; with `older`
/// messages not loaded, only its number tells that it's the first, so the
/// message keeps its rows when they come. In one pass: a chat of thousands
/// of messages is laid out at every frame.
fn parts(entries: &[Entry], older: &Older) -> Vec<Part> {
    let mut parts = vec![Part::default(); entries.len()];
    let mut last_of: HashMap<&str, usize> = HashMap::new();
    for (index, e) in entries.iter().enumerate() {
        let (Author::Bot, Some(run)) = (e.kind, e.run_id.as_deref()) else {
            continue;
        };
        let before = last_of.insert(run, index);
        let mut loaded = 0;
        if let Some(before) = before {
            parts[before].until = Some(e.ts_ms);
            parts[before].is_last = false;
            loaded = parts[before].earlier + 1;
        }
        let all_here = *older == Older::None || e.reply == Some(0);
        let first = all_here && before.is_none();
        parts[index] = Part {
            from: if first { i64::MIN } else { e.ts_ms },
            until: None,
            // Its number counts those that aren't loaded too.
            earlier: e
                .reply
                .and_then(|n| usize::try_from(n).ok())
                .map_or(loaded, |n| n.max(loaded)),
            is_last: true,
        };
    }
    parts
}

#[cfg(test)]
mod folded;

#[cfg(test)]
mod tests {
    use super::HEAD_AGAIN_MS;
    use crate::replies::tests::piece;
    use crate::tui::app::tests::{message, posted};
    use crate::tui::app::{App, Msg};
    use crate::tui::keys::tests::run;
    use crate::tui::view::tests::{beside, composer_area, first_row, in_shop, screen};
    use forge::faces::{Characters, Eyes, Shape};
    use forge_proto::{RunDelta, RunStatus};

    /// developer says `text` in run `run_id`, `ts_ms` after the start.
    pub fn says(app: &mut App, seq: i64, run_id: &str, ts_ms: i64, text: &str) {
        let mut said = message(seq, "shop", "developer", "bot", text);
        said.run_id = Some(run_id.into());
        said.ts_ms = ts_ms;
        app.update(posted(seq, &said));
    }

    /// The chat's own rows, from its first message to the composer.
    pub fn drawn(app: &App) -> Vec<String> {
        let text = screen(app, 120, 32);
        let composer = composer_area(app, 120, 32).expect("a composer");
        let above = text.lines().take(usize::from(composer.y) - 1);
        // Under the header, beside the sidebar.
        let rows = above
            .skip(first_row(32) + 2)
            .map(|row| beside(row).trim_end());
        let rows = rows.skip_while(|row| row.is_empty()).map(String::from);
        let mut rows: Vec<String> = rows.collect();
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        rows
    }

    #[test]
    fn a_bot_says_who_it_is_once_for_messages_in_a_row() {
        let mut app = in_shop();
        says(&mut app, 1, "r1", 0, "One.");
        says(&mut app, 2, "r1", 1000, "Two.");
        assert_eq!(
            drawn(&app),
            ["   ▚▄▞ developer", "     │ One.", "", "     │ Two."]
        );
        for (what, run_id, ts_ms) in [
            ("another run", "r2", 2000),
            ("a while later", "r2", 2000 + HEAD_AGAIN_MS),
        ] {
            says(&mut app, ts_ms, run_id, ts_ms, "Three.");
            let rows = drawn(&app);
            assert!(rows[rows.len() - 2].contains("▚▄▞ developer"), "{what}");
        }
    }

    /// Nothing another wrote stands under a bot's name.
    #[test]
    fn a_bot_says_who_it_is_again_after_anyone_else() {
        for (author, kind) in [("you", "you"), ("qa", "bot"), ("forge", "forge")] {
            let mut app = in_shop();
            says(&mut app, 1, "r1", 0, "One.");
            let mut between = message(2, "shop", author, kind, "between");
            between.run_id = Some("r1".into());
            app.update(posted(2, &between));
            says(&mut app, 3, "r1", 3, "Two.");
            let rows = drawn(&app);
            assert!(rows[rows.len() - 2].contains("▚▄▞ developer"), "{rows:#?}");
        }
    }

    /// What a run did before it wrote anything stands under its first
    /// message, once, and what it did after each message under that one.
    #[test]
    fn what_a_run_did_before_its_first_message_stands_under_that_one_only() {
        use crate::tui::activity::tests::called;
        let mut app = in_shop();
        says(&mut app, 10, "r1", 10, "One.");
        says(&mut app, 30, "r1", 30, "Two.");
        says(&mut app, 50, "r2", 50, "Another run's.");
        app.update(Msg::Activity(vec![
            called(1, 5, "r1", "read_file", "before.rs"),
            called(2, 20, "r1", "read_file", "between.rs"),
            called(3, 40, "r1", "read_file", "after.rs"),
            called(4, 45, "r2", "read_file", "theirs.rs"),
        ]));
        app.switch_details();
        let rows = drawn(&app);
        let said: Vec<&str> = rows.iter().map(|row| row.trim()).collect();
        let told = |what: &str| said.iter().filter(|row| row.ends_with(what)).count();
        let at = |what: &str| said.iter().position(|row| row.ends_with(what)).unwrap();
        for file in ["before.rs", "between.rs", "after.rs", "theirs.rs"] {
            assert_eq!(told(file), 1, "{file} once: {rows:#?}");
        }
        assert!(at("One.") < at("before.rs") && at("between.rs") < at("Two."));
        assert!(at("Two.") < at("after.rs") && at("after.rs") < at("Another run's."));
        assert!(at("Another run's.") < at("theirs.rs"), "{rows:#?}");
    }

    /// Messages in a row under one name have one line of what was done,
    /// under the last: the same name again, or another's words, start anew.
    #[test]
    fn a_runs_steps_are_counted_once_under_its_messages_in_a_row() {
        use crate::tui::activity::tests::{call, called, event};
        let mut app = in_shop();
        says(&mut app, 10, "r1", 10, "One.");
        says(&mut app, 30, "r1", 30, "Two.");
        app.update(posted(50, &message(50, "shop", "you", "you", "And?")));
        says(&mut app, 60, "r1", 60, "Three.");
        let mut failed = call("r1", "run_command", "cargo test");
        failed.status = forge_proto::StepStatus::Failed;
        app.update(Msg::Activity(vec![
            event(1, 5, &failed),
            called(2, 20, "r1", "read_file", "src/lib.rs"),
            called(3, 40, "r1", "edit_file", "src/lib.rs"),
            called(4, 70, "r1", "read_file", "src/main.rs"),
        ]));
        let rows = drawn(&app);
        let rows: Vec<&str> = rows.iter().map(|row| row.trim()).collect();
        assert_eq!(
            rows,
            [
                "▚▄▞ developer",
                "│ One.",
                "",
                "│ Two.",
                "· 1 edit · 1 read · 1 command · × 1 failed",
                "",
                "▌ you",
                "▌ And?",
                "",
                "▚▄▞ developer",
                "│ Three.",
                "· 1 read",
            ]
        );
    }

    #[test]
    fn a_running_bot_that_writes_nothing_looks_around_and_is_said_to_work() {
        let mut app = in_shop();
        app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Running)]));
        let you = message(1, "shop", "you", "you", "fix it");
        app.update(posted(1, &you));
        let works = "   ▚▄▞ developer  ● working";
        assert_eq!(drawn(&app).last().unwrap(), works);
        app.settings.characters = Characters::Sextants;
        app.frame = 2;
        let looks = Shape::numbered(3).small(Characters::Sextants, Eyes::LeftClosed);
        let face = format!("   {looks} developer  ● working");
        assert_eq!(*drawn(&app).last().unwrap(), face);
        app.settings.characters = Characters::Quadrants;
        app.switch_details();
        assert_eq!(*drawn(&app).last().unwrap(), format!("{works} · run #1"));
        app.switch_details();

        says(&mut app, 2, "r1", 2, "I'll look.");
        let rows = drawn(&app);
        assert_eq!(
            rows[rows.len() - 2..],
            ["     │ I'll look.", "   ▚▄▞ working…"]
        );

        app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Waiting)]));
        assert_eq!(drawn(&app).last().unwrap(), "     │ I'll look.", "it waits");
        app.update(Msg::Runs(vec![run(1, "ops", RunStatus::Running)]));
        assert_eq!(
            drawn(&app).last().unwrap(),
            "     │ I'll look.",
            "elsewhere"
        );
    }

    #[test]
    fn a_bot_that_writes_isnt_said_to_work_too() {
        let mut app = in_shop();
        let mut writes = run(1, "shop", RunStatus::Running);
        writes.id = "run-1".into();
        app.update(Msg::Runs(vec![writes]));
        app.update(Msg::Delta(RunDelta {
            channel: "shop".into(),
            ..piece("run-1", 0, "On it")
        }));
        let rows = drawn(&app);
        assert_eq!(rows, ["   ▚▄▞ developer  ● writing", "     │ On it▍"]);
    }
}
