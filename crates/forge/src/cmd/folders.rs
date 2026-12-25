//! `forge folder link`, `list` and `unlink`: where the folders that
//! projects work in are on this Mac.

use clap::Subcommand;
use forge::Client;
use forge::text::clean;
use forge_proto::{
    FactoryParams, FolderInfo, FolderLinkParams, FolderUnlinkParams, NewFolder, method,
};

#[derive(Subcommand)]
pub enum FolderCommand {
    /// List the folders linked on this Mac, and the projects in each.
    List,
    /// Say where a folder is on this Mac, or that it has moved. A project
    /// works in it once you name it: `forge project change <project>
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
                println!("no folder linked yet; link one with `forge folder link <name> <path>`");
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
        }
    }

    #[tokio::test]
    async fn a_folder_is_linked_by_its_whole_path_and_unlinked_by_name() {
        let here = std::env::current_dir().expect("a folder");
        let link = FolderCommand::Link {
            name: "shop".into(),
            path: "code/shop".into(),
        };
        let unlink = FolderCommand::Unlink {
            name: "shop".into(),
        };
        let whole = here.join("code/shop").display().to_string();
        for (command, asked, params) in [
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
        };
        assert_eq!(
            line(&shop),
            "shop · /code/shop · acme/shop on GitHub · shop, csv-export work there"
        );
        assert_eq!(
            unlinked(&shop),
            "shop is unlinked; /code/shop stays, but not its connection to acme/shop on GitHub"
        );
    }
}
