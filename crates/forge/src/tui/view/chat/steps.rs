//! What a bot did with its tools under its message (mockups `Main` and
//! `QaChat`): with the chat's details on, each call on a line of its own;
//! with them off, one line that counts them and the ones that failed, since
//! a fold never hides what went wrong (spec §17.1). A project's file it wrote
//! is named there and opens. Which calls belong under which message is the
//! chat's to decide, not this module's.

use super::{HANG, Theme};
use crate::tui::activity::ToolCall;
use crate::tui::app::App;
use crate::tui::spots::Target;
use crate::tui::view::links::link;
use crate::tui::view::project::files::name;
use crate::tui::view::rows::Row;
use crate::tui::view::text::tail_cut;
use forge::text::one_line;
use forge_proto::{FileInfo, StepStatus};
use ratatui::text::Span;

/// The column of what a tool did, after the tool's verb.
const VERB: usize = 9;

/// Each call on its line, `indent` columns in: its verb, what it acted on
/// cut to `width`, and `· failed` when it did. Only one that failed is as
/// bright as the words.
pub(super) fn each(
    app: &App,
    calls: &[&ToolCall],
    t: &Theme,
    indent: u16,
    width: usize,
) -> Vec<Row> {
    let set_in = usize::from(indent.saturating_sub(HANG));
    let room = width.saturating_sub(VERB + set_in);
    calls
        .iter()
        .map(|call| {
            let failed = call.status == StepStatus::Failed;
            let style = if failed { t.text } else { t.muted };
            let file = call.file.as_deref().map(|named| file_name(app, named));
            let target = file.as_ref().unwrap_or(&call.target);
            let mut spans = vec![
                Span::styled(format!("{:<VERB$}", call.verb), t.muted),
                Span::styled(tail_cut(target, room.saturating_sub(9)), style),
            ];
            if failed {
                spans.push(Span::styled(" · failed", t.bad));
            }
            Row::new(indent, spans)
        })
        .collect()
}

/// The project file a bot `named`, by its name also where it gave the
/// number of one that's there.
fn file_name(app: &App, named: &str) -> String {
    match app.file_named(named) {
        Some(file) => one_line(&file.name),
        None if named.parse::<u64>().is_ok() => format!("project file {named}"),
        None => named.to_string(),
    }
}

/// The project's files that calls wrote, in words.
struct Wrote {
    /// The one file's name, or how many there are.
    says: Vec<Span<'static>>,
    /// The file a click on that opens: the last written that's still there.
    opens: Option<u64>,
}

impl Wrote {
    /// None if none was written.
    fn of(app: &App, calls: &[&ToolCall], t: &Theme) -> Option<Self> {
        let mut files: Vec<(Option<&FileInfo>, &str)> = Vec::new();
        for named in calls.iter().filter_map(|call| call.wrote()) {
            let file = app.file_named(named);
            let is_another = |(other, name): &(Option<&FileInfo>, &str)| match (other, file) {
                (Some(other), Some(file)) => other.number != file.number,
                _ => *name != named,
            };
            files.retain(is_another);
            files.push((file, named));
        }
        let last = files.iter().rev().find_map(|(file, _)| *file);
        let says = match (files.as_slice(), last) {
            ([], _) => return None,
            ([_], Some(file)) => name(file, usize::MAX, link(t), t),
            ([(_, named)], None) => vec![Span::styled(file_name(app, named), t.muted)],
            (many, last) => {
                let style = last.map_or(t.muted, |_| link(t));
                vec![Span::styled(format!("{} files", many.len()), style)]
            }
        };
        Some(Self {
            says,
            opens: last.map(|file| file.number),
        })
    }
}

/// What calls with one of `verbs` are counted as.
struct Kind {
    verbs: &'static [&'static str],
    one: &'static str,
    many: &'static str,
}

/// What a run's calls are counted as, in the order they're said.
const KINDS: [Kind; 3] = [
    Kind {
        verbs: &["write", "edit", "delete"],
        one: "edit",
        many: "edits",
    },
    Kind {
        verbs: &["read", "list", "search"],
        one: "read",
        many: "reads",
    },
    Kind {
        verbs: &["run"],
        one: "command",
        many: "commands",
    },
];

/// `· 1 read`, `· 2 reads`.
fn count(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("· 1 {one}"),
        n => format!("· {n} {many}"),
    }
}

fn steps(n: usize) -> String {
    count(n, "step", "steps")
}

/// `calls` by their kinds, `· 2 edits · 3 commands`. One of no kind is
/// another step where something is said `before` it, a kind or a file. What
/// was to write a project's file is no edit: that's of the project's folder.
fn kinds(calls: &[&ToolCall], before: Option<&Wrote>) -> String {
    let mut said = Vec::new();
    let mut rest = calls.len();
    for kind in &KINDS {
        let of =
            |call: &&&ToolCall| call.file.is_none() && kind.verbs.contains(&call.verb.as_str());
        let n = calls.iter().filter(of).count();
        rest -= n;
        if n > 0 {
            said.push(count(n, kind.one, kind.many));
        }
    }
    if said.is_empty() && before.is_none() {
        said.push(steps(rest));
    } else if rest > 0 {
        said.push(count(rest, "other step", "other steps"));
    }
    said.join(" ")
}

/// What stands folded in one muted line: the `earlier` messages of its run,
/// the project's files it wrote, then its other calls, `· 2 edits ·
/// 3 commands · × 1 failed`. Where that's wider than `width`, only how many
/// others there were, and then how many in all; nothing when there's none of
/// either.
pub(in crate::tui::view) fn told(
    app: &App,
    calls: &[&ToolCall],
    earlier: usize,
    t: &Theme,
    width: usize,
) -> Option<Row> {
    let earlier = (earlier > 0).then(|| count(earlier, "earlier message", "earlier messages"));
    if calls.is_empty() {
        return earlier.map(|said| Row::text(HANG, said, t.muted));
    }
    let failures = calls.iter().filter(|c| c.status == StepStatus::Failed);
    let failed = match failures.count() {
        0 => String::new(),
        n => format!(" · × {n} failed"),
    };
    let line = |wrote: Option<&Wrote>, counted: String| {
        let mut row = Folded::default();
        row.say(earlier.clone().unwrap_or_default(), t);
        if let Some(wrote) = wrote {
            row.say("· wrote".into(), t);
            row.name(wrote);
        }
        row.say(counted, t);
        if !failed.is_empty() {
            row.spans.push(Span::styled(failed.clone(), t.bad));
        }
        row
    };
    let wrote = Wrote::of(app, calls, t);
    let others: Vec<&ToolCall> = calls
        .iter()
        .copied()
        .filter(|c| c.wrote().is_none())
        .collect();
    let mut lines = vec![line(wrote.as_ref(), kinds(&others, wrote.as_ref()))];
    if wrote.is_some() && !others.is_empty() {
        lines.push(line(wrote.as_ref(), steps(others.len())));
    }
    let all = line(None, steps(calls.len()));
    let fits = lines.into_iter().find(|line| line.width() <= width);
    Some(fits.unwrap_or(all).row())
}

/// The folded line as it's put together, its parts a space apart.
#[derive(Default)]
struct Folded {
    spans: Vec<Span<'static>>,
    /// The columns that open a file, from where and how many, and its
    /// number.
    opens: Option<(usize, usize, u64)>,
}

impl Folded {
    fn width(&self) -> usize {
        self.spans.iter().map(Span::width).sum()
    }

    fn space(&mut self) {
        if !self.spans.is_empty() {
            self.spans.push(Span::raw(" "));
        }
    }

    fn say(&mut self, words: String, t: &Theme) {
        if !words.is_empty() {
            self.space();
            self.spans.push(Span::styled(words, t.muted));
        }
    }

    fn name(&mut self, wrote: &Wrote) {
        self.space();
        let from = self.width();
        self.spans.extend(wrote.says.iter().cloned());
        let wide = self.width() - from;
        self.opens = wrote.opens.map(|file| (from, wide, file));
    }

    fn row(self) -> Row {
        let row = Row::new(HANG, self.spans);
        let Some((from, wide, file)) = self.opens else {
            return row;
        };
        let columns = |n: usize| u16::try_from(n).unwrap_or(u16::MAX);
        let from = HANG.saturating_add(columns(from));
        row.on_part(from, columns(wide), Target::WrittenFile(file))
    }
}

#[cfg(test)]
mod tests {
    use super::{Theme, ToolCall, told};
    use crate::tui::activity::Activity;
    use crate::tui::activity::tests::{call, called, event};
    use crate::tui::app::tests::{message, posted};
    use crate::tui::app::{App, Msg};
    use crate::tui::keys::tests::run;
    use crate::tui::view::tests::{beside, in_shop, screen};
    use forge::columns::wide;
    use forge_proto::{RunStatus, StepStatus};

    /// A chat with developer's message in run #1 and, after it, the calls
    /// of `tools`, each `(tool, target, failed)`.
    fn did(tools: &[(&str, &str, bool)]) -> App {
        let mut app = in_shop();
        app.update(Msg::Runs(vec![run(1, "shop", RunStatus::Running)]));
        let mut said = message(10, "shop", "developer", "bot", "I'll run the tests.");
        said.run_id = Some("r1".into());
        app.update(posted(10, &said));
        let events = tools
            .iter()
            .zip(1..)
            .map(|((tool, target, failed), seq)| {
                let mut c = call("r1", tool, target);
                if *failed {
                    c.status = StepStatus::Failed;
                }
                event(seq, 20 + seq, &c)
            })
            .collect();
        app.update(Msg::Activity(events));
        app
    }

    #[test]
    fn with_details_off_a_messages_calls_fold_into_one_line_that_counts_the_failed() {
        let mut app = did(&[
            ("run_command", "cargo test", true),
            ("read_file", "src/lib.rs", false),
            ("edit_file", "src/lib.rs", false),
        ]);
        app.update(Msg::Resized {
            width: 120,
            height: 32,
        });
        let text = screen(&app, 120, 32);
        assert!(
            text.contains("│       · 1 edit · 1 read · 1 command · × 1 failed"),
            "{text}"
        );
        for each in ["cargo test", "read     src/lib.rs"] {
            assert!(!text.contains(each), "{each:?} folds: {text}");
        }

        app.switch_details();
        let text = screen(&app, 120, 32);
        assert!(
            text.contains("│       run      cargo test · failed"),
            "{text}"
        );
        assert!(text.contains("│       read     src/lib.rs"), "{text}");
        assert!(!text.contains("1 command"), "{text}");
    }

    /// A click on the line shows that run's steps above it and no other's,
    /// without the chat's details; the line stays where it is, so a second
    /// click there folds them again. In a chat with room under its last
    /// message too.
    #[test]
    fn a_click_on_the_line_opens_that_runs_steps_and_another_folds_them() {
        use crate::tui::messages::Place;
        use crate::tui::mouse::tests::click_on;
        let mut app = did(&[("run_command", "cargo test", true)]);
        app.update(Msg::Runs(vec![
            run(2, "shop", RunStatus::Completed),
            run(1, "shop", RunStatus::Running),
        ]));
        let mut theirs = message(40, "shop", "qa", "bot", "I'll look too.");
        theirs.run_id = Some("r2".into());
        app.update(posted(40, &theirs));
        let read = |n| called(n, 50, "r2", "read_file", &format!("src/{n}.rs"));
        app.update(Msg::Activity((100..160).map(read).collect()));
        app.update(Msg::Resized {
            width: 120,
            height: 32,
        });
        let kept = app.display();
        let row_of = |app: &App, words: &str| {
            let text = screen(app, 120, 32);
            let row = text.lines().position(|row| row.contains(words));
            row.unwrap_or_else(|| panic!("no {words}:\n{text}"))
        };

        let at = row_of(&app, "· 60 reads");
        assert!(click_on(&mut app, "· 60 reads").is_empty());
        assert_eq!(row_of(&app, "· 60 reads"), at, "it stays");
        assert_eq!(row_of(&app, "read     src/159.rs"), at - 1);
        assert!(!screen(&app, 120, 32).contains("cargo test"), "not theirs");
        assert_eq!(app.display(), kept, "a click changes no setting");

        click_on(&mut app, "· 60 reads");
        assert_eq!(row_of(&app, "· 60 reads"), at);
        assert!(!screen(&app, 120, 32).contains("src/159.rs"));
        assert_eq!(app.place, Place::Newest, "it follows what comes again");
    }

    #[test]
    fn a_fold_says_in_words_what_the_calls_came_to() {
        let with = |earlier: usize, calls: &[(&str, bool)], width: usize| -> Vec<String> {
            let calls: Vec<ToolCall> = calls
                .iter()
                .zip(1..)
                .map(|((tool, failed), seq)| {
                    let mut activity = Activity::default();
                    let mut call = call("r1", tool, "x");
                    if *failed {
                        call.status = StepStatus::Failed;
                    }
                    activity.take(&event(seq, seq, &call));
                    let mut taken = activity.between("r1", i64::MIN, None);
                    taken.next().unwrap().clone()
                })
                .collect();
            let calls: Vec<&ToolCall> = calls.iter().collect();
            let row = told(&App::default(), &calls, earlier, &Theme::plain(), width);
            row.iter().map(|row| row.line.to_string()).collect()
        };
        let folded = |calls: &[(&str, bool)], width| with(0, calls, width);
        for (calls, said) in [
            (vec![("read_file", false)], "    · 1 read"),
            (vec![("save_memory", false)], "    · 1 step"),
            (
                vec![("save_memory", false), ("ask_bot", true)],
                "    · 2 steps · × 1 failed",
            ),
            (
                vec![("ask_bot", false), ("run_command", false)],
                "    · 1 command · 1 other step",
            ),
            (
                vec![
                    ("list_files", false),
                    ("search_files", false),
                    ("edit_file", false),
                ],
                "    · 1 edit · 2 reads",
            ),
            (
                vec![
                    ("write_file", true),
                    ("delete_file", true),
                    ("read_skill", false),
                ],
                "    · 2 edits · 1 read · × 2 failed",
            ),
        ] {
            assert_eq!(folded(&calls, 80), [said]);
        }
        assert_eq!(folded(&[], 80), [] as [&str; 0], "no calls, no line");
        let many = [("run_command", true), ("read_file", false), ("x", false)];
        let whole = "    · 1 read · 1 command · 1 other step · × 1 failed";
        assert_eq!(folded(&many, wide(whole) - 4), [whole]);
        let short = "    · 3 steps · × 1 failed";
        assert_eq!(folded(&many, wide(whole) - 5), [short], "a column less");

        let whole = "    · 6 earlier messages · 1 read · 1 command · 1 other step · × 1 failed";
        assert_eq!(with(6, &many, wide(whole) - 4), [whole]);
        let short = "    · 6 earlier messages · 3 steps · × 1 failed";
        assert_eq!(with(6, &many, wide(whole) - 5), [short]);
        assert_eq!(with(1, &[], 80), ["    · 1 earlier message"], "no steps");

        let wrote = [("edit_file", false), ("write_kept_file", false)];
        let whole = "    · 2 earlier messages · wrote x · 1 edit";
        assert_eq!(with(2, &wrote, 80), [whole], "what it wrote first");
    }

    #[test]
    fn with_details_off_a_messages_head_has_no_run_number() {
        let mut app = did(&[]);
        app.update(Msg::Activity(vec![called(1, 20, "r1", "read_file", "x")]));
        let text = screen(&app, 120, 32);
        let head = text
            .lines()
            .map(beside)
            .find(|l| l.contains("▚▄▞ developer"))
            .unwrap();
        assert!(!head.contains("run #1"), "{head}");
        app.switch_details();
        let text = screen(&app, 120, 32);
        let head = text
            .lines()
            .map(beside)
            .find(|l| l.contains("▚▄▞ developer"))
            .unwrap();
        assert!(head.contains(" · run #1"), "{head}");
    }
}
