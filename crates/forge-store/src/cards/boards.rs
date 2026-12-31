//! Every board at once (spec §10.1): the cards whose words match a search,
//! those a bot has yet to do, and how many cards each board holds in each
//! column.
//!
//! One card, and changing it, is the parent module's.

use super::{COLUMNS, Card, by_column, from_row};
use crate::projects::Scope;
use crate::{Result, messages, named, named_if_any};
use forge_core::Slug;
use forge_core::board::columns::{ColumnId, Spot};
use forge_core::board::{Column, Who};
use rusqlite::{Connection, params};
use std::collections::HashMap;

/// How many cards a board holds in one column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Count {
    pub project: String,
    pub spot: Spot,
    pub cards: i64,
}

/// The number of every card, lowest first, with its board's project.
pub fn numbers(conn: &Connection) -> Result<Vec<(String, i64)>> {
    let mut st = conn.prepare("SELECT project, number FROM cards ORDER BY number")?;
    let all = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(all.collect::<std::result::Result<_, _>>()?)
}

/// The title of each of the cards `numbers`, by its number.
pub fn titles(conn: &Connection, numbers: &[i64]) -> Result<HashMap<i64, String>> {
    let numbers = serde_json::to_string(numbers).unwrap_or_default();
    let mut st = conn.prepare_cached(
        "SELECT number, title FROM cards WHERE number IN (SELECT value FROM json_each(?1))",
    )?;
    let titles = st.query_map([numbers], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(titles.collect::<rusqlite::Result<_>>()?)
}

/// The cards of every board as one, by what their column acts as; those of
/// one board stand in its order.
pub fn on_every_board(conn: &Connection) -> Result<Vec<Card>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM cards ORDER BY rank, number"
    ))?;
    let all = st.query_map([], from_row)?;
    Ok(by_column(all.collect::<rusqlite::Result<_>>()?))
}

/// The cards on any board that aren't done, newest (the highest number)
/// first.
pub fn open(conn: &Connection) -> Result<Vec<Card>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM cards WHERE column_key <> ?1 ORDER BY number DESC"
    ))?;
    let open = st.query_map([Column::Done.as_str()], from_row)?;
    Ok(open.collect::<rusqlite::Result<_>>()?)
}

/// The cards in `scope` that `bot` is responsible for and that aren't done,
/// newest (the highest number) first.
pub fn open_of(conn: &Connection, bot: &Slug, scope: Scope<'_>) -> Result<Vec<Card>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM cards
         WHERE assignee = ?1 AND column_key <> ?2 AND (?3 IS NULL OR project = ?3)
         ORDER BY number DESC"
    ))?;
    let assignee = Who::Bot(bot.clone()).to_text();
    let of = params![assignee, Column::Done.as_str(), scope.project()];
    let open = st.query_map(of, from_row)?;
    Ok(open.collect::<rusqlite::Result<_>>()?)
}

/// The cards whose title, description, a label or what you or a bot said on
/// them contains `text`, newest (the highest number) first, at most `limit`.
///
/// Case is ignored, in any script: both sides are lowercased. Every
/// character is itself (`%`, `_` and `\` too), and a label is matched on
/// its own, never as part of the list the card keeps. An empty `text` is
/// in every card; refusing it is the caller's.
pub fn search(conn: &Connection, text: &str, scope: Scope<'_>, limit: usize) -> Result<Vec<Card>> {
    let needle = text.to_lowercase();
    let mut cards = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM cards WHERE ?1 IS NULL OR project = ?1 ORDER BY number DESC"
    ))?;
    let mut found = Vec::new();
    for card in cards.query_map(params![scope.project()], from_row)? {
        if found.len() >= limit {
            break;
        }
        let card = card?;
        if mentions(&card, &needle) || said_on(conn, card.number, &needle)? {
            found.push(card);
        }
    }
    Ok(found)
}

/// Whether `text` contains `needle`, which is lowercase already.
fn contains(text: &str, needle: &str) -> bool {
    text.to_lowercase().contains(needle)
}

fn mentions(card: &Card, needle: &str) -> bool {
    [&card.title, &card.description]
        .into_iter()
        .chain(&card.labels)
        .any(|text| contains(text, needle))
}

fn said_on(conn: &Connection, card: i64, needle: &str) -> Result<bool> {
    let said = messages::said_on_card(conn, card)?;
    Ok(said.iter().any(|m| contains(&m.text, needle)))
}

/// How many cards each board holds in each spot that has any, project by
/// project. Two spots may be shown as one column, where a board has one of
/// them no more.
pub fn counts(conn: &Connection) -> Result<Vec<Count>> {
    let mut stmt = conn.prepare(
        "SELECT project, column_key, column_id, COUNT(*) FROM cards
         GROUP BY project, column_key, column_id ORDER BY project, column_key, column_id",
    )?;
    let rows = stmt.query_map([], |r| {
        let acts_as = named(r, 1, "column", Column::parse)?;
        let id = named_if_any(r, 2, "column", |id| ColumnId::new(id).ok())?;
        Ok(Count {
            project: r.get(0)?,
            spot: Spot::new(acts_as, id),
            cards: r.get(3)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tx;
    use crate::cards::testing::store_with;
    use crate::cards::{NewCard, create};
    use crate::messages::NewMessage;
    use forge_core::board::Priority;
    use forge_core::chat::{Place, Visibility};

    /// A card in the backlog of `project`'s board.
    fn card<'a>(project: &'a str, title: &'a str, labels: &'a [String]) -> NewCard<'a> {
        NewCard {
            project,
            column: Column::Backlog,
            column_id: None,
            title,
            description: "",
            priority: Priority::Normal,
            labels,
            assignee: None,
            due: None,
            blocked_by: &[],
            run: None,
        }
    }

    fn make(tx: &mut Tx<'_>, new: &NewCard<'_>) -> Result<i64> {
        Ok(create(tx, new, &Who::You)?.number)
    }

    /// Write `text` on card `number`, as one of `kind` does.
    fn say(
        tx: &mut Tx<'_>,
        number: i64,
        kind: &str,
        visibility: Visibility,
        text: &str,
    ) -> Result<()> {
        let message = NewMessage {
            id: text,
            channel: &Place::Card(number).to_string(),
            author: kind,
            author_kind: kind,
            trust: "you",
            text,
            run_id: None,
            reply: None,
            visibility,
            approval: None,
        };
        messages::insert(tx, message).map(drop)
    }

    /// The numbers of the cards a search finds.
    fn found(conn: &Connection, text: &str, scope: Scope<'_>, limit: usize) -> Vec<i64> {
        search(conn, text, scope, limit)
            .unwrap()
            .iter()
            .map(|c| c.number)
            .collect()
    }

    #[tokio::test]
    async fn a_search_finds_a_title_a_description_a_label_or_what_was_said_in_any_case() {
        let (_dir, store) = store_with(&["admin", "web"]).await;
        let (seen, _) = store
            .write(1, |tx| {
                let labels = ["export".to_string(), "Charlie-team".to_string()];
                let title = make(tx, &card("shop", "Rotate the ALPHA keys", &[]))?;
                let described = NewCard {
                    description: "Bravo customers want it",
                    ..card("shop", "Orders as a file", &[])
                };
                let described = make(tx, &described)?;
                let labelled = make(tx, &card("shop", "Audit cookies", &labels))?;
                let said_on = make(tx, &card("shop", "Fix the flaky test", &[]))?;
                let (all, yours) = (Visibility::All, Visibility::Humans);
                say(tx, said_on, "you", all, "It fails on Delta days")?;
                say(tx, said_on, "bot", all, "And on Foxtrot ones")?;
                say(tx, said_on, "forge", all, "Its run golf failed")?;
                say(tx, said_on, "shell", yours, "$ echo hotel")?;
                let accented = make(tx, &card("admin", "Straße über die Brücke", &[]))?;
                let c = tx.conn();
                let seen = [
                    (found(c, "alpha", Scope::Every, 50), vec![title]),
                    (found(c, "BRAVO", Scope::Every, 50), vec![described]),
                    (found(c, "charlie", Scope::Every, 50), vec![labelled]),
                    (found(c, "delta DAYS", Scope::Every, 50), vec![said_on]),
                    (found(c, "foxtrot", Scope::Every, 50), vec![said_on]),
                    // Nobody's words: Forge's line, and what a command printed.
                    (found(c, "golf", Scope::Every, 50), vec![]),
                    (found(c, "hotel", Scope::Every, 50), vec![]),
                    (found(c, "ÜBER", Scope::Every, 50), vec![accented]),
                    // The labels are kept as one list; only a label matches.
                    (found(c, "\",\"", Scope::Every, 50), vec![]),
                    (found(c, "nowhere", Scope::Every, 50), vec![]),
                ];
                Ok(seen)
            })
            .await
            .unwrap();
        for (i, (found, expected)) in seen.into_iter().enumerate() {
            assert_eq!(found, expected, "search {i}");
        }
    }

    #[tokio::test]
    async fn a_search_takes_percent_underscore_and_backslash_as_themselves() {
        let (_dir, store) = store_with(&["admin", "web"]).await;
        let (seen, _) = store
            .write(1, |tx| {
                let mut numbers = Vec::new();
                for title in [
                    "50% off",
                    "5000 off",
                    "snake_case",
                    "snakeXcase",
                    r"C:\temp",
                ] {
                    numbers.push(make(tx, &card("shop", title, &[]))?);
                }
                let c = tx.conn();
                let seen: Vec<Vec<i64>> = ["50%", "e_c", r"\", "%", "_"]
                    .into_iter()
                    .map(|text| found(c, text, Scope::Every, 50))
                    .collect();
                Ok((numbers, seen))
            })
            .await
            .unwrap();
        let (n, seen) = seen;
        assert_eq!(
            seen,
            [vec![n[0]], vec![n[2]], vec![n[4]], vec![n[0]], vec![n[2]]]
        );
    }

    #[tokio::test]
    async fn a_search_looks_at_one_project_or_every_board_newest_first_up_to_its_limit() {
        let (_dir, store) = store_with(&["admin", "web"]).await;
        let ((numbers, seen), _) = store
            .write(1, |tx| {
                let mut numbers = Vec::new();
                for project in ["web", "shop", "admin", "shop", "web"] {
                    numbers.push(make(tx, &card(project, "Export as CSV", &[]))?);
                }
                make(tx, &card("shop", "Something else", &[]))?;
                let c = tx.conn();
                let seen = [
                    found(c, "csv", Scope::Every, 50),
                    found(c, "csv", Scope::Project("shop"), 50),
                    found(c, "csv", Scope::Project("nowhere"), 50),
                    found(c, "csv", Scope::Every, 2),
                    found(c, "csv", Scope::Project("shop"), 1),
                ];
                Ok((numbers, seen))
            })
            .await
            .unwrap();
        let n = |i: usize| numbers[i];
        assert_eq!(
            seen,
            [
                vec![n(4), n(3), n(2), n(1), n(0)],
                vec![n(3), n(1)],
                vec![],
                vec![n(4), n(3)],
                vec![n(3)],
            ]
        );
    }

    #[tokio::test]
    async fn a_bots_open_cards_are_its_own_on_one_board_or_every_one_newest_first() {
        let (_dir, store) = store_with(&["admin", "web"]).await;
        let (open, _) = store
            .write(1, |tx| {
                let bot = |id: &str| Who::Bot(Slug::new(id).unwrap());
                let (qa, qa2) = (bot("qa"), bot("qa2"));
                for (project, column, assignee) in [
                    ("web", Column::Backlog, Some(&qa)),
                    ("shop", Column::InProgress, Some(&qa)),
                    ("shop", Column::Done, Some(&qa)),
                    ("shop", Column::Backlog, Some(&qa2)),
                    ("shop", Column::Backlog, Some(&Who::You)),
                    ("shop", Column::Backlog, None),
                ] {
                    let new = NewCard {
                        column,
                        assignee,
                        ..card(project, "Export", &[])
                    };
                    make(tx, &new)?;
                }
                let qa = Slug::new("qa").unwrap();
                let own = |scope| open_of(tx.conn(), &qa, scope);
                Ok([
                    own(Scope::Every)?,
                    own(Scope::Project("shop"))?,
                    own(Scope::Project("nowhere"))?,
                    super::open(tx.conn())?,
                ])
            })
            .await
            .unwrap();
        let numbers = |cards: &Vec<Card>| cards.iter().map(|c| c.number).collect::<Vec<_>>();
        let [every, shop, nowhere, everyones] = open.each_ref().map(numbers);
        assert_eq!(every, [2, 1]);
        assert_eq!(shop, [2]);
        assert!(nowhere.is_empty(), "{nowhere:?}");
        assert_eq!(everyones, [6, 5, 4, 2, 1]);
    }

    #[tokio::test]
    async fn the_cards_of_every_board_stand_together_by_what_their_column_acts_as() {
        let (_dir, store) = store_with(&["admin", "web"]).await;
        let (all, _) = store
            .write(1, |tx| {
                let draft = ColumnId::new("draft-it").unwrap();
                for (project, column, column_id) in [
                    ("shop", Column::Review, None),
                    ("web", Column::Ready, Some(&draft)),
                    ("shop", Column::Backlog, None),
                    ("shop", Column::Ready, None),
                    ("web", Column::Ready, None),
                ] {
                    let new = NewCard {
                        column,
                        column_id,
                        ..card(project, "Export", &[])
                    };
                    make(tx, &new)?;
                }
                on_every_board(tx.conn())
            })
            .await
            .unwrap();
        let numbers: Vec<i64> = all.iter().map(|c| c.number).collect();
        assert_eq!(numbers, [3, 2, 4, 5, 1]);
    }

    #[tokio::test]
    async fn titles_are_those_of_the_cards_asked_for_on_any_board() {
        let (_dir, store) = store_with(&["admin", "web"]).await;
        let (titles, _) = store
            .write(1, |tx| {
                let endpoint = make(tx, &card("shop", "Export endpoint", &[]))?;
                make(tx, &card("shop", "Not asked for", &[]))?;
                let button = make(tx, &card("web", "Export button", &[]))?;
                titles(tx.conn(), &[button, endpoint, endpoint, 99])
            })
            .await
            .unwrap();
        let expected = [(1, "Export endpoint"), (3, "Export button")];
        assert_eq!(
            titles,
            expected.map(|(card, title)| (card, title.into())).into()
        );
    }

    #[tokio::test]
    async fn every_board_counts_its_cards_by_column() {
        let (_dir, store) = store_with(&["admin", "web"]).await;
        let (counted, _) = store
            .write(1, |tx| {
                make(tx, &card("admin", "Ours", &[]))?;
                let closed = ColumnId::new("closed").unwrap();
                for (column, column_id) in [
                    (Column::Backlog, None),
                    (Column::Done, None),
                    (Column::Done, None),
                    (Column::Done, Some(&closed)),
                ] {
                    let new = NewCard {
                        column,
                        column_id,
                        ..card("shop", "Theirs", &[])
                    };
                    make(tx, &new)?;
                }
                counts(tx.conn())
            })
            .await
            .unwrap();
        let count = |project: &str, spot, cards| Count {
            project: project.into(),
            spot,
            cards,
        };
        let closed = ColumnId::new("closed").ok();
        assert_eq!(
            counted,
            [
                count("admin", Column::Backlog.into(), 1),
                count("shop", Column::Backlog.into(), 1),
                count("shop", Column::Done.into(), 2),
                count("shop", Spot::new(Column::Done, closed), 1),
            ]
        );
    }
}
