//! `forge file list` and `show`: the texts a project's bots keep for it
//! (spec §10.2, ADR 55). One marked `!` was written after its run read
//! untrusted content. You read them here; the bots write them.

use clap::Subcommand;
use forge::Client;
use forge::text::{Out, clean, one_line, printed};
use forge::when::{date_and_clock, day, near, now_ms};
use forge_proto::{FileDetail, FileInfo, FileListParams, FileParams, FileVersion, method};
use std::fmt::Write as _;

#[derive(Debug, PartialEq, Eq, Subcommand)]
pub enum FileCommand {
    /// List a project's files, the last written first.
    List {
        project: String,
        /// Those removed instead: their versions are kept for 30 days.
        #[arg(long)]
        removed: bool,
    },
    /// Print one of a project's files, and what's known of it on stderr.
    Show {
        project: String,
        /// Its name, e.g. `websites.md`.
        name: String,
        /// An older version, by its number; without it, the newest.
        #[arg(long)]
        version: Option<u64>,
    },
}

pub async fn file(
    client: &Client,
    factory: Option<String>,
    command: FileCommand,
) -> anyhow::Result<()> {
    match command {
        FileCommand::List { project, removed } => {
            let params = FileListParams {
                factory,
                project: project.clone(),
                removed,
            };
            let files: Vec<FileInfo> = client.call(method::FILE_LIST, params).await?;
            if files.is_empty() {
                let which = if removed { "removed files" } else { "files" };
                println!("{} has no {which}", clean(&project));
            }
            let now = now_ms();
            for file in &files {
                println!("{}", line(file, now));
            }
        }
        FileCommand::Show {
            project,
            name,
            version,
        } => {
            let params = FileParams {
                factory,
                project,
                name,
                version,
            };
            let detail: FileDetail = client.call(method::FILE_GET, params).await?;
            eprintln!("{}", about(&detail));
            let out = Out::stdout();
            print!("{}", printed(&detail.text, out));
            // A file gets the text as it is.
            if out == Out::Terminal && !detail.text.ends_with('\n') {
                println!();
            }
        }
    }
    Ok(())
}

/// `! websites.md · version 9 · 1.2 KB · researcher on #115 · 11:17`
fn line(file: &FileInfo, now_ms: i64) -> String {
    let newest = &file.newest;
    let mark = if newest.tainted { "!" } else { " " };
    let mut line = format!(
        "{mark} {} · version {} · {} · {} · {}",
        one_line(&file.name),
        newest.version,
        size(newest.bytes),
        by(newest),
        near(newest.at_ms, now_ms)
    );
    if let Some(removed) = file.removed_at_ms {
        let _ = write!(line, " · removed {}", day(removed, now_ms));
    }
    line
}

/// What's known of the version shown, and which others there are.
fn about(detail: &FileDetail) -> String {
    let FileDetail { file, shown, .. } = detail;
    let mut about = format!(
        "{} · version {} of {} · {} · {} · {}",
        one_line(&file.name),
        shown.version,
        file.newest.version,
        size(shown.bytes),
        by_run(shown),
        date_and_clock(shown.at_ms)
    );
    if let Some(removed) = file.removed_at_ms {
        let _ = write!(about, "\nRemoved {}", date_and_clock(removed));
    }
    let others: Vec<String> = detail
        .versions
        .iter()
        .filter(|v| v.version != shown.version)
        .map(|v| v.version.to_string())
        .collect();
    if !others.is_empty() {
        let _ = write!(about, "\nOther versions kept: {}", others.join(", "));
    }
    if shown.tainted {
        about.push_str("\n! Written after its run read untrusted content");
    }
    about
}

/// Who wrote a version: `researcher on #115`, or you.
fn by(version: &FileVersion) -> String {
    who(version) + &on_card(version)
}

/// The same with the run it was written in: `researcher in run #412 on #115`.
fn by_run(version: &FileVersion) -> String {
    let run = version.run.map(|run| format!(" in run #{run}"));
    who(version) + &run.unwrap_or_default() + &on_card(version)
}

fn who(version: &FileVersion) -> String {
    version.by.as_deref().map_or("you".into(), one_line)
}

fn on_card(version: &FileVersion) -> String {
    let card = version.card.map(|card| format!(" on #{card}"));
    card.unwrap_or_default()
}

/// `312 bytes`, or `1.2 KB`, as the most a file may have is said in KB.
fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} byte{}", if bytes == 1 { "" } else { "s" });
    }
    let tenths = bytes * 10 / 1024;
    format!("{}.{} KB", tenths / 10, tenths % 10)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged;
    use clap::Parser;
    use serde_json::json;

    #[derive(Parser)]
    struct Typed {
        #[command(subcommand)]
        command: FileCommand,
    }

    fn websites() -> FileInfo {
        FileInfo {
            number: 7,
            project: "backlinks".into(),
            name: "websites.md".into(),
            yours: false,
            removed_at_ms: None,
            newest: FileVersion {
                version: 9,
                bytes: 1300,
                tainted: false,
                at_ms: 0,
                by: Some("researcher".into()),
                run: Some(412),
                card: Some(115),
            },
        }
    }

    /// What `words` ask the background service for: the method and its params.
    async fn asked(words: &str) -> (String, serde_json::Value) {
        let (client, forged) = fake_forged::start(|call| match call.method.as_str() {
            method::FILE_LIST => fake_forged::ok(call, [websites()]),
            _ => fake_forged::ok(
                call,
                FileDetail {
                    shown: websites().newest,
                    file: websites(),
                    text: String::new(),
                    versions: vec![websites().newest],
                },
            ),
        })
        .await;
        let typed = Typed::try_parse_from(words.split(' ')).expect("a command");
        let done = file(&client, Some("acme".into()), typed.command).await;
        done.expect("done");
        drop(client);
        let call = forged.calls().await.pop().expect("a call");
        (call.method, call.params)
    }

    #[tokio::test]
    async fn a_projects_files_are_asked_for_by_its_name() {
        let (list, params) = asked("file list backlinks").await;
        assert_eq!(list, method::FILE_LIST);
        let all = json!({ "factory": "acme", "project": "backlinks", "removed": false });
        assert_eq!(params, all);
        let (_, params) = asked("file list backlinks --removed").await;
        assert_eq!(params["removed"], true);
        let (show, params) = asked("file show backlinks websites.md --version 3").await;
        assert_eq!(show, method::FILE_GET);
        let third = json!({ "factory": "acme", "project": "backlinks", "name": "websites.md",
            "version": 3 });
        assert_eq!(params, third);
    }

    #[test]
    fn a_file_is_a_line_and_a_marked_one_says_so_first() {
        let when = near(0, 0);
        let facts = format!("version 9 · 1.2 KB · researcher on #115 · {when}");
        assert_eq!(line(&websites(), 0), format!("  websites.md · {facts}"));
        let mut odd = websites();
        odd.newest.tainted = true;
        odd.name = "a\u{1b}[2J\nb.md".into();
        odd.removed_at_ms = Some(0);
        assert_eq!(line(&odd, 0), format!("! a␊b.md · {facts} · removed today"));
        let yours = FileVersion {
            by: None,
            card: None,
            ..websites().newest
        };
        assert_eq!(by(&yours), "you");
        assert_eq!([0, 1, 1024].map(size), ["0 bytes", "1 byte", "1.0 KB"]);
    }

    #[test]
    fn who_wrote_a_version_is_said_as_far_as_its_known() {
        let written = |by: Option<&str>, run, card| {
            by_run(&FileVersion {
                by: by.map(String::from),
                run,
                card,
                ..websites().newest
            })
        };
        let bot = Some("writer");
        assert_eq!(written(bot, Some(4), None), "writer in run #4");
        assert_eq!(written(bot, None, Some(9)), "writer on #9");
        assert_eq!(written(None, None, None), "you");
    }

    #[test]
    fn a_shown_file_says_which_version_it_is_who_wrote_it_and_which_others_there_are() {
        let shown = FileVersion {
            version: 8,
            tainted: true,
            ..websites().newest
        };
        let detail = FileDetail {
            file: websites(),
            shown: shown.clone(),
            text: "# Sites\n".into(),
            versions: vec![websites().newest, shown],
        };
        let when = date_and_clock(0);
        assert_eq!(
            about(&detail),
            format!(
                "websites.md · version 8 of 9 · 1.2 KB · researcher in run #412 on #115 · {when}\n\
                 Other versions kept: 9\n\
                 ! Written after its run read untrusted content"
            )
        );
    }
}
