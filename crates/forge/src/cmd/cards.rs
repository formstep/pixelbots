//! `forge card <list|show|folder|create|edit|move|not-done|take-back|search|boards>`:
//! the board (spec §10.1) from a script. A card moved into Ready starts its
//! bot; `forge say --card 80` writes on one.
//!
//! A change names the version it was made from; without `--version` it's
//! the card's version as read just before, so only a change made in
//! between is refused.

mod done;

use clap::{Args, Subcommand, ValueEnum};
use forge::Client;
use forge::arrivals;
use forge::cards::{
    State, activity, assignee, column, list, numbers, off, replaced, says_something, starts, state,
};
use forge::text::{clean, one_line};
use forge::works;
use forge_proto::{
    Actor, BoardInfo, BoardParams, BoardSummary, CardCreateParams, CardDetail, CardEditParams,
    CardInfo, CardMoveParams, CardParams, CardPriority, CardSearchParams, CardWorks, ColumnCount,
    FactoryParams, HistoryParams, MessageInfo, Set, method,
};

#[derive(Subcommand)]
pub enum CardCommand {
    /// List the board's cards, column by column.
    List {
        /// The project whose board it is; the main project's without.
        #[arg(long)]
        project: Option<String>,
    },
    /// Show a card with what's written on it and its activity.
    Show { number: u64 },
    /// Print the folder of a card's own copy of the repository, and nothing
    /// else: `cd "$(forge card folder 80)"` goes there.
    Folder { number: u64 },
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
    /// Say what's missing on a card Forge asks about (`#80 is finished:
    /// done?`): it's written on the card, and its bot works on.
    ///
    /// If it is done, `forge approval resolve <id> once` says so.
    NotDone {
        number: u64,
        /// What's missing, in words.
        #[arg(required = true, num_args = 1..)]
        words: Vec<String>,
    },
    /// Take back your yes to a card whose work comes into your branch, or
    /// waits its turn to: Forge asks you again whether it's done.
    TakeBack { number: u64 },
    /// Find cards by what they say: title, description, labels, or what you
    /// and bots wrote on them.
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
            let detail = show(client, factory.clone(), number).await?;
            let written = written(client, factory, number).await?;
            print!("{}", detail_text(&detail, &written));
            return Ok(());
        }
        CardCommand::Folder { number } => {
            let detail = show(client, factory, number).await?;
            let folder = works::folder(number, detail.works.as_ref());
            println!("{}", folder.map_err(anyhow::Error::msg)?);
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
        CardCommand::NotDone { number, words } => {
            println!(
                "✓ {}",
                done::not_done(client, factory, number, &words.join(" ")).await?
            );
            return Ok(());
        }
        CardCommand::TakeBack { number } => {
            let params = CardParams { factory, number };
            client.call(method::CARD_TAKE_BACK, params).await?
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
                column,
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

/// The most messages forged gives in one answer.
const PAGE: u32 = 500;

/// All that's written on card `number`, oldest first.
async fn written(
    client: &Client,
    factory: Option<String>,
    number: u64,
) -> anyhow::Result<Vec<MessageInfo>> {
    let mut all: Vec<MessageInfo> = Vec::new();
    loop {
        let params = HistoryParams {
            factory: factory.clone(),
            channel: format!("#{number}"),
            before: all.first().map(|m| m.seq),
            limit: PAGE,
        };
        let page: Vec<MessageInfo> = client.call(method::CHANNEL_HISTORY, params).await?;
        if page.is_empty() {
            return Ok(all);
        }
        all.splice(..0, page);
    }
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
        column: a.column,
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
    let name = clean(&board.project);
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
        head.extend(off(col));
        lines.push(String::new());
        lines.push(head.join(" · "));
        lines.extend(cards.into_iter().map(|c| row(c, &about(c))));
    }
    lines.join("\n") + "\n"
}

/// The cards a search found, one row each with its board and column.
fn found_text(found: &[CardInfo]) -> String {
    if found.is_empty() {
        return "no card matches\n".into();
    }
    let rows = found.iter().map(|c| {
        let board = clean(&c.project);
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
        format!("{:<20} {}", clean(&b.project), facts.join(" · "))
    });
    lines.collect::<Vec<_>>().join("\n") + "\n"
}

/// Where the card's work is, its copy's folder and your files that aren't
/// in it.
fn works_lines(d: &CardDetail) -> Vec<String> {
    let Some(works) = &d.works else {
        return Vec::new();
    };
    let facts = works::facts(&d.card, works);
    if facts.is_empty() {
        return Vec::new();
    }
    let mut lines = vec![format!("  work:    {}", facts.join(" · "))];
    if let CardWorks::Copy(copy) = works
        && let Some(folder) = &copy.folder
    {
        lines.push(format!("  folder:  {}", one_line(folder)));
        let mut names: Vec<String> = copy.left_out_names.iter().map(|n| one_line(n)).collect();
        let more = usize::try_from(copy.left_out).unwrap_or(usize::MAX);
        let more = more.saturating_sub(names.len());
        if more > 0 {
            names.push(format!("and {more} more"));
        }
        let mut label = "without:";
        for name in names {
            lines.push(format!("  {label:<8} {name}"));
            label = "";
        }
    }
    lines
}

fn detail_text(d: &CardDetail, written: &[MessageInfo]) -> String {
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
    // Of one that comes in, the next line says more.
    let state = state(c).filter(|s| !matches!(s, State::ComesIn { .. }));
    lines.extend(state.map(|s| format!("  {}", s.words())));
    if let Some(coming) = &c.coming {
        let (state, rest) = arrivals::coming(coming, clean);
        lines.push(format!("  {state}{rest}"));
        lines.push(format!("    {}", arrivals::untouched(coming)));
    }
    lines.extend(works_lines(d));
    if !c.description.trim().is_empty() {
        lines.push(String::new());
        lines.extend(clean(&c.description).lines().map(|l| format!("  {l}")));
    }
    if !written.is_empty() {
        lines.push(String::new());
        lines.push("comments".into());
        for m in written {
            lines.push(format!("  {} · {}", clean(&m.author), clean(&m.text)));
        }
    }
    lines.push(String::new());
    lines.push("activity".into());
    for e in d.activity.iter().filter(|e| says_something(e)) {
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
    use forge_proto::{BoardColumn, CardColumn, CardRun, ColumnInfo, RunStatus, Standing, Starts};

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
            project: "shop".into(),
            column,
            standing: None,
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
            coming: None,
            on_no_branch: None,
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
            standing: Standing::Working,
        });
        started.standing = Some(Standing::Working);
        let mut waiting = card(63, CardColumn::Ready, "Document the CSV columns");
        waiting.waits_for = vec![61];
        waiting.standing = Some(Standing::WaitsForCards);
        let text = board_text(&BoardInfo {
            project: "shop".into(),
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
            off: vec!["draft-posts".into()],
        };
        let mut nobodys = card(61, CardColumn::Ready, "Ask Ada");
        nobodys.place = Some(draft.clone());
        nobodys.assignee = None;
        let text = board_text(&BoardInfo {
            project: "shop".into(),
            columns: vec![CardColumn::Backlog.into(), draft],
            cards: vec![nobodys.clone()],
        });
        assert!(text.starts_with("shop · 1 card\n"), "{text}");
        let head = "backlog 0\n\nDraft it 1 · draft-it · starts writer, workflow feature \
                    · off: draft-posts\n";
        assert!(text.contains(head), "{text}");
        assert!(text.ends_with(" unassigned\n"), "{text}");
        assert_eq!(line(&nobodys), "card #61 Ask Ada · Draft it · unassigned");
    }

    #[test]
    fn a_card_is_shown_with_what_is_written_on_it_in_order() {
        let detail = CardDetail {
            columns: Vec::new(),
            card: card(61, CardColumn::Review, "Export endpoint"),
            description_by: Actor::You,
            tainted: false,
            activity: Vec::new(),
            works: None,
        };
        let said = |author: &str, text: &str| MessageInfo {
            author: author.into(),
            ..crate::replies::tests::reply("run-1", None, text)
        };
        let written = [
            said("you", "Add a header \u{1b}[2Jrow."),
            said("forge", "qa asks lead for work"),
        ];
        let text = detail_text(&detail, &written);
        let block = "\ncomments\n  you · Add a header row.\n  forge · qa asks lead for work\n\n";
        assert!(text.contains(block), "{text}");
        assert!(!detail_text(&detail, &[]).contains("comments"));
    }

    /// `card show` names the copy's folder and your files that aren't in
    /// it, as they're called and no more.
    #[test]
    fn a_card_is_shown_with_where_its_work_is() {
        let works = CardWorks::Copy(forge_proto::CardCopy {
            branch: "forge/card-80".into(),
            onto: "main".into(),
            folder: Some("/data/card-80".into()),
            changed: None,
            left_out: 5,
            left_out_names: vec!["src/a.rs".into(), "b\n  folder:  /etc".into()],
            not_committed: None,
            brings: Vec::new(),
            is_in: false,
            merged: None,
            by_pull_request: false,
        });
        let detail = CardDetail {
            columns: Vec::new(),
            card: card(80, CardColumn::InProgress, "Export"),
            description_by: Actor::You,
            tainted: false,
            activity: Vec::new(),
            works: Some(works),
        };
        assert_eq!(
            works_lines(&detail),
            [
                "  work:    forge/card-80 · what changed can't be read · without 5 files you changed",
                "  folder:  /data/card-80",
                "  without: src/a.rs",
                "           b␊  folder:  /etc",
                "           and 3 more",
            ]
        );
    }

    #[test]
    fn a_card_whose_work_comes_in_says_what_forge_does_with_it() {
        let mut coming = card(80, CardColumn::InProgress, "Export");
        coming.standing = Some(Standing::ComingIn);
        coming.coming = Some(forge_proto::CardComing {
            onto: "main".into(),
            folder: "/code/shop".into(),
            files: forge_proto::YourFiles::Along,
            now: forge_proto::ComingNow::Checking("cargo test".into()),
        });
        let event = |kind: &str| forge_proto::EventRecord {
            seq: 1,
            factory: "acme".into(),
            ts_ms: 0,
            kind: kind.into(),
            subject: "card:80".into(),
            data: serde_json::json!({ "number": 80, "by": "forge" }),
        };
        let detail = CardDetail {
            columns: Vec::new(),
            card: coming,
            description_by: Actor::You,
            tainted: false,
            activity: vec![event("card.held"), event("card.arrival")],
            works: None,
        };
        let text = detail_text(&detail, &[]);
        let block = "\n  ● comes in… · `cargo test` runs on it and main together\n    \
                     main and your files in /code/shop are as they were\n";
        assert_eq!(text.matches("comes in…").count(), 1, "{text}");
        assert!(text.contains(block), "{text}");
        let ends = "activity\n  it can't start: your checkout is on no branch\n";
        assert!(text.ends_with(ends), "{text}");
    }

    #[test]
    fn a_search_prints_each_card_with_its_board_and_column() {
        let mut ours = card(64, CardColumn::Review, "Export \u{1b}[2Jbutton");
        ours.project = "docs".into();
        ours.assignee = None;
        let mut theirs = card(61, CardColumn::InProgress, "Export endpoint");
        theirs.run = Some(CardRun {
            number: 152,
            bot: "developer".into(),
            status: RunStatus::Running,
            wait_reason: None,
            standing: Standing::Working,
        });
        theirs.standing = Some(Standing::Working);
        let text = found_text(&[ours, theirs]);
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(rows.len(), 2, "{text}");
        assert!(rows[0].starts_with("  #64   Export button"), "{text}");
        assert!(rows[0].ends_with("docs · review · unassigned"), "{text}");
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
    fn the_boards_print_their_counts() {
        let board = |project: &str, ready, done| BoardSummary {
            project: project.into(),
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
        let text = boards_text(&[board("shop", 2, 1), board("old\u{1b}[2Japp", 0, 0)]);
        let rows: Vec<&str> = text.lines().collect();
        assert_eq!(
            rows[0],
            "shop                 3 cards · backlog 0 · ready 2 · in progress 0 · review 0 · done 1"
        );
        assert!(rows[1].starts_with("oldapp "), "{text}");
        assert_eq!(rows.len(), 2, "{text}");
    }
}
