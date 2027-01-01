//! `forge folder link`, `list`, `unlink` and `change`: where the folders
//! that projects work in are on this Mac, and how a card's own copy is made
//! of one.

use clap::{ArgGroup, Subcommand, ValueEnum};
use forge::Client;
use forge::cards::list;
use forge::text::clean;
use forge_proto::{
    FactoryParams, FolderChangeParams, FolderInfo, FolderLinkParams, FolderUnlinkParams, NewFolder,
    method,
};

#[derive(Subcommand)]
pub enum FolderCommand {
    /// List the folders linked on this Mac, and the projects in each.
    List,
    /// Say where a folder is on this Mac, or that it has moved. A project
    /// works in it once you name it: `pixelbots project change <project>
    /// --folder <name>`.
    Link {
        /// A short name for the folder, like `shop`.
        name: String,
        /// The folder with your code (`.` for this one). Not the factory's
        /// folder: bots never change files there.
        path: String,
    },
    /// Forget where a folder is on this Mac, and its connection to GitHub.
    /// What's in it stays. One that a project works in can't be unlinked.
    Unlink { name: String },
    /// Change how a card's own copy is made of a folder, from the next one
    /// on, and what's checked before its work comes in. What you leave out
    /// stays.
    #[command(group = ArgGroup::new("what").required(true).multiple(true))]
    Change {
        name: String,
        /// With `off`, new cards share your checkout and can run at the same time.
        /// Automatic backlog picks skip this folder.
        #[arg(long, group = "what")]
        copies: Option<Switch>,
        /// Files and folders that Git ignores and each copy is to have too,
        /// comma-separated, e.g. `node_modules,.env`; `none` for none.
        ///
        /// They're cloned as a copy is made, and a card's commands can read
        /// them, keys too.
        #[arg(long, group = "what")]
        bring: Option<String>,
        /// A command that has to pass before a card's work comes into your
        /// branch, e.g. `"cargo test"`: once for each, in their order; all
        /// of them, or `none` for none.
        ///
        /// It runs in the card's copy, as the card's own commands do.
        #[arg(long = "check", group = "what", value_name = "COMMAND")]
        checks: Option<Vec<String>>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Switch {
    On,
    Off,
}

pub async fn folder(
    client: &Client,
    factory: Option<String>,
    command: FolderCommand,
) -> anyhow::Result<()> {
    match command {
        FolderCommand::List => {
            let folders: Vec<FolderInfo> = client
                .call(method::FOLDER_LIST, FactoryParams { factory })
                .await?;
            if folders.is_empty() {
                println!(
                    "no folder linked yet; link one with `pixelbots folder link <name> <path>`"
                );
            }
            for f in &folders {
                println!("{}", line(f));
            }
        }
        FolderCommand::Link { name, path } => {
            let path = std::path::absolute(&path)?.display().to_string();
            let folder = NewFolder { name, path };
            let params = FolderLinkParams { factory, folder };
            let f: FolderInfo = client.call(method::FOLDER_LINK, params).await?;
            println!("✓ {}", line(&f));
        }
        FolderCommand::Unlink { name } => {
            let params = FolderUnlinkParams { factory, name };
            let f: FolderInfo = client.call(method::FOLDER_UNLINK, params).await?;
            println!("✓ {}", unlinked(&f));
        }
        FolderCommand::Change {
            name,
            copies,
            bring,
            checks,
        } => {
            let params = FolderChangeParams {
                factory,
                name,
                copies: copies.map(|copies| copies == Switch::On),
                bring: bring.as_deref().map(list),
                checks: checks.map(|named| match named.as_slice() {
                    [none] if none == "none" => Vec::new(),
                    _ => named,
                }),
            };
            let f: FolderInfo = client.call(method::FOLDER_CHANGE, params).await?;
            println!("✓ {}", line(&f));
        }
    }
    Ok(())
}

/// `shop · /code/shop · acme/shop on GitHub · csv-export, shop work there`
fn line(f: &FolderInfo) -> String {
    let mut facts = vec![clean(&f.name), clean(&f.path)];
    facts.extend(f.github.as_ref().map(|r| format!("{} on GitHub", clean(r))));
    facts.push(match f.projects.as_slice() {
        [] => "no project works there".into(),
        [one] => format!("{} works there", clean(one)),
        more => format!("{} work there", clean(&more.join(", "))),
    });
    if !f.copies {
        facts.push("copies are off".into());
        return facts.join(" · ");
    }
    if !f.bring.is_empty() {
        facts.push(format!("copies bring {}", clean(&f.bring.join(", "))));
    }
    if !f.checks.is_empty() {
        let checks = clean(&f.checks.join("`, `"));
        facts.push(format!("checked with `{checks}`"));
    }
    facts.join(" · ")
}

/// What unlinking `f` came to, and what it left.
fn unlinked(f: &FolderInfo) -> String {
    let github = match &f.github {
        Some(repo) => format!(", but not its connection to {} on GitHub", clean(repo)),
        None => String::new(),
    };
    format!(
        "{} is unlinked; {} stays{github}",
        clean(&f.name),
        clean(&f.path)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged;
    use serde_json::json;

    fn shop() -> FolderInfo {
        FolderInfo {
            name: "shop".into(),
            path: "/code/shop".into(),
            github: None,
            projects: Vec::new(),
            copies: true,
            bring: Vec::new(),
            checks: Vec::new(),
        }
    }

    #[tokio::test]
    async fn a_folder_is_linked_by_its_whole_path_and_changed_and_unlinked_by_name() {
        let here = std::env::current_dir().expect("a folder");
        let link = FolderCommand::Link {
            name: "shop".into(),
            path: "code/shop".into(),
        };
        let unlink = FolderCommand::Unlink {
            name: "shop".into(),
        };
        let change = |copies, bring: Option<&str>| FolderCommand::Change {
            name: "shop".into(),
            copies,
            bring: bring.map(String::from),
            checks: None,
        };
        let check = |checks: &[&str]| FolderCommand::Change {
            name: "shop".into(),
            copies: None,
            bring: None,
            checks: Some(checks.iter().map(ToString::to_string).collect()),
        };
        let whole = here.join("code/shop").display().to_string();
        for (command, asked, params) in [
            (
                change(Some(Switch::Off), None),
                method::FOLDER_CHANGE,
                json!({ "factory": "acme", "name": "shop", "copies": false, "bring": null,
                    "checks": null }),
            ),
            (
                check(&["cargo test", "cargo clippy, all"]),
                method::FOLDER_CHANGE,
                json!({ "factory": "acme", "name": "shop", "copies": null, "bring": null,
                    "checks": ["cargo test", "cargo clippy, all"] }),
            ),
            (
                check(&["none"]),
                method::FOLDER_CHANGE,
                json!({ "factory": "acme", "name": "shop", "copies": null, "bring": null,
                    "checks": [] }),
            ),
            (
                change(None, Some(".env, node_modules")),
                method::FOLDER_CHANGE,
                json!({ "factory": "acme", "name": "shop", "copies": null,
                    "bring": [".env", "node_modules"], "checks": null }),
            ),
            (
                change(Some(Switch::On), Some("none")),
                method::FOLDER_CHANGE,
                json!({ "factory": "acme", "name": "shop", "copies": true, "bring": [],
                    "checks": null }),
            ),
            (
                link,
                method::FOLDER_LINK,
                json!({ "factory": "acme", "folder": { "name": "shop", "path": whole } }),
            ),
            (
                unlink,
                method::FOLDER_UNLINK,
                json!({ "factory": "acme", "name": "shop" }),
            ),
        ] {
            let (client, forged) = fake_forged::start(|call| fake_forged::ok(call, shop())).await;
            folder(&client, Some("acme".into()), command)
                .await
                .expect("done");
            drop(client);
            let call = forged.calls().await.pop().expect("a call");
            assert_eq!((call.method.as_str(), call.params), (asked, params));
        }
    }

    /// A folder's path may hold anything.
    #[test]
    fn a_folder_is_printed_without_escapes() {
        assert_eq!(line(&shop()), "shop · /code/shop · no project works there");
        assert_eq!(unlinked(&shop()), "shop is unlinked; /code/shop stays");
        let odd = |word: &str| format!("{word}\u{1b}[2J");
        let shop = FolderInfo {
            name: odd("shop"),
            path: odd("/code/shop"),
            github: Some(odd("acme/shop")),
            projects: vec![odd("shop"), odd("csv-export")],
            copies: true,
            bring: vec![odd(".env"), odd("node_modules")],
            checks: vec![odd("cargo test"), odd("npm test")],
        };
        assert_eq!(
            line(&shop),
            "shop · /code/shop · acme/shop on GitHub · shop, csv-export work there · copies bring \
             .env, node_modules · checked with `cargo test`, `npm test`"
        );
        // Nothing comes in from a copy then, so nothing is checked.
        let off = FolderInfo {
            copies: false,
            checks: vec!["cargo test".into()],
            ..self::shop()
        };
        assert!(line(&off).ends_with(" · copies are off"), "{}", line(&off));
        assert_eq!(
            unlinked(&shop),
            "shop is unlinked; /code/shop stays, but not its connection to acme/shop on GitHub"
        );
    }
}
