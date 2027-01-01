//! `forge project list`, `new`, `change` and `delete`: what the factory
//! works on.
//! Where a project's folder is on this Mac is `forge folder`'s.

use clap::{Args, Subcommand};
use forge::Client;
use forge::cards::list;
use forge::text::clean;
use forge_proto::{
    FactoryParams, ProjectChangeParams, ProjectDeleteParams, ProjectDeletion, ProjectInfo,
    ProjectNewParams, Set, method,
};

#[derive(Debug, PartialEq, Eq, Subcommand)]
pub enum ProjectCommand {
    /// List the factory's projects: the folder each works in, its bots, how
    /// many of its cards are open and whether something there waits on you.
    List,
    /// Make a project, with a board of its own.
    New {
        /// Lowercase letters, digits and `-`, like `csv-export`; not a
        /// bot's name, nor `all`.
        name: String,
        #[command(flatten)]
        is: ProjectArgs,
    },
    /// Change a project; what you leave out stays as it is.
    Change {
        name: String,
        #[command(flatten)]
        to: ProjectArgs,
    },
    /// Delete a project for good: its cards, its chat, its files and its
    /// memories. Its folder on this Mac, its branches and commits, and the
    /// bots stay. You're asked first.
    Delete {
        name: String,
        /// Don't ask.
        #[arg(long)]
        yes: bool,
    },
}

/// What you say a project is.
#[derive(Debug, PartialEq, Eq, Args)]
pub struct ProjectArgs {
    /// What it's about, in a sentence or a few: every run in it is told.
    #[arg(long, allow_hyphen_values = true)]
    about: Option<String>,
    /// Its bots, comma-separated, e.g. `developer,qa`; `none` for none.
    /// They read its chat, and the lead always does.
    #[arg(long)]
    bots: Option<String>,
    /// The folder its bots work in, by the name `pixelbots folder link` gave
    /// it. Several projects may work in one. With `none`, or if it never
    /// had one, its bots work without files.
    #[arg(long)]
    folder: Option<String>,
    /// Its board's own columns, all of them on one line, left to right:
    /// `Name=acts-as`, or `Name=acts-as:id`.
    ///
    /// A column acts as `backlog`, `ready`, `in_progress`, `review` or
    /// `done`. A board needs one `ready`, and at least one `backlog`,
    /// `in_progress` and `done`. Its id is its name in lowercase with `-`,
    /// unless you give another; cards stay in a column by its id. Write
    /// `\` before a `,`, `=`, `:` or `\` in a name.
    ///
    /// For example: `--columns 'Found=backlog,Draft
    /// it=ready,Sent=in_progress,Won=done,Lost=done:closed'`
    ///
    /// The five that a board has without: `--columns
    /// 'Backlog=backlog,Ready=ready,In progress=in_progress,Review=review,Done=done'`
    #[arg(long)]
    columns: Option<String>,
}

pub async fn project(
    client: &Client,
    factory: Option<String>,
    command: ProjectCommand,
) -> anyhow::Result<()> {
    let project: ProjectInfo = match command {
        ProjectCommand::List => {
            let projects: Vec<ProjectInfo> = client
                .call(method::PROJECT_LIST, FactoryParams { factory })
                .await?;
            for p in &projects {
                println!("{}", line(p));
            }
            return Ok(());
        }
        ProjectCommand::New { name, is } => {
            let params = new(factory, name, is);
            client.call(method::PROJECT_NEW, params).await?
        }
        ProjectCommand::Change { name, to } => {
            let params = change(factory, name, to);
            client.call(method::PROJECT_CHANGE, params).await?
        }
        ProjectCommand::Delete { name, yes } => {
            let params = ProjectDeleteParams { factory, name };
            let said = delete(client, params, |question| super::confirmed(question, yes)).await?;
            println!("{said}");
            return Ok(());
        }
    };
    println!("✓ {}", line(&project));
    Ok(())
}

/// Delete a project if you say yes to `confirmed`'s question, which says
/// what goes; what came of it.
async fn delete(
    client: &Client,
    params: ProjectDeleteParams,
    confirmed: impl FnOnce(&str) -> anyhow::Result<bool>,
) -> anyhow::Result<String> {
    let goes: ProjectDeletion = client.call(method::PROJECT_DELETION, &params).await?;
    if !confirmed(&question(&goes))? {
        return Ok("Kept.".into());
    }
    let gone: ProjectDeletion = client.call(method::PROJECT_DELETE, &params).await?;
    let (name, what) = (clean(&gone.name), counted(&gone));
    Ok(format!("✓ deleted {name}: {what}"))
}

fn question(goes: &ProjectDeletion) -> String {
    format!(
        "This can't be undone. {}, its chat and its memories go. So do Pixelbots’ older backups of \
         this factory, with all its projects; a new one is made without this project. The folder \
         on this Mac, its branches and the bots stay.\nDelete {}?",
        counted(goes),
        clean(&goes.name)
    )
}

/// `12 cards (3 open), 2 files`
fn counted(p: &ProjectDeletion) -> String {
    let of = |n: u32, one: &str| format!("{n} {one}{}", if n == 1 { "" } else { "s" });
    let open = match p.open {
        0 => String::new(),
        n => format!(" ({n} open)"),
    };
    format!("{}{open}, {}", of(p.cards, "card"), of(p.files, "file"))
}

fn new(factory: Option<String>, name: String, is: ProjectArgs) -> ProjectNewParams {
    ProjectNewParams {
        factory,
        name,
        about: is.about.unwrap_or_default(),
        bots: is.bots.map(|b| list(&b)).unwrap_or_default(),
        folder: is.folder.filter(|f| f != "none"),
        columns: is.columns,
    }
}

fn change(factory: Option<String>, name: String, to: ProjectArgs) -> ProjectChangeParams {
    ProjectChangeParams {
        factory,
        name,
        about: to.about,
        bots: to.bots.map(|b| list(&b)),
        folder: to.folder.map(|f| match f.as_str() {
            "none" => Set::Clear,
            _ => Set::To(f),
        }),
        columns: to.columns,
    }
}

/// `shop (main) · ~/code/shop · developer, qa · The web shop. · 2 cards open`
fn line(p: &ProjectInfo) -> String {
    let main = if p.main { " (main)" } else { "" };
    let mut facts = vec![format!("{}{main}", clean(&p.name)), works_in(p)];
    if !p.bots.is_empty() {
        facts.push(clean(&p.bots.join(", ")));
    }
    if !p.about.is_empty() {
        facts.push(clean(&p.about).replace('\n', " "));
    }
    if let Some(columns) = &p.columns {
        facts.push(format!("columns {}", clean(columns)));
    }
    match p.open {
        0 => {}
        1 => facts.push("1 card open".into()),
        n => facts.push(format!("{n} cards open")),
    }
    if p.waits {
        facts.push("◆ something waits on you".into());
    }
    facts.join(" · ")
}

/// Where `p`'s bots work.
fn works_in(p: &ProjectInfo) -> String {
    match (&p.folder, &p.path) {
        (_, Some(path)) => clean(path),
        (Some(folder), None) => format!("folder {} isn't linked here", clean(folder)),
        (None, None) => "no folder".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged;
    use clap::Parser;
    use forge_proto::{CardColumn, ColumnInfo};
    use serde_json::json;

    #[derive(Parser)]
    struct Typed {
        #[command(subcommand)]
        command: ProjectCommand,
    }

    fn typed(words: &[&str]) -> ProjectCommand {
        let words = [&["project"], words].concat();
        Typed::try_parse_from(words).expect("a command").command
    }

    fn shop() -> ProjectInfo {
        ProjectInfo {
            name: "shop".into(),
            about: String::new(),
            bots: Vec::new(),
            answers: None,
            open: 0,
            waits: false,
            last_at_ms: 0,
            quiet: false,
            folder: None,
            path: None,
            columns: None,
            main: true,
        }
    }

    /// What `words` ask the background service for: the method and its params.
    async fn asked(words: &[&str]) -> (String, serde_json::Value) {
        let (client, forged) = fake_forged::start(|call| fake_forged::ok(call, shop())).await;
        project(&client, Some("acme".into()), typed(words))
            .await
            .expect("done");
        drop(client);
        let call = forged.calls().await.pop().expect("a call");
        (call.method, call.params)
    }

    #[tokio::test]
    async fn a_new_project_is_what_you_say() {
        let words = "new csv-export --about Exports --bots developer,qa --folder shop";
        let words: Vec<&str> = words.split(' ').collect();
        assert_eq!(
            asked(&words).await,
            (
                method::PROJECT_NEW.to_string(),
                json!({ "factory": "acme", "name": "csv-export", "about": "Exports",
                    "bots": ["developer", "qa"], "folder": "shop", "columns": null })
            )
        );
        let (_, bare) = asked(&["new", "faq", "--folder", "none"]).await;
        assert_eq!(
            bare,
            json!({ "factory": "acme", "name": "faq", "about": "", "bots": [],
                "folder": null, "columns": null })
        );
    }

    /// A factory with an old `channels.toml` prints such commands, the
    /// channel's instructions as what it's about, whatever they begin with.
    #[tokio::test]
    async fn what_an_old_factory_prints_is_read_as_it_means() {
        for about in ["What's `down`, and why.", "- what's down", "--folder x"] {
            let (bots, folder) = (["--bots", "developer,lead"], ["--folder", "shop"]);
            let is = [&bots[..], &["--about", about], &folder].concat();
            for (what, method) in [
                ("new", method::PROJECT_NEW),
                ("change", method::PROJECT_CHANGE),
            ] {
                let (asked, params) = asked(&[&[what, "ops"], &*is].concat()).await;
                assert_eq!(asked, method);
                assert_eq!(params["name"], "ops");
                assert_eq!(params["about"], about);
                assert_eq!(params["bots"], json!(["developer", "lead"]));
            }
        }
    }

    #[tokio::test]
    async fn a_change_says_what_you_gave_and_none_takes_away() {
        let columns = "Found=backlog,Draft it=ready,Sent=in_progress,Won=done";
        let (asked_for, params) = asked(&["change", "faq", "--columns", columns]).await;
        assert_eq!(asked_for, method::PROJECT_CHANGE);
        assert_eq!(
            params,
            json!({ "factory": "acme", "name": "faq", "about": null, "bots": null,
                "folder": null, "columns": columns })
        );
        let words = ["change", "faq", "--folder", "none", "--bots", "none"];
        let (_, params) = asked(&words).await;
        assert_eq!(params["folder"], "clear");
        assert_eq!(params["bots"], json!([]));
    }

    #[tokio::test]
    async fn a_project_goes_only_once_you_said_yes_to_what_goes() {
        for (yes, came, calls) in [
            (
                false,
                "Kept.",
                vec![method::HELLO, method::PROJECT_DELETION],
            ),
            (
                true,
                "✓ deleted faq: 12 cards (3 open), 1 file",
                vec![
                    method::HELLO,
                    method::PROJECT_DELETION,
                    method::PROJECT_DELETE,
                ],
            ),
        ] {
            let faq = ProjectDeletion {
                name: "faq".into(),
                cards: 12,
                open: 3,
                files: 1,
            };
            let (client, forged) =
                fake_forged::start(move |call| fake_forged::ok(call, faq.clone())).await;
            let params = ProjectDeleteParams {
                factory: None,
                name: "faq".into(),
            };
            let said = delete(&client, params, |question| {
                assert!(question.starts_with("This can't be undone. 12 cards (3 open), 1 file"));
                assert!(question.contains("older backups of this factory, with all its projects;"));
                assert!(question.ends_with("\nDelete faq?"), "{question}");
                Ok(yes)
            });
            assert_eq!(said.await.expect("answered"), came);
            drop(client);
            let asked = forged.calls().await;
            let asked: Vec<_> = asked.iter().map(|call| call.method.as_str()).collect();
            assert_eq!(asked, calls);
        }
        let none = ProjectDeletion {
            name: "faq".into(),
            cards: 1,
            open: 0,
            files: 0,
        };
        assert_eq!(counted(&none), "1 card, 0 files");
    }

    /// The columns' form is said where you look for it, with an example.
    #[test]
    fn the_help_says_how_columns_are_written() {
        let Err(help) = Typed::try_parse_from(["project", "change", "--help"]) else {
            panic!("no help");
        };
        let help = help.to_string();
        let help = help.split_whitespace().collect::<Vec<_>>().join(" ");
        let five: Vec<String> = [
            CardColumn::Backlog,
            CardColumn::Ready,
            CardColumn::InProgress,
            CardColumn::Review,
            CardColumn::Done,
        ]
        .into_iter()
        .map(ColumnInfo::from)
        .map(|c| format!("{}={}", c.name, c.id))
        .collect();
        for said in [
            "Name=acts-as:id",
            "--columns 'Found=backlog,Draft it=ready",
            "Lost=done:closed'",
            &five.join(","),
        ] {
            assert!(help.contains(said), "{said}: {help}");
        }
    }

    /// What a project is about is yours or a bot's to write, and a folder's
    /// path may hold anything.
    #[test]
    fn a_project_is_printed_on_one_line_without_escapes() {
        assert_eq!(line(&shop()), "shop (main) · no folder");
        let csv = ProjectInfo {
            name: "csv\u{1b}[2J".into(),
            about: "Exports.\nFast \u{1b}[2Jones.".into(),
            bots: vec!["developer".into(), "qa".into()],
            folder: Some("shop\u{1b}[2J".into()),
            path: Some("/code/sh\u{1b}]0;pwned\u{7}op".into()),
            columns: Some("Found=backlog".into()),
            open: 2,
            waits: true,
            main: false,
            ..shop()
        };
        assert_eq!(
            line(&csv),
            "csv · /code/shop · developer, qa · Exports. Fast ones. · columns Found=backlog \
             · 2 cards open · ◆ something waits on you"
        );
        let elsewhere = ProjectInfo { path: None, ..csv };
        assert!(line(&elsewhere).starts_with("csv · folder shop isn't linked here · "));
    }
}
