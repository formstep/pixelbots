//! Human-only bot identity commands: delete (ADR 71) and rename. A bot is
//! made and its instructions changed by asking one (ADR 38).

use clap::Subcommand;
use forge::Client;
use forge::text::clean;
use forge_proto::{BotDeleteParams, BotDeletion, BotRenameParams, BotRenamed, method};

#[derive(Debug, PartialEq, Eq, Subcommand)]
pub enum BotCommand {
    /// Give a bot an unused id. Its history, memories and permissions go
    /// with it. The factory files are left uncommitted for you to inspect.
    Rename {
        /// Its current id.
        bot: String,
        /// Its new id, e.g. `code-reviewer`.
        to: String,
    },
    /// Delete a bot for good: its folder in the factory's repository and its
    /// memories. What it said and did stays, and its open cards, with no bot
    /// on them. Pixelbots commits nothing. You're asked first.
    Delete {
        /// Its id, e.g. `reviewer`.
        bot: String,
        /// Don't ask.
        #[arg(long)]
        yes: bool,
    },
}

pub async fn bot(
    client: &Client,
    factory: Option<String>,
    command: BotCommand,
) -> anyhow::Result<()> {
    let said = match command {
        BotCommand::Delete { bot, yes } => {
            let params = BotDeleteParams { factory, bot };
            delete(client, params, |question| super::confirmed(question, yes)).await?
        }
        BotCommand::Rename { bot, to } => {
            rename(client, BotRenameParams { factory, bot, to }).await?
        }
    };
    println!("{said}");
    Ok(())
}

async fn rename(client: &Client, params: BotRenameParams) -> anyhow::Result<String> {
    let renamed: BotRenamed = client.call(method::BOT_RENAME, &params).await?;
    let mut said = format!(
        "✓ {} is now called {}; its history, memories and permissions came along. Inspect and commit the factory's file changes.",
        clean(&renamed.old),
        clean(&renamed.bot)
    );
    for check in renamed.check {
        said.push('\n');
        said.push_str(&clean(&check));
    }
    Ok(said)
}

/// Delete a bot if you say yes to `confirmed`'s question, which says what
/// goes; what came of it.
async fn delete(
    client: &Client,
    params: BotDeleteParams,
    confirmed: impl FnOnce(&str) -> anyhow::Result<bool>,
) -> anyhow::Result<String> {
    let goes: BotDeletion = client.call(method::BOT_DELETION, &params).await?;
    if !confirmed(&question(&goes))? {
        return Ok("Kept.".into());
    }
    let gone: BotDeletion = client.call(method::BOT_DELETE, &params).await?;
    let (bot, folder) = (clean(&gone.bot), clean(&gone.folder));
    let commit = if gone.committed {
        ", which is yours to commit"
    } else {
        ""
    };
    Ok(format!(
        "✓ deleted {bot}: {}, {folder}{commit}",
        counted(gone.memories, "memory", "memories")
    ))
}

fn question(goes: &BotDeletion) -> String {
    let mut said = vec!["This can't be undone.".to_string()];
    // Words of memories it let go lately may be all there is.
    if goes.backups {
        let (goes, with) = match goes.memories {
            0 => ("What's left of its memories goes".into(), "it"),
            1 => ("Its memory goes".into(), "it"),
            n => (format!("Its {n} memories go"), "them"),
        };
        said.push(format!(
            "{goes}, and Pixelbots’ older backups of this factory with {with}; a new one is made \
             without {with}."
        ));
    }
    let mut folder = format!("Its folder, {}, goes", clean(&goes.folder));
    if goes.committed {
        folder.push_str("; what was committed of it stays in Git's history");
        if goes.uncommitted {
            folder.push_str(", and changes in it that aren't committed are lost");
        }
    }
    folder.push('.');
    said.push(folder);
    match goes.cards {
        0 => {}
        1 => said.push("Its open card stays, with no bot on it.".into()),
        n => said.push(format!("Its {n} open cards stay, with no bot on them.")),
    }
    let projects: Vec<String> = goes.projects.iter().map(|name| clean(name)).collect();
    match projects.as_slice() {
        [] => {}
        [one] => said.push(format!("The project {one} goes on without it.")),
        [rest @ .., last] => said.push(format!(
            "The projects {} and {last} go on without it.",
            rest.join(", ")
        )),
    }
    said.push("What it said and did stays.".into());
    format!("{}\nDelete {}?", said.join(" "), clean(&goes.bot))
}

fn counted(n: u32, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged;

    #[tokio::test]
    async fn a_rename_passes_both_ids_and_lists_what_the_operator_must_check() {
        let (client, forged) = fake_forged::start(|call| {
            fake_forged::ok(
                call,
                BotRenamed {
                    old: "reviewer".into(),
                    bot: "code-reviewer".into(),
                    check: vec!["check AGENTS.md".into()],
                },
            )
        })
        .await;
        let said = rename(
            &client,
            BotRenameParams {
                factory: Some("acme".into()),
                bot: "reviewer".into(),
                to: "code-reviewer".into(),
            },
        )
        .await
        .unwrap();
        assert!(said.contains("reviewer is now called code-reviewer"));
        assert!(said.ends_with("\ncheck AGENTS.md"));
        drop(client);
        let calls = forged.calls().await;
        assert_eq!(
            calls.iter().map(|c| c.method.as_str()).collect::<Vec<_>>(),
            [method::HELLO, method::BOT_RENAME]
        );
        assert_eq!(
            calls[1].params,
            serde_json::json!({"factory":"acme", "bot":"reviewer", "to":"code-reviewer"})
        );
    }

    fn reviewer() -> BotDeletion {
        BotDeletion {
            bot: "reviewer".into(),
            folder: "bots/reviewer".into(),
            committed: true,
            uncommitted: true,
            memories: 12,
            backups: true,
            cards: 3,
            projects: vec!["forge".into(), "web".into(), "birddog".into()],
        }
    }

    #[tokio::test]
    async fn a_bot_goes_only_once_you_said_yes_to_what_goes() {
        let asked_for = [method::HELLO, method::BOT_DELETION, method::BOT_DELETE];
        for (yes, came, calls) in [
            (false, "Kept.", &asked_for[..2]),
            (
                true,
                "✓ deleted reviewer: 12 memories, bots/reviewer, which is yours to commit",
                &asked_for[..],
            ),
        ] {
            let (client, forged) =
                fake_forged::start(move |call| fake_forged::ok(call, reviewer())).await;
            let params = BotDeleteParams {
                factory: Some("acme".into()),
                bot: "reviewer".into(),
            };
            let said = delete(&client, params, |asked| {
                assert_eq!(asked, question(&reviewer()));
                Ok(yes)
            });
            assert_eq!(said.await.expect("answered"), came);
            drop(client);
            let asked = forged.calls().await;
            let names: Vec<_> = asked.iter().map(|call| call.method.as_str()).collect();
            assert_eq!(names, calls);
            let its = serde_json::json!({ "factory": "acme", "bot": "reviewer" });
            assert!(asked[1..].iter().all(|call| call.params == its));
        }
    }

    #[tokio::test]
    async fn every_blocking_reference_reaches_the_shell_without_a_confirmation() {
        const WHY: &str = "`reviewer` can't be deleted yet: change or remove these so they no longer name it:\n\
             routines: `after`, `nightly`\nworkflows: `fix`, `release`\npolicies: `review-limits`";
        let (client, forged) = fake_forged::start(|call| {
            let data = serde_json::json!({ "in_the_way": "references", "references": {
                "routines": ["after", "nightly"], "workflows": ["fix", "release"],
                "policies": ["review-limits"]
            } });
            let error =
                forge_proto::RpcError::new(forge_proto::code::CONFLICT, WHY).with_data(data);
            forge_proto::encode(&forge_proto::Response::err(Some(call.id), error))
        })
        .await;
        let params = BotDeleteParams {
            factory: Some("acme".into()),
            bot: "reviewer".into(),
        };
        let refused = delete(&client, params, |_| {
            panic!("a refusal asks no confirmation")
        })
        .await;
        assert!(refused.expect_err("refused").to_string().contains(WHY));
        drop(client);
        let calls = forged.calls().await;
        let names: Vec<_> = calls.iter().map(|call| call.method.as_str()).collect();
        assert_eq!(names, [method::HELLO, method::BOT_DELETION]);
    }

    #[test]
    fn the_question_says_what_goes_and_what_goes_on_without_it() {
        assert_eq!(
            question(&reviewer()),
            "This can't be undone. Its 12 memories go, and Pixelbots’ older backups of this factory \
             with them; a new one is made without them. Its folder, bots/reviewer, goes; what was \
             committed of it stays in Git's history, and changes in it that aren't committed are \
             lost. Its 3 open cards stay, with no bot on them. The projects forge, web and birddog \
             go on without it. What it said and did stays.\nDelete reviewer?"
        );
        let bare = BotDeletion {
            committed: false,
            memories: 0,
            backups: false,
            cards: 0,
            projects: Vec::new(),
            ..reviewer()
        };
        assert_eq!(
            question(&bare),
            "This can't be undone. Its folder, bots/reviewer, goes. What it said and did \
             stays.\nDelete reviewer?"
        );
        let one = BotDeletion {
            uncommitted: false,
            memories: 1,
            cards: 1,
            projects: vec!["web\u{1b}[2J".into()],
            ..reviewer()
        };
        assert_eq!(
            question(&one),
            "This can't be undone. Its memory goes, and Pixelbots’ older backups of this factory \
             with it; a new one is made without it. Its folder, bots/reviewer, goes; what was \
             committed of it stays in Git's history. Its open card stays, with no bot on it. The \
             project web goes on without it. What it said and did stays.\nDelete reviewer?"
        );
    }
}
