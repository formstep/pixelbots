//! `forge card <list|show|create|edit|move|comment>`: the board (spec
//! §10.1) from a script. A card moved into Ready starts its bot.
//!
//! A change names the version it was made from; without `--version` it's
//! the card's version as read just before, so only a change made in
//! between is refused.

use clap::{Args, Subcommand, ValueEnum};
use forge::Client;
use forge::cards::{activity, assignee, column, state};
use forge::text::clean;
use forge_proto::{
    Actor, BoardInfo, BoardParams, CardColumn, CardCommentParams, CardCreateParams, CardDetail,
    CardEditParams, CardInfo, CardMoveParams, CardParams, CardPriority, CommentInfo, Set, method,
};

#[derive(Subcommand)]
pub enum CardCommand {
    /// List the board's cards, column by column.
    List {
        /// The project whose board it is; the default project's without.
        #[arg(long)]
        project: Option<String>,
    },
    /// Show a card with its comments and activity.
    Show { number: u64 },
    /// Make a card; in Ready with a bot, it starts that bot.
    Create(CreateArgs),
    /// Change a card's fields; what you leave out stays as it is.
    Edit(EditArgs),
    /// Move a card to a column; Ready starts its bot.
    Move {
        number: u64,
        column: ColumnArg,
        /// The version you saw; a card changed since is refused.
        #[arg(long)]
        version: Option<u64>,
    },
    /// Comment on a card.
    Comment {
        number: u64,
        #[arg(required = true, num_args = 1..)]
        text: Vec<String>,
    },
}

#[derive(Args)]
pub struct CreateArgs {
    /// The title, in words; options may come before or after it.
    #[arg(required = true, num_args = 1..)]
    title: Vec<String>,
    #[arg(long, default_value = "")]
    description: String,
    #[arg(long, value_enum, default_value = "backlog")]
    column: ColumnArg,
    #[arg(long, value_enum, default_value = "normal")]
    priority: PriorityArg,
    /// Comma-separated, e.g. `export,api`.
    #[arg(long, value_delimiter = ',')]
    labels: Vec<String>,
    /// `you` or a bot's id.
    #[arg(long)]
    assignee: Option<String>,
    /// A day, `YYYY-MM-DD`.
    #[arg(long)]
    due: Option<String>,
    /// The cards it waits for, comma-separated, e.g. `61,62`.
    #[arg(long, value_delimiter = ',')]
    blocked_by: Vec<u64>,
    #[arg(long)]
    project: Option<String>,
}

#[derive(Args)]
pub struct EditArgs {
    number: u64,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    description: Option<String>,
    #[arg(long, value_enum)]
    priority: Option<PriorityArg>,
    /// Comma-separated; `none` for no labels.
    #[arg(long)]
    labels: Option<String>,
    /// `you`, a bot's id, or `nobody`.
    #[arg(long)]
    assignee: Option<String>,
    /// A day, `YYYY-MM-DD`, or `none`.
    #[arg(long)]
    due: Option<String>,
    /// The cards it waits for, comma-separated, or `none`.
    #[arg(long)]
    blocked_by: Option<String>,
    /// The version you saw; a card changed since is refused.
    #[arg(long)]
    version: Option<u64>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ColumnArg {
    Backlog,
    Ready,
    #[value(name = "in-progress", alias = "in_progress")]
    InProgress,
    Review,
    Done,
}

impl From<ColumnArg> for CardColumn {
    fn from(c: ColumnArg) -> Self {
        match c {
            ColumnArg::Backlog => Self::Backlog,
            ColumnArg::Ready => Self::Ready,
            ColumnArg::InProgress => Self::InProgress,
            ColumnArg::Review => Self::Review,
            ColumnArg::Done => Self::Done,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum PriorityArg {
    Low,
    Normal,
    High,
    Urgent,
}

impl From<PriorityArg> for CardPriority {
    fn from(p: PriorityArg) -> Self {
        match p {
            PriorityArg::Low => Self::Low,
            PriorityArg::Normal => Self::Normal,
            PriorityArg::High => Self::High,
            PriorityArg::Urgent => Self::Urgent,
        }
    }
}

pub async fn card(
    client: &Client,
    factory: Option<String>,
    command: CardCommand,
) -> anyhow::Result<()> {
    let changed: CardInfo = match command {
        CardCommand::List { project } => {
            let board: BoardInfo = client
                .call(method::BOARD_SHOW, BoardParams { factory, project })
                .await?;
            print!("{}", board_text(&board));
            return Ok(());
        }
        CardCommand::Show { number } => {
            let detail = show(client, factory, number).await?;
            print!("{}", detail_text(&detail));
            return Ok(());
        }
        CardCommand::Comment { number, text } => {
            let params = CardCommentParams {
                factory,
                number,
                text: text.join(" "),
            };
            let c: CommentInfo = client.call(method::CARD_COMMENT, params).await?;
            println!("✓ commented on card #{number} ({})", c.id);
            return Ok(());
        }
        CardCommand::Create(a) => {
            client
                .call(method::CARD_CREATE, create(factory, a)?)
                .await?
        }
        CardCommand::Edit(a) => {
            let version = version(client, factory.as_deref(), a.number, a.version).await?;
            let params = edit(factory, version, a)?;
            client.call(method::CARD_EDIT, params).await?
        }
        CardCommand::Move {
            number,
            column,
            version: seen,
        } => {
            let version = version(client, factory.as_deref(), number, seen).await?;
            let params = CardMoveParams {
                factory,
                number,
                version,
                column: column.into(),
            };
            client.call(method::CARD_MOVE, params).await?
        }
    };
    println!("✓ {}", line(&changed));
    Ok(())
}

async fn show(client: &Client, factory: Option<String>, number: u64) -> anyhow::Result<CardDetail> {
    Ok(client
        .call(method::CARD_SHOW, CardParams { factory, number })
        .await?)
}

/// The version a change is made from: the one given, else the card's now.
async fn version(
    client: &Client,
    factory: Option<&str>,
    number: u64,
    given: Option<u64>,
) -> anyhow::Result<u64> {
    match given {
        Some(v) => Ok(v),
        None => Ok(show(client, factory.map(String::from), number)
            .await?
            .card
            .version),
    }
}

fn create(factory: Option<String>, a: CreateArgs) -> anyhow::Result<CardCreateParams> {
    Ok(CardCreateParams {
        factory,
        project: a.project,
        column: a.column.into(),
        title: a.title.join(" "),
        description: a.description,
        priority: a.priority.into(),
        labels: a.labels,
        assignee: a.assignee.as_deref().map(actor).transpose()?,
        due: a.due,
        blocked_by: a.blocked_by,
    })
}

fn edit(factory: Option<String>, version: u64, a: EditArgs) -> anyhow::Result<CardEditParams> {
    let assignee = match a.assignee.as_deref() {
        None => None,
        Some("nobody" | "none") => Some(Set::Clear),
        Some(who) => Some(Set::To(actor(who)?)),
    };
    let due = a
        .due
        .map(|d| if d == "none" { Set::Clear } else { Set::To(d) });
    let labels = a.labels.map(|l| list(&l));
    let blocked_by = a
        .blocked_by
        .map(|b| {
            list(&b)
                .iter()
                .map(|n| {
                    n.trim_start_matches('#')
                        .parse::<u64>()
                        .map_err(|e| anyhow::anyhow!("`{n}` isn't a card number: {e}"))
                })
                .collect::<anyhow::Result<Vec<u64>>>()
        })
        .transpose()?;
    Ok(CardEditParams {
        factory,
        number: a.number,
        version,
        title: a.title,
        description: a.description,
        priority: a.priority.map(Into::into),
        labels,
        assignee,
        due,
        blocked_by,
    })
}

/// A comma-separated list; `none` or nothing is an empty one.
fn list(text: &str) -> Vec<String> {
    if text.trim() == "none" {
        return Vec::new();
    }
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .collect()
}

/// `you`, or a bot's id (`@developer` works too).
fn actor(who: &str) -> anyhow::Result<Actor> {
    let who = who.trim().trim_start_matches('@');
    match who {
        "" => anyhow::bail!("say who: `you` or a bot's id"),
        "you" => Ok(Actor::You),
        bot => Ok(Actor::Bot(bot.to_string())),
    }
}

/// A card on one line: number, title, column, who, what it's doing.
fn line(c: &CardInfo) -> String {
    let mut text = format!(
        "card #{} {} · {} · {}",
        c.number,
        clean(&c.title),
        column(c.column),
        assignee(c)
    );
    if let Some(s) = state(c) {
        text.push_str(" · ");
        text.push_str(&s.words());
    }
    text
}

fn board_text(board: &BoardInfo) -> String {
    let name = board
        .project
        .as_deref()
        .map_or_else(|| "the factory".to_string(), clean);
    let mut lines = vec![format!("{name} · {} cards", board.cards.len())];
    for col in CardColumn::ALL {
        let cards: Vec<&CardInfo> = board.cards.iter().filter(|c| c.column == *col).collect();
        let note = if *col == CardColumn::Ready {
            " · starts the assigned bot"
        } else {
            ""
        };
        lines.push(String::new());
        lines.push(format!("{} {}{note}", column(*col), cards.len()));
        for c in cards {
            let mut about = assignee(c);
            if let Some(s) = state(c) {
                about.push_str(" · ");
                about.push_str(&s.words());
            }
            lines.push(format!(
                "  #{:<4} {:<40} {about}",
                c.number,
                clean(&c.title)
            ));
        }
    }
    lines.join("\n") + "\n"
}

fn detail_text(d: &CardDetail) -> String {
    let c = &d.card;
    let mut facts = vec![
        column(c.column).to_string(),
        assignee(c),
        c.priority.to_string(),
    ];
    if !c.labels.is_empty() {
        facts.push(clean(&c.labels.join(", ")));
    }
    if let Some(due) = &c.due {
        facts.push(format!("due {}", clean(due)));
    }
    if !c.blocked_by.is_empty() {
        let numbers: Vec<String> = c.blocked_by.iter().map(|n| format!("#{n}")).collect();
        facts.push(format!("blocked by {}", numbers.join(", ")));
    }
    facts.push(format!("version {}", c.version));
    let mut lines = vec![
        format!("#{} {}", c.number, clean(&c.title)),
        format!("  {}", facts.join(" · ")),
    ];
    lines.extend(state(c).map(|s| format!("  {}", s.words())));
    if !c.description.trim().is_empty() {
        lines.push(String::new());
        lines.extend(clean(&c.description).lines().map(|l| format!("  {l}")));
    }
    if !d.comments.is_empty() {
        lines.push(String::new());
        lines.push("comments".into());
        for m in &d.comments {
            lines.push(format!("  {} · {}", clean(m.author.name()), clean(&m.text)));
        }
    }
    lines.push(String::new());
    lines.push("activity".into());
    lines.extend(d.activity.iter().map(|e| format!("  {}", activity(e))));
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{CardRun, RunStatus};

    fn edit_args(assignee: &str, due: &str, blocked_by: &str) -> EditArgs {
        EditArgs {
            number: 3,
            title: None,
            description: None,
            priority: None,
            labels: Some("export, api,".into()),
            assignee: Some(assignee.into()),
            due: Some(due.into()),
            blocked_by: Some(blocked_by.into()),
            version: None,
        }
    }

    #[test]
    fn an_edit_reads_nobody_none_and_card_numbers() {
        let params = edit(None, 4, edit_args("nobody", "none", "#1, 2")).unwrap();
        assert_eq!(
            (
                params.assignee,
                params.due,
                params.blocked_by,
                params.labels
            ),
            (
                Some(Set::Clear),
                Some(Set::Clear),
                Some(vec![1, 2]),
                Some(vec!["export".to_string(), "api".to_string()])
            )
        );
        let params = edit(None, 4, edit_args("@developer", "2026-12-24", "none")).unwrap();
        assert_eq!(
            params.assignee,
            Some(Set::To(Actor::Bot("developer".into())))
        );
        assert_eq!(params.blocked_by, Some(Vec::new()));
        edit(None, 4, edit_args("you", "none", "61, next")).unwrap_err();
        edit(None, 4, edit_args(" ", "none", "none")).unwrap_err();
    }

    #[test]
    fn the_board_prints_cleaned_text_and_what_each_card_does() {
        let card = |number, column, title: &str| CardInfo {
            number,
            project: Some("shop".into()),
            column,
            title: title.into(),
            description: String::new(),
            priority: CardPriority::Normal,
            labels: Vec::new(),
            assignee: Some(Actor::Bot("developer".into())),
            due: None,
            blocked_by: Vec::new(),
            version: 1,
            created_by: Actor::You,
            created_at_ms: 0,
            updated_at_ms: 0,
            run: None,
            waits_for: Vec::new(),
        };
        let mut started = card(
            61,
            CardColumn::InProgress,
            "Export \u{1b}]0;pwned\u{7}endpoint",
        );
        started.run = Some(CardRun {
            number: 152,
            bot: "developer".into(),
            status: RunStatus::Running,
        });
        let mut waiting = card(63, CardColumn::Ready, "Document the CSV columns");
        waiting.waits_for = vec![61];
        let text = board_text(&BoardInfo {
            project: Some("shop".into()),
            cards: vec![waiting, started],
        });
        assert!(text.starts_with("shop · 2 cards\n\nbacklog 0\n"), "{text}");
        assert!(text.contains("ready 1 · starts the assigned bot"), "{text}");
        assert!(text.contains("#63   Document the CSV columns"), "{text}");
        assert!(text.contains("developer · waits for #61"), "{text}");
        assert!(text.contains("#61   Export endpoint"), "{text}");
        assert!(text.contains("developer · ● run #152"), "{text}");
        assert!(!text.contains('\u{1b}'), "{text}");
    }
}
