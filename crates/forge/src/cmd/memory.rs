//! `forge memory <list|search|add|edit|delete>`: a bot's memories, as its
//! Memory tab shows them (spec §5.3). A memory marked `!` was saved after
//! its run read untrusted content.

use clap::Subcommand;
use forge::Client;
use forge::text::clean;
use forge_proto::{
    MemoryCreateParams, MemoryInfo, MemoryList, MemoryListParams, MemoryParams, MemorySearchParams,
    MemoryUpdateParams, method,
};
use std::fmt::Write as _;

#[derive(Subcommand)]
pub enum MemoryCommand {
    /// A bot's memories, the last written first.
    List {
        bot: String,
        /// The least used first, to prune.
        #[arg(long)]
        least_used: bool,
        #[arg(long, default_value_t = 50)]
        limit: u32,
    },
    /// A bot's memories that share words with what you search for.
    Search {
        bot: String,
        #[arg(required = true, trailing_var_arg = true)]
        words: Vec<String>,
        /// Only those written in the last this many days.
        #[arg(long)]
        days: Option<u32>,
    },
    /// Write a memory for a bot.
    Add {
        bot: String,
        #[arg(required = true, trailing_var_arg = true)]
        text: Vec<String>,
        /// A word that helps find it; give it again for more.
        #[arg(long = "tag")]
        tags: Vec<String>,
    },
    /// Replace a memory's text with yours; its tags stay unless you give some.
    Edit {
        id: i64,
        #[arg(required = true, trailing_var_arg = true)]
        text: Vec<String>,
        #[arg(long = "tag")]
        tags: Vec<String>,
    },
    /// Delete a memory.
    Delete { id: i64 },
}

pub async fn memory(
    client: &Client,
    factory: Option<String>,
    command: MemoryCommand,
) -> anyhow::Result<()> {
    match command {
        MemoryCommand::List {
            bot,
            least_used,
            limit,
        } => {
            let found: MemoryList = client
                .call(
                    method::MEMORY_LIST,
                    MemoryListParams {
                        factory,
                        bot: bot.clone(),
                        least_used,
                        limit: Some(limit),
                    },
                )
                .await?;
            print!("{}", listed(&bot, &found));
        }
        MemoryCommand::Search { bot, words, days } => {
            let since_ms = days.map(|d| now_ms() - i64::from(d) * 86_400_000);
            let found: MemoryList = client
                .call(
                    method::MEMORY_SEARCH,
                    MemorySearchParams {
                        factory,
                        bot: bot.clone(),
                        query: words.join(" "),
                        since_ms,
                        limit: None,
                    },
                )
                .await?;
            print!("{}", listed(&bot, &found));
        }
        MemoryCommand::Add { bot, text, tags } => {
            let saved: MemoryInfo = client
                .call(
                    method::MEMORY_CREATE,
                    MemoryCreateParams {
                        factory,
                        bot,
                        text: text.join(" "),
                        tags,
                    },
                )
                .await?;
            print!("{}", shown(&saved));
        }
        MemoryCommand::Edit { id, text, tags } => {
            let edited: MemoryInfo = client
                .call(
                    method::MEMORY_UPDATE,
                    MemoryUpdateParams {
                        factory,
                        id,
                        text: text.join(" "),
                        tags: (!tags.is_empty()).then_some(tags),
                    },
                )
                .await?;
            print!("{}", shown(&edited));
        }
        MemoryCommand::Delete { id } => {
            let gone: MemoryInfo = client
                .call(method::MEMORY_DELETE, MemoryParams { factory, id })
                .await?;
            println!("deleted memory {} of {}", gone.id, clean(&gone.bot));
        }
    }
    Ok(())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The memories found, under how many the bot keeps.
fn listed(bot: &str, found: &MemoryList) -> String {
    let mut out = format!(
        "{} keeps {} of at most {} memories\n",
        clean(bot),
        found.count,
        found.max
    );
    if found.memories.is_empty() {
        out.push_str("none found\n");
    }
    for m in &found.memories {
        out.push_str(&shown(m));
    }
    out
}

/// A memory: a line saying where it came from, then its text, indented.
pub fn shown(m: &MemoryInfo) -> String {
    let mark = if m.tainted { "!" } else { " " };
    let mut about = match (m.run, m.by_you) {
        (Some(run), true) => format!("run #{run}, edited by you"),
        (Some(run), false) => format!("run #{run}"),
        (None, _) => "written by you".to_string(),
    };
    let _ = write!(about, " · used {}×", m.use_count);
    if !m.tags.is_empty() {
        let _ = write!(about, " · {}", m.tags.join(", "));
    }
    let mut out = clean(&format!("{:>5} {mark} {about}", m.id));
    out.push('\n');
    for line in m.text.lines() {
        out.push_str("        ");
        out.push_str(&clean(line));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(id: i64, run: Option<i64>, tainted: bool, by_you: bool) -> MemoryInfo {
        MemoryInfo {
            id,
            bot: "qa".into(),
            text: "Seed the db first.\nThen run the suite.".into(),
            tags: vec!["db".into()],
            run,
            tainted,
            by_you,
            created_at_ms: 0,
            updated_at_ms: 0,
            last_used_at_ms: None,
            use_count: 2,
        }
    }

    #[test]
    fn a_memory_says_where_it_came_from_and_marks_untrusted_ones() {
        let found = MemoryList {
            memories: vec![
                memory(3, Some(12), true, false),
                memory(4, Some(12), false, true),
                memory(5, None, false, true),
            ],
            count: 3,
            max: 500,
        };
        assert_eq!(
            listed("qa", &found),
            "qa keeps 3 of at most 500 memories\n\
             \x20   3 ! run #12 · used 2× · db\n\
             \x20       Seed the db first.\n\
             \x20       Then run the suite.\n\
             \x20   4   run #12, edited by you · used 2× · db\n\
             \x20       Seed the db first.\n\
             \x20       Then run the suite.\n\
             \x20   5   written by you · used 2× · db\n\
             \x20       Seed the db first.\n\
             \x20       Then run the suite.\n"
        );
        let none = MemoryList {
            memories: Vec::new(),
            count: 0,
            max: 500,
        };
        assert_eq!(
            listed("qa", &none),
            "qa keeps 0 of at most 500 memories\nnone found\n"
        );
    }
}
