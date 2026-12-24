//! `forge card <list|show|create|edit|move|comment|search|boards>`: the
//! board (spec §10.1) from a script. A card moved into Ready starts its bot.
//!
//! A change names the version it was made from; without `--version` it's
//! the card's version as read just before, so only a change made in
//! between is refused.

use clap::{Args, Subcommand, ValueEnum};
use forge::Client;
use forge::cards::{activity, assignee, column, list, numbers, replaced, starts, state};
use forge::text::clean;
use forge_proto::{
    Actor, BoardInfo, BoardParams, BoardSummary, CardCommentParams, CardCreateParams, CardDetail,
    CardEditParams, CardInfo, CardMoveParams, CardParams, CardPriority, CardSearchParams,
    ColumnCount, CommentResult, FactoryParams, Set, method,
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
        /// `backlog`, `ready`, `in-progress`, `review`, `done`, or the id of
        /// a column the board names itself (`forge card list` shows them).
        column: String,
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
    /// Find cards by what they say: title, description, labels or comments.
    ///
    /// Every board, or one project's; newest first, at most 50.
    Search {
        /// What to look for, in words; capitals don't matter.
        #[arg(required = true, num_args = 1..)]
        text: Vec<String>,
        /// Look only on this project's board; every board without.
        #[arg(long)]
        project: Option<String>,
    },
    /// List the boards, with how many cards each has in each column.
    Boards,
}

#[derive(Args)]
pub struct CreateArgs {
    /// The title, in words; options may come before or after it.
    #[arg(required = true, num_args = 1..)]
    title: Vec<String>,
    #[arg(long, default_value = "")]
    description: String,
    /// The column's id, as for `forge card move`; the backlog without.
    #[arg(long)]
    column: Option<String>,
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
    /// The workflow it starts in Ready, or `none` for the factory's.
    #[arg(long)]
    workflow: Option<String>,
    /// The version you saw; a card changed since is refused.
    #[arg(long)]
    version: Option<u64>,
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
            let done: CommentResult = client.call(method::CARD_COMMENT, params).await?;
            print!("{}", commented_text(number, &done));
            return Ok(());
        }
        CardCommand::Search { text, project } => {
            let params = CardSearchParams {
                factory,
                text: text.join(" "),
                project,
            };
            let found: Vec<CardInfo> = client.call(method::CARD_SEARCH, params).await?;
            print!("{}", found_text(&found));
            return Ok(());
        }
        CardCommand::Boards => {
            let boards: Vec<BoardSummary> = client
                .call(method::BOARD_LIST, FactoryParams { factory })
                .await?;
            print!("{}", boards_text(&boards));
            return Ok(());
        }
        CardCommand::Create(a) => {
            client
                .call(
                    method::CARD_CREATE,
                    create(factory, a, client.daemon.protocol)?,
                )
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
                column: column_in(client.daemon.protocol, column),
            };
            client.call(method::CARD_MOVE, params).await?
        }
    };
    println!("✓ {}", line(&changed));
    Ok(())
}

pub async fn show(
    client: &Client,
    factory: Option<String>,
    number: u64,
) -> anyhow::Result<CardDetail> {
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

/// `column` as a forged of `protocol` takes it: one from before boards named
/// their own columns knows `in-progress` by its word only.
fn column_in(protocol: u32, column: String) -> String {
    if protocol < 20 && column == "in-progress" {
        return "in_progress".into();
    }
    column
}

fn create(
    factory: Option<String>,
    a: CreateArgs,
    protocol: u32,
) -> anyhow::Result<CardCreateParams> {
    Ok(CardCreateParams {
        factory,
        project: a.project,
        column: a.column.map(|column| column_in(protocol, column)),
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
        .map(|b| numbers(&b).map_err(anyhow::Error::msg))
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
        workflow: a
            .workflow
            .map(|w| if w == "none" { Set::Clear } else { Set::To(w) }),
    })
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
    format!(
        "card #{} {} · {} · {}",
        c.number,
        clean(&c.title),
        column(&c.place().column),
        about(c)
    )
}

/// A board as it's named: its project, or the factory's own.
fn board_name(project: Option<&str>) -> String {
    project.map_or_else(|| "the factory".to_string(), clean)
}

/// Who a card is for and what it's doing: `developer · ● run #152`.
fn about(c: &CardInfo) -> String {
    let mut about = assignee(c);
    if let Some(s) = state(c) {
        about.push_str(" · ");
        about.push_str(&s.words());
    }
    about
}

/// The columns a title takes in a list, cut or filled.
const TITLE: usize = 40;

/// A card as one row of a list: its number and title, then `rest`, at the
/// same column whatever the title.
fn row(c: &CardInfo, rest: &str) -> String {
    let title = forge::columns::fitted(&clean(&c.title), TITLE);
    format!("  #{:<4} {title} {rest}", c.number)
}

/// `1 card`, `17 cards`.
fn counted(cards: u64) -> String {
    let what = if cards == 1 { "card" } else { "cards" };
    format!("{cards} {what}")
}

fn board_text(board: &BoardInfo) -> String {
    let name = board_name(board.project.as_deref());
    let mut lines = vec![format!(
        "{name} · {}",
        counted(u64::try_from(board.cards.len()).unwrap_or(u64::MAX))
    )];
    for col in &board.columns {
        let id = &col.column.id;
        let cards: Vec<&CardInfo> = board.cards.iter().filter(|c| c.column_id() == id).collect();
        let mut head = vec![format!("{} {}", column(&col.column), cards.len())];
        if col.column != col.column.acts_as.into() {
            // What `card move` takes for it.
            head.push(clean(id));
        }
        head.extend(starts(col));
        lines.push(String::new());
        lines.push(head.join(" · "));
        lines.extend(cards.into_iter().map(|c| row(c, &about(c))));
    }
    lines.join("\n") + "\n"
}

/// A comment made: on which card, the runs its `@bot`s started, each in
/// its bot's chat, and the mentions that asked nobody.
fn commented_text(number: u64, done: &CommentResult) -> String {
    let mut lines = vec![format!(
        "✓ commented on card #{number} ({})",
        done.comment.id
    )];
    for r in &done.runs {
        lines.push(format!(
            "  started {} as run #{}, in its chat",
            clean(&r.bot),
            r.number
        ));
    }
    if !done.unknown_mentions.is_empty() {
        let names: Vec<String> = done
            .unknown_mentions
            .iter()
            .map(|m| format!("@{}", clean(m)))
            .collect();
        lines.push(format!(
            "  asked nobody for {} (a comment asks bots by name; @all needs a channel)",
            names.join(", ")
        ));
    }
    lines.join("\n") + "\n"
}

/// The cards a search found, one row each with its board and column.
fn found_text(found: &[CardInfo]) -> String {
    if found.is_empty() {
        return "no card matches\n".into();
    }
    let rows = found.iter().map(|c| {
        let board = board_name(c.project.as_deref());
        let column = column(&c.place().column);
        row(c, &format!("{board} · {column} · {}", about(c)))
    });
    rows.collect::<Vec<_>>().join("\n") + "\n"
}

/// Each board on a line, with how many cards it has in each column.
fn boards_text(boards: &[BoardSummary]) -> String {
    let lines = boards.iter().map(|b| {
        let mut facts = vec![counted(b.total())];
        let count = |c: &ColumnCount| format!("{} {}", column(&c.column), c.cards);
        facts.extend(b.cards.iter().map(count));
        if !b.linked {
            facts.push("not linked on this Mac".into());
        }
        let name = board_name(b.project.as_deref());
        format!("{name:<20} {}", facts.join(" · "))
    });
    lines.collect::<Vec<_>>().join("\n") + "\n"
}

fn detail_text(d: &CardDetail) -> String {
    let c = &d.card;
    let mut facts = vec![
        column(&c.place().column),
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
    for e in &d.activity {
        lines.push(format!("  {}", activity(e, &d.columns)));
        for (field, was) in replaced(e) {
            // The edge keeps it from passing for a line of Forge's.
            lines.push(format!("    its {field} was"));
            lines.extend(was.lines().map(|l| format!("    │ {l}")));
        }
    }
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_proto::{BoardColumn, CardColumn, CardRun, ColumnInfo, RunStatus, Starts};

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
            workflow: None,
            version: None,
        }
    }

    #[test]
    fn in_progress_with_a_dash_reaches_an_older_forged_as_its_word() {
        let sent = |protocol, column: &str| column_in(protocol, column.into());
        assert_eq!(sent(19, "in-progress"), "in_progress");
        // A board may have a column with that id.
        assert_eq!(sent(20, "in-progress"), "in-progress");
        assert_eq!(sent(17, "review"), "review");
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

    /// A card on shop's board, for the developer.
    fn card(number: u64, column: CardColumn, title: &str) -> CardInfo {
        CardInfo {
            number,
            project: Some("shop".into()),
            column,
            place: None,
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
            workflow: None,
            workflow_run: None,
        }
    }

    #[test]
    fn the_board_prints_cleaned_text_and_what_each_card_does() {
        let mut started = card(
            61,
            CardColumn::InProgress,
            "Export \u{1b}]0;pwned\u{7}endpoint",
        );
        started.run = Some(CardRun {
            number: 152,
            bot: "developer".into(),
            status: RunStatus::Running,
            wait_reason: None,
        });
        let mut waiting = card(63, CardColumn::Ready, "Document the CSV columns");
        waiting.waits_for = vec![61];
        let text = board_text(&BoardInfo {
            project: Some("shop".into()),
            columns: CardColumn::ALL.iter().map(|c| (*c).into()).collect(),
            cards: vec![waiting, started],
        });
        assert!(text.starts_with("shop · 2 cards\n\nbacklog 0\n"), "{text}");
        assert!(text.contains("ready 1 · starts a card's bot\n"), "{text}");
        assert!(text.contains("#63   Document the CSV columns"), "{text}");
        assert!(text.contains("developer · waits for #61"), "{text}");
        assert!(text.contains("#61   Export endpoint"), "{text}");
        assert!(text.contains("developer · ● run #152"), "{text}");
        assert!(!text.contains('\u{1b}'), "{text}");
    }

    /// A board's own columns as it names them, with the id `card move`
    /// takes, and a card in one that a routine starts isn't told to
    /// have a bot.
    #[test]
    fn a_board_prints_its_own_columns() {
        let draft = BoardColumn {
            column: ColumnInfo {
                id: "draft-it".into(),
                name: "Draft it".into(),
                acts_as: CardColumn::Ready,
            },
            starts: vec![
                Starts::Bot("writer".into()),
                Starts::Workflow("feature".into()),
            ],
        };
        let mut nobodys = card(61, CardColumn::Ready, "Ask Ada");
        nobodys.place = Some(draft.clone());
        nobodys.assignee = None;
        let text = board_text(&BoardInfo {
            project: Some("shop".into()),
            columns: vec![CardColumn::Backlog.into(), draft],
            cards: vec![nobodys.clone()],
        });
        assert!(text.starts_with("shop · 1 card\n"), "{text}");
        let head = "backlog 0\n\nDraft it 1 · draft-it · starts writer, workflow feature\n";
        assert!(text.contains(head), "{text}");
        assert!(text.ends_with(" unassigned\n"), "{text}");
        assert_eq!(line(&nobodys), "card #61 Ask Ada · Draft it · unassigned");
    }

    #[test]
    fn a_search_prints_each_card_with_its_board_and_column() {
        let mut ours = card(64, CardColumn::Review, "Export \u{1b}[2Jbutton");
        ours.project = None;
        ours.assignee = None;
        let mut theirs = card(61, CardColumn::InProgress, "Export endpoint");
        theirs.run = Some(CardRun {
            number: 152,
            bot: "developer".into(),
            status: RunStatus::Running,
            wait_reason: None,
        });
        let text = found_text(&[ours, theirs]);
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(rows.len(), 2, "{text}");
        assert!(rows[0].starts_with("  #64   Export button"), "{text}");
        assert!(
            rows[0].ends_with("the factory · review · unassigned"),
            "{text}"
        );
        assert!(rows[1].starts_with("  #61   Export endpoint"), "{text}");
        assert!(
            rows[1].ends_with("shop · in progress · developer · ● run #152"),
            "{text}"
        );
        assert!(!text.contains('\u{1b}'), "{text}");
        assert_eq!(found_text(&[]), "no card matches\n");
        // A long or wide title is cut, so every row's rest starts in one
        // column (dogfooding).
        let long = card(65, CardColumn::Review, &"a long title ".repeat(5));
        let wide = card(66, CardColumn::Review, "日本語のタイトル");
        let text = found_text(&[long, wide]);
        let rests: Vec<usize> = text
            .lines()
            .map(|row| forge::columns::wide(&row[..row.find(" shop · ").unwrap()]))
            .collect();
        assert_eq!(rests, [2 + 5 + 1 + TITLE; 2], "{text}");
        assert!(
            text.contains("a long title a long title a long title…  shop"),
            "{text}"
        );
    }

    #[test]
    fn the_boards_print_their_counts_and_which_project_isnt_linked() {
        let board = |project: Option<&str>, linked, ready, done| BoardSummary {
            project: project.map(String::from),
            linked,
            cards: [0, ready, 0, 0, done]
                .into_iter()
                .zip(CardColumn::ALL)
                .map(|(cards, column)| ColumnCount {
                    column: (*column).into(),
                    cards,
                })
                .collect(),
            numbers: Vec::new(),
        };
        let text = boards_text(&[
            board(None, true, 0, 0),
            board(Some("shop"), true, 2, 1),
            board(Some("old\u{1b}[2Japp"), false, 0, 0),
        ]);
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(
            rows[0],
            "the factory          0 cards · backlog 0 · ready 0 · in progress 0 · review 0 · done 0"
        );
        assert_eq!(
            rows[1],
            "shop                 3 cards · backlog 0 · ready 2 · in progress 0 · review 0 · done 1"
        );
        assert!(rows[2].starts_with("oldapp "), "{text}");
        assert!(
            rows[2].ends_with("done 0 · not linked on this Mac"),
            "{text}"
        );
        assert_eq!(rows.len(), 3, "{text}");
    }
}
