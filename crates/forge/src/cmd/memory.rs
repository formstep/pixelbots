//! `forge memory <list|search>`: a bot's memories, as its Memory tab shows
//! them (spec §5.3), and nothing that changes one: tell the bot (ADR 67). A
//! memory marked `!` was saved after its run read untrusted content.

use clap::Subcommand;
use forge::Client;
use forge::memories::{learned, now, tags_and_use, went, went_when, whose};
use forge::text::clean;
use forge::when::now_ms;
use forge_proto::{MemoryInfo, MemoryList, MemoryListParams, MemorySearchParams, method};

#[derive(Subcommand)]
pub enum MemoryCommand {
    /// A bot's memories, the last written first.
    List {
        bot: String,
        /// Those that went in the last 30 days instead, the last gone first.
        #[arg(long)]
        gone: bool,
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
}

pub async fn memory(
    client: &Client,
    factory: Option<String>,
    command: MemoryCommand,
) -> anyhow::Result<()> {
    match command {
        MemoryCommand::List { bot, gone, limit } => {
            let params = MemoryListParams {
                factory,
                bot: bot.clone(),
                limit: Some(limit),
            };
            let found: MemoryList = client.call(method::MEMORY_LIST, params).await?;
            if gone {
                print!("{}", gone_lately(&bot, &found.gone, limit, now_ms()));
            } else {
                print!("{}", listed(&bot, &found, now_ms()));
            }
        }
        MemoryCommand::Search { bot, words, days } => {
            let since_ms = days.map(|d| now_ms() - i64::from(d) * 86_400_000);
            let params = MemorySearchParams {
                factory,
                bot: bot.clone(),
                query: words.join(" "),
                since_ms,
                limit: None,
            };
            let found: MemoryList = client.call(method::MEMORY_SEARCH, params).await?;
            print!("{}", listed(&bot, &found, now_ms()));
        }
    }
    Ok(())
}

/// The memories found, under how many the bot keeps.
fn listed(bot: &str, found: &MemoryList, now_ms: i64) -> String {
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
        out.push_str(&shown(m, now_ms));
    }
    out
}

/// At most `limit` of those that went, under how many there are.
fn gone_lately(bot: &str, gone: &[MemoryInfo], limit: u32, now_ms: i64) -> String {
    let mut out = format!(
        "{} of {}'s memories went in the last 30 days\n",
        gone.len(),
        clean(bot)
    );
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    for m in gone.iter().take(limit) {
        out.push_str(&shown(m, now_ms));
    }
    out
}

/// A memory: a line on whose it is, how it went and when it was used, then
/// its text and why its bot believes it, indented.
fn shown(m: &MemoryInfo, now_ms: i64) -> String {
    let mark = if m.tainted { "!" } else { " " };
    let gone = m.gone.as_ref();
    let mut about = vec![whose(&m.whose)];
    about.extend(gone.map(|gone| went_when(gone, now_ms)));
    about.extend(m.by_you.then(|| "yours".into()));
    about.push(tags_and_use(m, now_ms));
    let mut out = format!("{:>5} {mark} {}\n", m.id, about.join(" · "));
    let text = clean(&m.text);
    let why = [gone.and_then(now), gone.map(went), learned(m)];
    let lines = text.lines().map(String::from);
    for line in lines.chain(why.into_iter().flatten()) {
        out.push_str("        ");
        out.push_str(&line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{MemoryGone, MemoryWent, MemoryWhose};

    fn memory(id: i64, whose: MemoryWhose) -> MemoryInfo {
        MemoryInfo {
            id,
            bot: "qa".into(),
            text: "Seed the db first.\nThen run the suite.".into(),
            tags: vec!["db".into()],
            whose,
            why: Some("the suite failed".into()),
            place: Some("#84".into()),
            tainted: false,
            by_you: false,
            updated_at_ms: 0,
            last_used_at_ms: None,
            gone: None,
        }
    }

    fn list(memories: Vec<MemoryInfo>) -> MemoryList {
        MemoryList {
            count: u32::try_from(memories.len()).unwrap(),
            memories,
            gone: Vec::new(),
            max: 500,
        }
    }

    #[test]
    fn a_memory_says_whose_it_is_and_why_and_marks_untrusted_ones() {
        let marked = MemoryInfo {
            tainted: true,
            ..memory(3, MemoryWhose::Project("shop".into()))
        };
        let yours = MemoryInfo {
            by_you: true,
            why: None,
            place: None,
            ..memory(5, MemoryWhose::EveryProject)
        };
        assert_eq!(
            listed("qa", &list(vec![marked, yours]), 0),
            "qa keeps 2 of at most 500 memories\n\
             \x20   3 ! from shop · db · never used yet\n\
             \x20       Seed the db first.\n\
             \x20       Then run the suite.\n\
             \x20       learned on #84: the suite failed\n\
             \x20   5   for every project · yours · db · never used yet\n\
             \x20       Seed the db first.\n\
             \x20       Then run the suite.\n"
        );
        assert_eq!(
            listed("qa", &list(Vec::new()), 0),
            "qa keeps 0 of at most 500 memories\nnone found\n"
        );
    }

    #[test]
    fn those_that_went_say_how_and_what_stands_there_now() {
        let gone = |id| MemoryInfo {
            gone: Some(MemoryGone {
                at_ms: 0,
                how: MemoryWent::Replaced,
                why: Some("it seeds itself".into()),
                place: Some("shop".into()),
                now: Some("Run the suite.".into()),
            }),
            ..memory(id, MemoryWhose::NotKnown)
        };
        assert_eq!(
            gone_lately("qa", &[gone(7), gone(6)], 1, 0),
            "2 of qa's memories went in the last 30 days\n\
             \x20   7   project not known · replaced · today · db · never used yet\n\
             \x20       Seed the db first.\n\
             \x20       Then run the suite.\n\
             \x20       now: Run the suite.\n\
             \x20       replaced in shop's chat: it seeds itself\n\
             \x20       learned on #84: the suite failed\n"
        );
    }
}
