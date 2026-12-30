//! Moving and editing a card that's there (spec §8.1, §9.3, §10.1): what a
//! bot's `move_card` or `edit_card` would do, and doing it.
//!
//! [`would_move`] and [`would_edit`] read all of it from the store, changing
//! nothing: the card as it is, what changes, and the work a move would
//! start. The gate decides that, and asks you about it; [`apply`] is given
//! it worked out again in the write's transaction, and writes only if it's
//! the same still. So nothing you weren't shown is written, and no work
//! starts that wasn't decided as starting work.

use super::elsewhere::Reach;
use super::{
    Applied, AskedYou, BoardWrite, Would, board_name, on_board, refused, unfit, your_request,
};
use crate::board::Starter;
use forge_core::Slug;
use forge_core::approval::{AskedWrite, CardAsked, EditAsk, MoveAsk, StartAsk, Was};
use forge_core::board::columns::{BoardColumn, ColumnId, Columns, Spot};
use forge_core::board::request::Start;
use forge_core::board::{self, Change, Column, Priority, Who};
use forge_core::diff;
use forge_core::redact::Redactor;
use forge_store::cards::{self, By, Card, Edit, InRun, Set};
use forge_store::{Connection, StoreError, Tx, messages};
use serde::Deserialize;
use serde_json::{Value, json};

/// `move_card`: a card to another column of its board.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveArgs {
    pub card: u64,
    /// A column's id, as the model wrote it: which there are is the board's
    /// to say.
    pub column: String,
    #[serde(default)]
    pub reason: Option<String>,
}

impl MoveArgs {
    /// The column it names, before the board has said which that is: what
    /// can't be an id isn't repeated, since the model may have written
    /// anything there.
    pub fn named(&self) -> &str {
        let id = self.column.as_str();
        match Column::parse(id) {
            Some(word) => word.name(),
            None if ColumnId::new(id).is_ok() => id,
            None => "another column",
        }
    }
}

/// `edit_card`: the fields given, changed on a card.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditArgs {
    pub card: u64,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    #[serde(default)]
    pub priority: Option<Priority>,
    /// A bot's id, [`YOU`] or [`NOBODY`].
    #[serde(default)]
    pub assignee: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

/// The assignee that is the person, whatever a bot is called.
const YOU: &str = "you";
/// The assignee that is nobody, whatever a bot is called.
const NOBODY: &str = "none";

/// What the model is told about `move_card` on a board with `columns`, and
/// its arguments.
pub fn move_spec(columns: &Columns, reason: &Value) -> (String, Value) {
    let ids: Vec<&str> = columns.iter().map(|c| c.id.as_str()).collect();
    (
        format!(
            "Move a card of this run's board to another column, as you: card 12 is `#12`. A card \
             moved to Ready starts its bot on it, and one moved to Done starts the cards in Ready \
             that waited only for it: do either only when the person asked for it in this \
             conversation. Forge asks the person whether a card is done when its work ends.{}",
            own_columns(columns)
        ),
        json!({
            "type": "object",
            "properties": {
                "card": { "type": "integer", "minimum": 1, "description": "The card's number" },
                "column": { "type": "string", "enum": ids },
                "reason": reason
            },
            "required": ["card", "column"],
            "additionalProperties": false
        }),
    )
}

/// What a board that names its own columns calls them, and which of the
/// five each is to the tools; nothing for one that has the five.
fn own_columns(columns: &Columns) -> String {
    if columns == Columns::five() {
        return String::new();
    }
    let each: Vec<String> = columns
        .iter()
        .map(|c| format!("`{}` (\"{}\", which is {})", c.id, c.name, c.acts_as.name()))
        .collect();
    format!(" This board's columns are {}.", each.join(", "))
}

/// What the model is told about `edit_card`, and its arguments.
pub fn edit_spec(reason: &Value) -> (&'static str, Value) {
    (
        "Change a card of this run's board, as you: card 12 is `#12`. Only the fields you give \
         change, each to all of what you give. The title, description and assignee of a card in \
         Ready are the person's to change. A title or description you replace is kept in the \
         card's activity.",
        json!({
            "type": "object",
            "properties": {
                "card": { "type": "integer", "minimum": 1, "description": "The card's number" },
                "title": { "type": "string", "description": "One line, at most 200 characters" },
                "description": {
                    "type": "string",
                    "description": "The whole description, not only what's new in it"
                },
                "labels": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "All its labels; an empty list leaves none"
                },
                "priority": { "type": "string", "enum": ["low", "normal", "high", "urgent"] },
                "assignee": {
                    "type": "string",
                    "description": "Who it's for: a bot's id, `you` for the person, or `none` \
                                    for nobody"
                },
                "reason": reason
            },
            "required": ["card"],
            "additionalProperties": false
        }),
    )
}

/// What a change is checked against: who makes it, the board their run works
/// on, what's hidden from them, and what starts cards.
#[derive(Debug, Clone, Copy)]
pub struct Against<'a> {
    pub by: &'a Slug,
    pub board: &'a str,
    pub secrets: &'a Redactor,
    /// `None` when the call was thought to need none.
    pub starter: Option<&'a Starter>,
    /// Whose cards it reaches: a comment and a move to another project any
    /// card, where it's every board's; every other change `board`'s alone.
    pub reach: Reach,
}

impl<'a> Against<'a> {
    fn clear(&self, text: &str) -> String {
        self.secrets.redact(text).into_owned()
    }

    /// What starts cards, and knows the factory's bots and its boards'
    /// columns.
    pub(super) fn starter(&self) -> Result<&'a Starter, String> {
        self.starter
            .ok_or_else(|| "Forge can't start cards now. Nothing was written.".to_string())
    }
}

/// What moving a card as `a` asks would do now: to which card, and the work
/// it starts. The inner error is what the model is told.
pub fn would_move(
    conn: &Connection,
    a: &MoveArgs,
    to: &Against<'_>,
) -> Result<Result<Would, String>, StoreError> {
    let card = match on_board(conn, a.card, to.board)? {
        Ok(card) => card,
        Err(why) => return Ok(Err(why)),
    };
    let starter = match to.starter() {
        Ok(starter) => starter,
        Err(why) => return Ok(Err(why)),
    };
    let columns = starter.columns(to.board);
    let Some(column) = columns.get(&a.column) else {
        return Ok(Err(format!(
            "There's no column `{}` on {}: name one of {}. Nothing was written.",
            to.clear(&a.column),
            board_name(to.board),
            columns.ids()
        )));
    };
    let from = columns.shown(&card.spot());
    // A card whose own column is gone is shown in one that may act as
    // something else: then moving it there is a change.
    if from.id == column.id && card.column == column.acts_as {
        return Ok(Ok(Would::Nothing(format!(
            "Card #{} is in {} already; nothing was written.",
            card.number, column.name
        ))));
    }
    let starts = if column.acts_as == Column::Ready {
        into_ready(conn, &card, to)?.map_err(|why| (Start::Ready, why))
    } else {
        released(conn, &card, column, to)?.map_err(|why| (Start::Done, why))
    };
    let starts = match starts {
        Ok(starts) => starts,
        Err((start, why)) => return Ok(Ok(Would::Stuck(start, why))),
    };
    let by = Who::Bot(to.by.clone());
    let sets_off = starter.sets_off(conn, &card, column, by, &starts)?;
    // What it starts, by itself or by a routine, reads what's said on the
    // card too.
    let is_read = !sets_off.is_empty() || starts.iter().any(|start| start.card == card.number);
    let tainted = card.tainted
        || (is_read
            && messages::told_of_card(conn, card.number)?
                .iter()
                .any(|m| m.tainted));
    Ok(Ok(Would::Move(Box::new(MoveAsk {
        from: from.clone(),
        to: column.clone(),
        into: None,
        starts,
        sets_off,
        card: CardAsked {
            tainted,
            ..asked_of(card, to)
        },
    }))))
}

/// `card` as an ask to move it shows it.
pub(super) fn asked_of(card: Card, to: &Against<'_>) -> CardAsked {
    CardAsked {
        number: card.number,
        version: card.version,
        title: to.clear(&card.title),
        description: to.clear(&card.description),
        labels: card.labels.iter().map(|l| to.clear(l)).collect(),
        priority: card.priority,
        project: card.project,
        assignee: card.assignee,
        tainted: card.tainted,
    }
}

/// What a card moved into Ready starts, now or once the cards it waits for
/// are done: its bot's work, or nothing if it has no bot.
fn into_ready(
    conn: &Connection,
    card: &Card,
    to: &Against<'_>,
) -> Result<Result<Vec<StartAsk>, String>, StoreError> {
    let Some(bot) = card.assignee.as_ref().and_then(Who::bot) else {
        return Ok(Ok(Vec::new()));
    };
    // It would stay in Ready and not start (spec §10.1).
    if let Some(going) = cards::going(conn, card)? {
        return Ok(Err(format!(
            "Card #{} can't start again now: {going}. Nothing was written.",
            card.number
        )));
    }
    let after = cards::waiting_for(conn, card)?;
    Ok(start(card, bot, after, to).map(|start| vec![start]))
}

/// What moving `card` to `column` lets start: the cards in Ready that waited
/// only for it, if that finishes it.
fn released(
    conn: &Connection,
    card: &Card,
    column: &BoardColumn,
    to: &Against<'_>,
) -> Result<Result<Vec<StartAsk>, String>, StoreError> {
    let starting = cards::starting(conn, Some(card), &card.moved_to(column))?;
    let each = starting.iter();
    Ok(each
        .map(|(card, bot)| start(card, bot, Vec::new(), to))
        .collect())
}

/// What `card` starts for `bot` once the cards in `after` are done; or why
/// it can't, for the model.
fn start(card: &Card, bot: &Slug, after: Vec<i64>, to: &Against<'_>) -> Result<StartAsk, String> {
    let starts = to.starter()?.starts_card(card, bot).map_err(|why| {
        format!(
            "Card #{} can't start: {why}. Nothing was written.",
            card.number
        )
    })?;
    Ok(StartAsk {
        card: card.number,
        title: to.clear(&card.title),
        bot: bot.clone(),
        starts,
        after,
    })
}

/// What editing a card as `a` asks would change of it now. A field that
/// would stay as it is counts as not given. The inner error is what the
/// model is told.
pub fn would_edit(
    conn: &Connection,
    a: &EditArgs,
    to: &Against<'_>,
) -> Result<Result<Would, String>, StoreError> {
    Ok(on_board(conn, a.card, to.board)?.and_then(|card| edited(card, a, to)))
}

fn edited(card: Card, a: &EditArgs, to: &Against<'_>) -> Result<Would, String> {
    let title = a.title.as_deref().map(|t| board::title(&to.clear(t)));
    let title = title.transpose().map_err(unfit)?;
    let description = a.description.as_deref().map(|d| to.clear(d));
    if let Some(description) = &description {
        board::check_text("the description", description).map_err(unfit)?;
    }
    let labels = a.labels.iter().flatten().map(|l| to.clear(l)).collect();
    let labels = board::labels(labels).map_err(unfit)?;
    let labels = a.labels.is_some().then_some(labels);
    let assignee = a.assignee.as_deref().map(|named| assignee(named, to));
    let assignee = assignee.transpose()?;

    let ask = EditAsk {
        number: card.number,
        version: card.version,
        title: to.clear(&card.title),
        new_title: title.filter(|t| *t != card.title),
        description: description
            .filter(|d| *d != card.description)
            .map(|text| AskedWrite {
                new: card.description.is_empty(),
                change: diff::Change::between(&card.description, &text, to.secrets),
                text,
            }),
        labels: labels.filter(|l| *l != card.labels).map(|now| Was {
            was: card.labels.iter().map(|l| to.clear(l)).collect(),
            now,
        }),
        priority: a.priority.filter(|p| *p != card.priority).map(|now| Was {
            was: card.priority,
            now,
        }),
        assignee: assignee.filter(|w| *w != card.assignee).map(|now| Was {
            was: card.assignee,
            now,
        }),
        project: card.project,
    };
    if ask.fields().is_empty() {
        return Ok(Would::Nothing(format!(
            "That changes nothing of card #{}; nothing was written.",
            ask.number
        )));
    }
    // The store refuses it too; told here, before anything is asked.
    let change = Change::Edit {
        column: card.column,
        defines_work: ask.defines_work(),
    };
    match board::check_change(&Who::Bot(to.by.clone()), change) {
        Ok(()) => Ok(Would::Edit(Box::new(ask))),
        Err(_) => Err(format!(
            "Card #{} is in Ready, where it starts its bot as it is: only the person changes its \
             title, description or assignee there. Nothing was written.",
            ask.number
        )),
    }
}

/// Who a card would be for, as the bot names them: [`YOU`], [`NOBODY`] or a
/// bot of the factory.
fn assignee(named: &str, to: &Against<'_>) -> Result<Option<Who>, String> {
    let named = named.trim();
    match named {
        NOBODY => return Ok(None),
        YOU => return Ok(Some(Who::You)),
        _ => {}
    }
    match to.starter()?.bot(named) {
        Some(bot) => Ok(Some(Who::Bot(bot))),
        None => Err(format!(
            "`{}` isn't a bot of this factory: give a bot's id, `{YOU}` for the person or \
             `{NOBODY}` for nobody. Nothing was written.",
            to.clear(named)
        )),
    }
}

/// How a move would start work or say that a card is done, if it's one that
/// does: yours to make, but for your own request.
pub fn start_of(asked: &MoveAsk) -> Option<Start> {
    asked.is_yours().then_some(match asked.to.acts_as {
        Column::Ready => Start::Ready,
        Column::Backlog | Column::InProgress | Column::Review | Column::Done => Start::Done,
    })
}

/// Why a change isn't written, if what it would do `now` isn't what it was
/// decided, and shown to you, as doing.
pub fn drifted(shown: &Would, now: &Would) -> Option<String> {
    if shown == now {
        return None;
    }
    let (what, tool) = match (shown, now) {
        (Would::Move(was), _) if was.into.is_some() => {
            let moved = format!("Card #{} or where it goes", was.card.number);
            (moved, "move_card_to_project")
        }
        (Would::Move(was), Would::Move(is))
            if was.card == is.card && (&was.from, &was.to) != (&is.from, &is.to) =>
        {
            (
                format!("The columns of card #{}'s board", was.card.number),
                "move_card",
            )
        }
        (Would::Move(was), Would::Move(is)) if was.card == is.card => (
            format!("What moving card #{} starts", was.card.number),
            "move_card",
        ),
        (Would::Move(was), _) => (format!("Card #{}", was.card.number), "move_card"),
        (Would::Edit(was), _) => (format!("Card #{}", was.number), "edit_card"),
        _ => ("The card".to_string(), "the tool"),
    };
    Some(format!(
        "{what} changed while this waited, so it would do something else now than it was decided \
         on. Call {tool} again to do it as things are now. Nothing was written."
    ))
}

/// Write a move or an edit in the caller's transaction, if it does there
/// what was decided: `now` is what it would do, worked out in it.
pub(super) fn apply(
    tx: &mut Tx<'_>,
    w: &BoardWrite,
    now: Would,
    to: &Against<'_>,
) -> Result<Applied, StoreError> {
    let drifted = match &now {
        Would::Stuck(_, why) => Some(why.clone()),
        now => drifted(&w.would, now),
    };
    if let Some(why) = drifted {
        return Ok(Applied::told(why, false));
    }
    let by = InRun {
        bot: &w.by,
        run: &w.run_id,
        secrets: to.secrets,
    };
    match now {
        Would::Nothing(said) => Ok(Applied::told(said, true)),
        Would::Move(asked) => moved(tx, &asked, by, w.approval, to),
        Would::Edit(asked) => {
            let (n, version) = (asked.number, asked.version);
            let written = refused(cards::edit(tx, n, version, &edit_of(&asked), By::Bot(by)))?;
            Ok(match written {
                Ok(_) => Applied::told(edit_said(&asked), true),
                Err(why) => Applied::told(format!("Nothing was written: {why}."), false),
            })
        }
        Would::Write | Would::Carry | Would::Start(_) | Would::Stuck(..) => Ok(Applied::told(
            "That isn't a change to a card. Nothing was written.".into(),
            false,
        )),
    }
}

/// Move the card and start what that starts, or neither: into Ready or to
/// Done only if the run is your own request now, with your yes to this very
/// move, read from its `approval`, where it takes one (ADR 15, ADR 46).
fn moved(
    tx: &mut Tx<'_>,
    asked: &MoveAsk,
    by: InRun<'_>,
    approval: Option<i64>,
    to: &Against<'_>,
) -> Result<Applied, StoreError> {
    let (n, version) = (asked.card.number, asked.card.version);
    if let Some(into) = &asked.into {
        let there = Spot::from(&asked.to);
        let gone = cards::move_to_project(tx, (n, version), into, there.id(), By::Bot(by));
        return Ok(match refused(gone)? {
            Ok(_) => Applied::told(
                format!(
                    "Moved card #{n} to {}, in {}.",
                    board_name(into.as_str()),
                    asked.to.name
                ),
                true,
            ),
            Err(why) => Applied::told(format!("Nothing was written: {why}."), false),
        });
    }
    let Some(start) = start_of(asked) else {
        let moved = refused(cards::move_to(tx, n, version, &asked.to, By::Bot(by)))?;
        return Ok(match moved {
            Ok(_) => Applied::told(move_said(asked), true),
            Err(why) => Applied::told(format!("Nothing was written: {why}."), false),
        });
    };
    let asked_you = approval.map(|approval| AskedYou {
        approval,
        moving: asked,
    });
    let request = match your_request(tx.conn(), by.run, start, asked_you)? {
        Ok(request) => request,
        Err(not) => return Ok(Applied::told(not.told(), false)),
    };
    let starter = match to.starter() {
        Ok(starter) => starter,
        Err(why) => return Ok(Applied::told(why, false)),
    };
    let runs = tx.unless_refused(|tx| {
        let before = cards::get(tx.conn(), n)?;
        match refused(cards::move_as_you(tx, n, version, &asked.to, by, request))? {
            Ok(after) => refused(starter.after(tx, before.as_ref(), &after)),
            Err(why) => Ok(Err(why)),
        }
    })?;
    Ok(match runs {
        Ok(begun) => Applied {
            said: move_said(asked),
            ok: true,
            started: begun,
        },
        Err(why) => Applied::told(format!("Nothing was written: {why}."), false),
    })
}

/// What the model is told of a move: the columns and what started, never
/// what a card says, which someone else may have written.
fn move_said(asked: &MoveAsk) -> String {
    let moved = format!(
        "Moved card #{} from {} to {}",
        asked.card.number, asked.from.name, asked.to.name
    );
    if !asked.says_what_starts() {
        return format!("{moved}.");
    }
    let starts = asked.starts.iter();
    let mut each: Vec<String> = starts
        .map(|s| format!("card #{} starts {}{}", s.card, s.starts, s.once()))
        .collect();
    each.extend(
        asked
            .sets_off
            .iter()
            .map(|s| format!("the routine `{}` starts {}", s.routine, s.starts)),
    );
    if each.is_empty() {
        return format!("{moved}: no bot is assigned to it, so it starts nothing.");
    }
    format!("{moved}: {}.", each.join("; "))
}

/// What the model is told of an edit: which fields changed.
fn edit_said(asked: &EditAsk) -> String {
    let fields = asked.fields().join(", ");
    format!("Changed card #{}: its {fields}.", asked.number)
}

fn edit_of(asked: &EditAsk) -> Edit {
    Edit {
        title: asked.new_title.clone(),
        description: asked.description.as_ref().map(|d| d.text.clone()),
        priority: asked.priority.as_ref().map(|p| p.now),
        labels: asked.labels.as_ref().map(|l| l.now.clone()),
        assignee: asked.assignee.as_ref().map(|a| match &a.now {
            Some(who) => Set::To(who.clone()),
            None => Set::Clear,
        }),
        ..Edit::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::FactoryHost;
    use crate::testing::{FACTORY, forged_with_factory, new_run};
    use crate::tools::board::{self as tool, BoardCall};
    use forge_core::approval::{Ask, AskTarget, GrantScope, Keep, PermissionAsk, Resolution};
    use forge_core::authz::Authorization;
    use forge_core::chat::{Asked, Visibility};
    use forge_core::ids::UuidV7;
    use forge_store::approvals::{self, NewApproval};
    use forge_store::cards::NewCard;
    use forge_store::runs;
    use std::sync::Arc;

    fn slug(id: &str) -> Slug {
        Slug::new(id).expect("an id")
    }

    /// The run `r` lead works in, which a message you typed started, and
    /// the cards: #1 for developer in Backlog, and #2.
    fn yours(tx: &mut Tx<'_>) -> Result<(), StoreError> {
        messages::insert(
            tx,
            messages::NewMessage {
                id: "m",
                channel: "all",
                author: "you",
                author_kind: "you",
                trust: "you",
                text: "@lead start the export",
                run_id: None,
                reply: None,
                visibility: Visibility::All,
                approval: None,
            },
        )?;
        forge_store::snapshots::put(tx, "snap", "{}")?;
        runs::insert(
            tx,
            runs::NewRun {
                authorization: Authorization::YouConfirmed,
                started_by: runs::StartedBy::Message("m"),
                ..new_run("r", "lead", "all")
            },
        )?;
        for title in ["Export CSV", "Orders table"] {
            let developer = Who::Bot(slug("developer"));
            let new = NewCard {
                project: FACTORY,
                column: Column::Backlog,
                column_id: None,
                title,
                description: "",
                priority: Priority::Normal,
                labels: &[],
                assignee: (title == "Export CSV").then_some(&developer),
                due: None,
                blocked_by: &[],
                run: None,
            };
            cards::create(tx, &new, &Who::You)?;
        }
        Ok(())
    }

    /// What you said to the move before it's written.
    #[derive(Debug, Clone, Copy)]
    enum Said {
        /// It had no ask: a rule allows it.
        Unasked,
        Yes,
        No,
        NothingYet,
        /// Yes, to a move of the other card.
        YesToAnother,
        /// Yes, to the same move of another run.
        YesToAnotherRun,
    }

    impl Said {
        /// The ask of `would`, a move, with this answer.
        fn to(self, tx: &mut Tx<'_>, would: &Would) -> Result<Option<i64>, StoreError> {
            let (Would::Move(shown), false) = (would, matches!(self, Self::Unasked)) else {
                return Ok(None);
            };
            let mut shown = shown.clone();
            let mut run = "r";
            match self {
                Self::YesToAnother => shown.card.number = 2,
                Self::YesToAnotherRun => {
                    run = "other";
                    runs::insert(tx, new_run(run, "lead", "all"))?;
                }
                Self::Unasked | Self::Yes | Self::No | Self::NothingYet => {}
            }
            let ask = Ask::Permission(PermissionAsk {
                tool: "move_card".into(),
                target: AskTarget::Move(shown),
                reason: None,
                keep: Keep::OnlyOnce("it's tainted".into()),
            });
            let asked = approvals::ask(
                tx,
                NewApproval {
                    ask: &ask,
                    run_id: Some(run),
                    call_key: Some("r/1/1"),
                    requested_by: "lead",
                    channel: None,
                },
            )?;
            let answer = match self {
                Self::NothingYet => return Ok(Some(asked.id)),
                Self::No => GrantScope::Deny,
                _ => GrantScope::Once,
            };
            let resolution = Resolution {
                answer,
                command: None,
                rules: Vec::new(),
                words: None,
                said: None,
            };
            approvals::answer(tx, asked.id, &resolution, "you")?;
            Ok(Some(asked.id))
        }
    }

    /// What lead is told of `call`, decided as the store was, and written
    /// once `change` is made, with what starts cards if it's `there`, and
    /// what you `said` to its ask.
    async fn written_after(
        call: BoardCall,
        change: &'static str,
        there: bool,
        said: Said,
    ) -> (Applied, Arc<FactoryHost>, tempfile::TempDir) {
        let (home, daemon, host) = forged_with_factory().await;
        let starting = Starter::new(&daemon, &host, Redactor::default()).expect("a starter");
        let (applied, _) = host
            .store
            .write(1, move |tx| {
                yours(tx)?;
                let (by, secrets) = (slug("lead"), Redactor::default());
                let to = Against {
                    by: &by,
                    board: FACTORY,
                    secrets: &secrets,
                    starter: Some(&starting),
                    reach: Reach::OwnBoard,
                };
                let would = tool::would(tx.conn(), &call, &to)?.expect("it can be done");
                let approval = said.to(tx, &would)?;
                tx.conn().execute_batch(change)?;
                let w = BoardWrite {
                    call,
                    by: slug("lead"),
                    run_id: "r".into(),
                    board: FACTORY.into(),
                    asks: Asked::default(),
                    would,
                    approval,
                };
                tool::apply(tx, &UuidV7, &w, &secrets, there.then_some(&starting))
            })
            .await
            .expect("applied");
        (applied, host, home)
    }

    /// The run reads untrusted content meanwhile.
    const TAINTED: &str = "UPDATE runs SET tainted = 1 WHERE id = 'r'";

    fn moving(column: Column) -> BoardCall {
        BoardCall::Move(MoveArgs {
            card: 1,
            column: column.as_str().into(),
            reason: None,
        })
    }

    fn describing() -> BoardCall {
        BoardCall::Edit(EditArgs {
            card: 1,
            title: None,
            description: Some("GET /orders.csv".into()),
            labels: None,
            priority: None,
            assignee: None,
            reason: None,
        })
    }

    /// The gate decides a call again after your answer; what changes
    /// between that and the write is caught here, in the write's own
    /// transaction: nothing is written.
    #[tokio::test]
    async fn a_change_is_written_only_as_it_was_decided() {
        let drift = |what: &str, tool: &str| {
            format!(
                "{what} changed while this waited, so it would do something else now than it was \
                 decided on. Call {tool} again to do it as things are now. Nothing was written."
            )
        };
        let unasked = "This run read untrusted content, so the person has to say yes to this \
                       very move. Call move_card again to ask them. Nothing was written.";
        let newer = "UPDATE cards SET version = version + 1, title = 'Mine' WHERE number = 1";
        let waits = "UPDATE cards SET column_key = 'ready', assignee = 'bot:developer', \
                     blocked_by = '[1]' WHERE number = 2";
        let cases = [
            (
                moving(Column::Review),
                newer,
                true,
                drift("Card #1", "move_card"),
            ),
            (describing(), newer, true, drift("Card #1", "edit_card")),
            (
                moving(Column::Ready),
                newer,
                true,
                drift("Card #1", "move_card"),
            ),
            (
                moving(Column::Done),
                waits,
                true,
                drift("What moving card #1 starts", "move_card"),
            ),
            (moving(Column::Ready), TAINTED, true, unasked.to_string()),
            (
                moving(Column::Ready),
                "SELECT 1",
                false,
                "Forge can't start cards now. Nothing was written.".to_string(),
            ),
        ];
        for (call, change, there, told) in cases {
            let what = format!("{call:?} after {change}");
            let (applied, host, _home) = written_after(call, change, there, Said::Unasked).await;
            assert_eq!((applied.said, applied.ok), (told, false), "{what}");
            assert!(applied.started.is_empty(), "{what}");
            let card = host.store.read(|c| cards::get(c, 1)).await;
            let card = card.expect("read").expect("card 1");
            assert_eq!(
                (card.column, card.description.as_str()),
                (Column::Backlog, ""),
                "{what}"
            );
        }
    }

    /// In a tainted run nothing but your yes to this very move starts the
    /// card: the write reads it from the store, whatever the gate took it
    /// for.
    #[tokio::test]
    async fn a_tainted_runs_move_into_ready_is_written_only_with_your_yes_to_it() {
        for said in [
            Said::Unasked,
            Said::No,
            Said::NothingYet,
            Said::YesToAnother,
            Said::YesToAnotherRun,
        ] {
            let (applied, host, _home) =
                written_after(moving(Column::Ready), TAINTED, true, said).await;
            assert!(!applied.ok, "{said:?}: {}", applied.said);
            assert!(
                applied
                    .said
                    .starts_with("This run read untrusted content, so the person"),
                "{said:?}: {}",
                applied.said
            );
            assert!(applied.started.is_empty(), "{said:?}");
            let card = host.store.read(|c| cards::get(c, 1)).await;
            let card = card.expect("read").expect("card 1");
            assert_eq!(card.column, Column::Backlog, "{said:?}");
        }
    }

    /// Decided and unchanged, it's written.
    #[tokio::test]
    async fn an_unchanged_card_is_moved_and_started() {
        // By its rule, or in a tainted run by your yes to this very move.
        for (change, said) in [("SELECT 1", Said::Unasked), (TAINTED, Said::Yes)] {
            let (applied, host, _home) =
                written_after(moving(Column::Ready), change, true, said).await;
            assert_eq!(
                (applied.said.as_str(), applied.ok, applied.started.len()),
                (
                    "Moved card #1 from Backlog to Ready: card #1 starts a run of developer.",
                    true,
                    1
                ),
                "{change}"
            );
            let card = host.store.read(|c| cards::get(c, 1)).await;
            assert_eq!(
                card.expect("read").expect("card 1").column,
                Column::InProgress,
                "{change}"
            );
        }
    }
}
