//! What's said in a place, as rows in time order (spec §17.4): its messages,
//! what each running bot is doing, and how many still read for your `@all`.
//! A bot that writes several messages in a row says who it is once, and
//! what it did stands in one line under the last of them. What a message's
//! own rows are is [`message`](super::message)'s to say, and which rows a
//! pane shows [`flow`](super::flow)'s.

use super::flow::Flow;
use super::message::Page;
use super::{HANG, Theme, steps};
use crate::tui::app::{App, Screen};
use crate::tui::messages::{Author, Entry, Older, Spot};
use crate::tui::roll_call;
use crate::tui::spots::Target;
use crate::tui::view::rows::Row;
use crate::tui::view::text::wrap;
use forge_proto::{RunStatus, RunSummary};
use std::collections::HashMap;

/// How long after a bot last said who it is its next message says it again,
/// so a long run's messages still tell when they came.
const HEAD_AGAIN_MS: i64 = 5 * 60 * 1000;

/// Every message of the open channel as rows of text `width` wide, after
/// the columns marks hang in.
pub(super) fn message_rows(app: &App, t: &Theme, width: u16) -> Flow {
    app.laid.next_layout();
    let width = usize::from(width).max(10);
    if app.entries().is_empty() && app.streams_here().next().is_none() {
        return nothing_said(app, t, width);
    }
    let level = app.details.level(Screen::Chat);
    let page = Page {
        app,
        t,
        width,
        level,
    };
    let mut talk = Talk::on(page);
    talk.flow.older(app.older(), t, width);
    talk.messages(app.entries());
    talk.at_work();
    talk.flow
}

/// What stands in the messages' place while there are none.
fn nothing_said(app: &App, t: &Theme, width: usize) -> Flow {
    // The form says what to do here.
    if app.launch_form().is_some() {
        return Flow::of(Vec::new());
    }
    // The prompt says who you can ask, but for them all at once.
    let empty = match app.chat_bot() {
        Some(_) => "Nothing here yet.",
        None => "Nothing here yet. @all asks every bot.",
    };
    let lines = wrap(empty, width).into_iter();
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

/// The runs that work in the open channel and aren't writing now. Those that
/// read for your `@all` are only counted ([`still_reading`]).
fn working(app: &App) -> impl Iterator<Item = &RunSummary> {
    let writes = |run: &RunSummary| app.streams_here().any(|s| s.reply.run_id == run.id);
    let here = app.runs.iter().filter(|r| r.channel == app.current);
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
            (Author::Forge | Author::Local, _) => Self::Notice,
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
#[derive(Clone, Copy)]
struct Did<'a> {
    run: &'a str,
    from: i64,
    until: Option<i64>,
}

/// The rows so far, and what the next ones go by.
struct Talk<'a> {
    page: Page<'a>,
    flow: Flow,
    last: Last<'a>,
    /// What the run that wrote last did, not said yet.
    did: Option<Did<'a>>,
}

impl<'a> Talk<'a> {
    fn on(page: Page<'a>) -> Self {
        Self {
            page,
            flow: Flow::default(),
            last: Last::Nothing,
            did: None,
        }
    }

    /// A blank row, unless nothing is above it.
    fn gap(&mut self) {
        if !self.flow.is_empty() {
            self.flow.gap();
        }
    }

    fn messages(&mut self, entries: &'a [Entry]) {
        let spans = spans(entries, self.page.app.older());
        for (i, e) in entries.iter().enumerate() {
            self.message(i, e, spans[i]);
        }
    }

    /// The message `e`, the `i`th of its place, whose run did what's between
    /// `from` and `until` after it.
    fn message(&mut self, i: usize, e: &'a Entry, (from, until): (i64, Option<i64>)) {
        // With details on each message says when it came and in which run.
        let goes_on = !self.page.details() && self.last.goes_on(e);
        let block = match e.kind {
            Author::Forge | Author::Local => self.page.notice(i, e),
            Author::You => self.page.yours(e),
            Author::Shell => self.page.shell(e),
            Author::Bot => self.page.reply(e, (from, until), goes_on),
        };
        if !block.rows.is_empty() {
            if !goes_on {
                self.tell();
            }
            let now = if goes_on { self.last } else { Last::of(e) };
            // Notices are one line each and stand together; messages stand
            // apart.
            let together = now == Last::Notice && self.last == Last::Notice;
            if !together {
                self.gap();
            }
            self.last = now;
        }
        self.flow.push(e.spot(), block);
        if let (Author::Bot, Some(run)) = (e.kind, e.run_id.as_deref()) {
            let from = self.did.map_or(from, |did| did.from);
            self.did = Some(Did { run, from, until });
        }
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
            let line = Row::text(HANG, line, self.page.t.muted).counting_readers();
            self.flow.push(None, vec![line].into());
        }
    }

    /// With details off, what the run that wrote last did in one line under
    /// the last of its messages in a row, and each step under that once
    /// you've opened it.
    fn tell(&mut self) {
        let Page { app, t, width, .. } = self.page;
        let did = self.did.take().filter(|_| !self.page.details());
        let Some(Did { run, from, until }) = did else {
            return;
        };
        let calls: Vec<_> = app.activity.between(run, from, until).collect();
        let Some(line) = steps::told(&calls, t, width) else {
            return;
        };
        self.flow.under([line.on(Target::Steps(run.to_string()))]);
        if app.opened.contains(run) {
            self.flow.under(steps::each(&calls, t, 2 * HANG, width));
        }
    }
}

/// For each of `entries`, the time from a bot's message to its run's next
/// message here: what the run did in between belongs under this one. The
/// run's first message also takes what it did before writing anything; with
/// `older` messages not loaded, only its number tells that it's the first,
/// so the message keeps its rows when they come. In one pass: a chat of
/// thousands of messages is laid out at every frame.
fn spans(entries: &[Entry], older: &Older) -> Vec<(i64, Option<i64>)> {
    let mut spans = vec![(0, None); entries.len()];
    let mut last_of: HashMap<&str, usize> = HashMap::new();
    for (index, e) in entries.iter().enumerate() {
        let (Author::Bot, Some(run)) = (e.kind, e.run_id.as_deref()) else {
            continue;
        };
        let before = last_of.insert(run, index);
        if let Some(before) = before {
            spans[before].1 = Some(e.ts_ms);
        }
        let all_here = *older == Older::None || e.reply == Some(0);
        let first = all_here && before.is_none();
        spans[index].0 = if first { i64::MIN } else { e.ts_ms };
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::HEAD_AGAIN_MS;
    use crate::tui::app::tests::{delta, message, posted};
    use crate::tui::app::{App, Msg, Screen};
    use crate::tui::keys::tests::run;
    use crate::tui::view::tests::{app, composer_area, screen};
    use forge_proto::RunStatus;

    /// developer says `text` in run `run_id`, `ts_ms` after the start.
    fn says(app: &mut App, seq: i64, run_id: &str, ts_ms: i64, text: &str) {
        let mut said = message(seq, "all", "developer", "bot", text);
        said.run_id = Some(run_id.into());
        said.ts_ms = ts_ms;
        app.update(posted(seq, &said));
    }

    /// The chat's own rows, from under the channel's name to the composer.
    fn drawn(app: &App) -> Vec<String> {
        let text = screen(app, 120, 32);
        let composer = composer_area(app, 120, 32).expect("a composer");
        let above = text.lines().take(usize::from(composer.y));
        let rows = above.filter_map(|row| row.split_once('│'));
        let rows = rows.map(|(_, chat)| chat.trim_end().to_string());
        let mut rows: Vec<String> = rows.skip(2).collect();
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        rows
    }

    #[test]
    fn a_bot_says_who_it_is_once_for_messages_in_a_row() {
        let mut app = app();
        says(&mut app, 1, "r1", 0, "One.");
        says(&mut app, 2, "r1", 1000, "Two.");
        assert_eq!(
            drawn(&app),
            ["   ✢ developer 01:00", "   │ One.", "", "   │ Two."]
        );
        for (what, run_id, ts_ms) in [
            ("another run", "r2", 2000),
            ("a while later", "r2", 2000 + HEAD_AGAIN_MS),
        ] {
            says(&mut app, ts_ms, run_id, ts_ms, "Three.");
            let rows = drawn(&app);
            assert!(rows[rows.len() - 2].contains("✢ developer"), "{what}");
        }
    }

    /// Nothing another wrote stands under a bot's name.
    #[test]
    fn a_bot_says_who_it_is_again_after_anyone_else() {
        for (author, kind) in [("you", "you"), ("qa", "bot"), ("forge", "forge")] {
            let mut app = app();
            says(&mut app, 1, "r1", 0, "One.");
            let mut between = message(2, "all", author, kind, "between");
            between.run_id = Some("r1".into());
            app.update(posted(2, &between));
            says(&mut app, 3, "r1", 3, "Two.");
            let rows = drawn(&app);
            assert!(rows[rows.len() - 2].contains("✢ developer"), "{rows:#?}");
        }
    }

    /// What a run did before it wrote anything stands under its first
    /// message, once, and what it did after each message under that one.
    #[test]
    fn what_a_run_did_before_its_first_message_stands_under_that_one_only() {
        use crate::tui::activity::tests::called;
        let mut app = app();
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
        let mut app = app();
        says(&mut app, 10, "r1", 10, "One.");
        says(&mut app, 30, "r1", 30, "Two.");
        app.update(posted(50, &message(50, "all", "you", "you", "And?")));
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
                "✢ developer 01:00",
                "│ One.",
                "",
                "│ Two.",
                "· 1 edit · 1 command · 1 read · 1 failed",
                "",
                "▌ you 01:00",
                "▌ And?",
                "",
                "✢ developer 01:00",
                "│ Three.",
                "· 1 read",
            ]
        );
    }

    #[test]
    fn a_running_bot_that_writes_nothing_has_its_spinning_spark_and_name() {
        let mut app = app();
        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Running)]));
        let you = message(1, "all", "you", "you", "fix it");
        app.update(posted(1, &you));
        assert_eq!(drawn(&app).last().unwrap(), "   ✢ developer");
        app.frame += 1;
        assert_eq!(drawn(&app).last().unwrap(), "   ✶ developer", "it spins");
        app.switch_details_of(Screen::Chat);
        assert_eq!(drawn(&app).last().unwrap(), "   ✶ developer · run #1");
        app.switch_details_of(Screen::Chat);
        app.frame -= 1;

        says(&mut app, 2, "r1", 2, "I'll look.");
        let rows = drawn(&app);
        assert_eq!(rows[rows.len() - 2..], ["   │ I'll look.", "   ✢ working…"]);

        app.update(Msg::Runs(vec![run(1, "all", RunStatus::Waiting)]));
        assert_eq!(drawn(&app).last().unwrap(), "   │ I'll look.", "it waits");
        app.update(Msg::Runs(vec![run(1, "ops", RunStatus::Running)]));
        assert_eq!(drawn(&app).last().unwrap(), "   │ I'll look.", "elsewhere");
    }

    #[test]
    fn a_bot_that_writes_isnt_said_to_work_too() {
        let mut app = app();
        let mut writes = run(1, "all", RunStatus::Running);
        writes.id = "run-1".into();
        app.update(Msg::Runs(vec![writes]));
        app.update(delta("On it"));
        let rows = drawn(&app);
        assert_eq!(rows, ["   ✢ developer  ● writing", "   │ On it▍"]);
    }
}
