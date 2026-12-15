//! `forge approval <list|show|resolve>`: what waits on you, from a script.
//! People answer in the TUI, where the ask appears in place.

use clap::{Subcommand, ValueEnum};
use forge::Client;
use forge::text::{clean, trust_words};
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalParams, ApprovalResolveParams, GrantScope, method,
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
    client: &Client,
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
            let a: ApprovalInfo = client
                .call(
                    method::APPROVAL_RESOLVE,
                    ApprovalResolveParams {
                        factory,
                        id,
                        answer: answer.into(),
                        command,
                    },
                )
                .await?;
            println!("approval {} is {}", a.id, a.status);
        }
    }
    Ok(())
}

/// One line per approval: id, status, who asks, what. Bot-written text is
/// cleaned of terminal escapes (spec §16.8).
pub fn line(a: &ApprovalInfo) -> String {
    let budget = a.budget.as_ref().map(|b| format!("reached {}", b.reached));
    let trust = a.trust.as_ref().map(|t| trust_words(t).0);
    let what = a.permission.as_ref().map_or_else(
        || budget.or(trust).unwrap_or_else(|| a.kind.to_string()),
        |p| match (&p.command, &p.file_op, &p.path) {
            (Some(c), _, _) => format!("run `{c}`"),
            (None, Some(op), Some(path)) => format!("{op} `{path}`"),
            _ => p.tool.clone(),
        },
    );
    let run = a.run.map(|n| format!(" (run #{n})")).unwrap_or_default();
    clean(&format!(
        "{:>4}  {:<8}  {}{run}: {what}",
        a.id, a.status, a.requested_by
    ))
}

fn show(a: &ApprovalInfo) {
    println!("{}", line(a));
    if let Some(p) = &a.permission {
        if let Some(reason) = &p.reason {
            println!("  reason:  {}", clean(reason));
        }
        println!("  in:      {}", clean(&p.cwd));
        if !p.asking.is_empty() {
            println!("  asking:  {}", clean(&p.asking.join(" · ")));
        }
        match (&p.only_once, p.rules.is_empty()) {
            (Some(why), _) => println!("  answers: once · deny ({})", clean(why)),
            (None, true) => println!("  answers: once · deny (no rule can keep it)"),
            (None, false) => {
                println!("  keeps:   {}", clean(&p.rules.join(", ")));
                println!("  answers: once · run · mac · team · deny");
            }
        }
    }
    if let Some(b) = &a.budget {
        println!(
            "  answers: once (go on with {}) · deny (stop the run)",
            clean(&b.more)
        );
    }
    if let Some(t) = &a.trust {
        let (_, yes, no) = trust_words(t);
        println!("  answers: once ({yes}) · deny ({no})");
    }
    if let Some(answer) = a.answer {
        println!("  answered: {answer}");
    }
}
