//! `forge approval <list|show|resolve>`: what waits on you, from a script.
//! People answer in the TUI, where the ask appears in place.

use clap::{Subcommand, ValueEnum};
use forge::Client;
use forge::asks::{what, yes_no};
use forge::text::clean;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalParams, ApprovalResolveParams, Ask, AskTarget,
    GrantScope, Keep, RunDetail, RunParams, method,
};

#[derive(Subcommand)]
pub enum ApprovalCommand {
    /// List what waits on you (`--all` for answered ones too).
    List {
        #[arg(long)]
        all: bool,
    },
    /// Show one ask in full.
    Show { id: u64 },
    /// Answer an ask.
    Resolve {
        id: u64,
        answer: Answer,
        /// Run this command instead of the one asked; it's checked again.
        #[arg(long)]
        command: Option<String>,
    },
}

/// The five answers to a permission ask (spec §8.4). A budget ask takes
/// `once` (go on) or `deny` (stop the run), a trust ask `once` (apply the
/// change) or `deny` (keep the version in force).
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Answer {
    /// Allow this one call.
    Once,
    /// Allow it for the rest of this run.
    Run,
    /// Always allow it for this bot, on this Mac.
    Mac,
    /// Always allow it, shared with the team (a proposal to the bot's bot.toml).
    Team,
    /// Don't allow it.
    Deny,
}

impl From<Answer> for GrantScope {
    fn from(a: Answer) -> Self {
        match a {
            Answer::Once => Self::Once,
            Answer::Run => Self::Run,
            Answer::Mac => Self::Mac,
            Answer::Team => Self::Team,
            Answer::Deny => Self::Deny,
        }
    }
}

pub async fn approval(
    mut client: Client,
    factory: Option<String>,
    command: ApprovalCommand,
) -> anyhow::Result<()> {
    match command {
        ApprovalCommand::List { all } => {
            let found: Vec<ApprovalInfo> = client
                .call(
                    method::APPROVAL_LIST,
                    ApprovalListParams {
                        factory,
                        all,
                        limit: 100,
                    },
                )
                .await?;
            if found.is_empty() {
                println!("nothing waits on you");
            }
            for a in &found {
                println!("{}", line(a));
            }
        }
        ApprovalCommand::Show { id } => {
            let a: ApprovalInfo = client
                .call(method::APPROVAL_GET, ApprovalParams { factory, id })
                .await?;
            show(&a);
        }
        ApprovalCommand::Resolve {
            id,
            answer,
            command,
        } => {
            // Subscribed first, so nothing the run does in answer is missed.
            let mut notes = super::chat::subscribed(&mut client, factory.clone()).await?;
            let a: ApprovalInfo = client
                .call(
                    method::APPROVAL_RESOLVE,
                    ApprovalResolveParams {
                        factory: factory.clone(),
                        id,
                        answer: answer.into(),
                        command,
                    },
                )
                .await?;
            println!("approval {} is {}", a.id, a.status);
            // The run that waited goes on: print it, as `say` would have.
            if let Some(run) = a.run {
                let detail: RunDetail = client
                    .call(method::RUN_GET, RunParams { factory, run })
                    .await?;
                super::chat::follow(&mut notes, &detail.run.channel, detail.run.id).await?;
            }
        }
    }
    Ok(())
}

/// One line per approval: id, status, who asks, what. Bot-written text is
/// cleaned of terminal escapes (spec §16.8).
pub fn line(a: &ApprovalInfo) -> String {
    let run = a.run.map(|n| format!(" (run #{n})")).unwrap_or_default();
    format!(
        "{:>4}  {:<8}  {}{run}: {}",
        a.id,
        a.status,
        clean(&a.requested_by),
        what(a)
    )
}

fn show(a: &ApprovalInfo) {
    println!("{}", line(a));
    if let Ask::Permission(p) = &a.ask {
        if let Some(reason) = &p.reason {
            println!("  reason:  {}", clean(reason));
        }
        if let AskTarget::Command { asking, cwd, .. } = &p.target {
            println!("  in:      {}", clean(cwd));
            if !asking.is_empty() {
                println!("  asking:  {}", clean(&asking.join(" · ")));
            }
        }
        match &p.keep {
            Keep::Rules(rules) => {
                println!("  keeps:   {}", clean(&rules.join(", ")));
                println!("  answers: once · run · mac · team · deny");
            }
            Keep::OnlyOnce(why) => println!("  answers: once · deny ({})", clean(why)),
        }
    }
    if let Ask::Budget(b) = &a.ask {
        println!(
            "  answers: once (go on with {}) · deny (stop the run)",
            clean(&b.more)
        );
    } else if let Some((yes, no)) = yes_no(&a.ask) {
        println!("  answers: once ({yes}) · deny ({no})");
    }
    if let Some(answer) = a.answer {
        println!("  answered: {answer}");
    }
}
