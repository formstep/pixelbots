//! How each project stands: what a list of them says beside its name.
//! Nothing is stored for it; it's read from the cards, the asks and the
//! messages.

use crate::Result;
use forge_core::Slug;
use forge_core::approval::ApprovalStatus;
use forge_core::board::Column;
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Standing {
    /// Its cards in Ready or later that aren't done. Backlog holds ideas.
    pub open: u32,
    /// Whether something in its chat or on one of its cards waits for you.
    pub waits: bool,
    /// When it was last written in or had a card in Ready; when it was
    /// made, if neither has been.
    pub last_at_ms: i64,
}

/// How long nothing happens in a project before it's quiet.
const QUIET_AFTER_MS: i64 = 3 * 24 * 60 * 60 * 1000;

impl Standing {
    /// Whether a project that stands so, and isn't the main one, is quiet
    /// at `now_ms`: no card is open, nothing waits for you, and it's three
    /// days since it was last used.
    pub fn quiet(&self, now_ms: i64) -> bool {
        self.open == 0 && !self.waits && now_ms - self.last_at_ms >= QUIET_AFTER_MS
    }
}

/// How each project stands, by its name.
pub fn standings(conn: &Connection) -> Result<BTreeMap<Slug, Standing>> {
    let mut st = conn.prepare_cached(
        "SELECT name,
             (SELECT COUNT(*) FROM cards
              WHERE project = projects.name AND column_key NOT IN (?1, ?3)),
             EXISTS (SELECT 1 FROM approvals WHERE status = ?4 AND (channel = projects.name
                 OR channel IN (SELECT '#' || number FROM cards WHERE project = projects.name))),
             MAX(created_at,
                 COALESCE((SELECT created_at FROM messages WHERE channel = projects.name
                           ORDER BY seq DESC LIMIT 1), 0),
                 COALESCE((SELECT MAX(ts) FROM cards
                           JOIN events ON subject = 'card:' || number
                           WHERE project = projects.name
                               AND (kind = 'card.moved' AND data ->> '$.to' = ?2
                                   OR kind = 'card.created' AND data ->> '$.column' = ?2)), 0))
         FROM projects",
    )?;
    let of = params![
        Column::Backlog.as_str(),
        Column::Ready.as_str(),
        Column::Done.as_str(),
        ApprovalStatus::Pending.as_str(),
    ];
    let rows = st.query_map(of, |r| {
        let standing = Standing {
            open: r.get(1)?,
            waits: r.get(2)?,
            last_at_ms: r.get(3)?,
        };
        Ok((super::slug(r, 0)?, standing))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::approvals::{self, NewApproval};
    use crate::cards::testing::make as card;
    use crate::cards::{By, move_to};
    use crate::messages::{self, NewMessage};
    use crate::projects::{NewProject, make};
    use crate::testing::store;
    use crate::{Store, Tx};
    use forge_core::approval::{Ask, Closed, MentionAsk};
    use forge_core::chat::Visibility;

    /// How `project` stands after `change` at `at`.
    async fn after<T: Send + 'static>(
        store: &Store,
        project: &str,
        at: i64,
        change: impl FnOnce(&mut Tx<'_>) -> Result<T> + Send + 'static,
    ) -> (u32, bool, i64) {
        store.write(at, change).await.expect("changed");
        let all = store.read(standings).await.expect("read");
        let is = all[project];
        (is.open, is.waits, is.last_at_ms)
    }

    fn say(tx: &mut Tx<'_>, id: &str, channel: &str) -> Result<()> {
        let message = NewMessage {
            id,
            channel,
            author: "you",
            author_kind: "you",
            trust: "you",
            text: "Semicolons, please.",
            run_id: None,
            reply: None,
            visibility: Visibility::All,
            approval: None,
        };
        messages::insert(tx, message).map(drop)
    }

    /// Ask for you in `channel`.
    fn ask(tx: &mut Tx<'_>, channel: Option<&str>) -> Result<()> {
        let ask = Ask::Mention(MentionAsk {
            bot: "qa".into(),
            channel: channel.unwrap_or_default().into(),
            run: 1,
            text: "@you which one?".into(),
            message: None,
            tainted: false,
        });
        let new = NewApproval {
            ask: &ask,
            run_id: None,
            call_key: None,
            requested_by: "qa",
            channel,
        };
        approvals::ask(tx, new).map(drop)
    }

    /// Cards 1 and 2 in the main project's Backlog, `export` beside it.
    async fn two_projects() -> (tempfile::TempDir, Store) {
        let (dir, store) = store().await;
        store
            .write(10, |tx| {
                let export = NewProject {
                    name: Slug::new("export").expect("a name"),
                    about: String::new(),
                    folder: None,
                    columns: None,
                    bots: Vec::new(),
                };
                make(tx, &export)?;
                card(tx, "One", Column::Backlog)?;
                card(tx, "Two", Column::Backlog)
            })
            .await
            .expect("made");
        (dir, store)
    }

    #[test]
    fn a_project_is_quiet_three_days_after_it_was_used_unless_it_holds_something() {
        let idle = Standing {
            open: 0,
            waits: false,
            last_at_ms: 5,
        };
        let then = 5 + QUIET_AFTER_MS;
        assert!(!idle.quiet(then - 1), "a moment too soon");
        assert!(idle.quiet(then));
        assert!(!Standing { open: 1, ..idle }.quiet(then), "a card is open");
        let asks = Standing {
            waits: true,
            ..idle
        };
        assert!(!asks.quiet(then), "it asks you");
    }

    #[tokio::test]
    async fn a_card_is_open_in_ready_and_until_its_done() {
        let (_dir, store) = two_projects().await;
        let idle = after(&store, "shop", 11, |_| Ok(())).await;
        assert_eq!(idle, (0, false, 1), "ideas aren't open");
        let to = |version, column| move |tx: &mut Tx<'_>| move_to(tx, 1, version, column, By::You);
        let shop = |at, change| after(&store, "shop", at, change);
        assert_eq!(shop(20, to(1, Column::Ready)).await, (1, false, 20));
        assert_eq!(shop(21, to(2, Column::InProgress)).await, (1, false, 20));
        assert_eq!(shop(22, to(3, Column::Review)).await, (1, false, 20));
        assert_eq!(shop(23, to(4, Column::Done)).await, (0, false, 20));
        let made = |tx: &mut Tx<'_>| card(tx, "Three", Column::Ready);
        assert_eq!(after(&store, "shop", 30, made).await, (1, false, 30));
        let other = after(&store, "export", 31, |_| Ok(())).await;
        assert_eq!(other, (0, false, 10), "it had nothing: when it was made");
    }

    #[tokio::test]
    async fn what_is_written_in_it_moves_when_it_was_last_and_nothing_written_elsewhere() {
        let (_dir, store) = two_projects().await;
        let there = after(&store, "export", 20, |tx| say(tx, "a", "export")).await;
        assert_eq!(there, (0, false, 20));
        for (id, elsewhere) in [("b", "all"), ("c", "shop"), ("d", "#1")] {
            let elsewhere = after(&store, "export", 30, move |tx| say(tx, id, elsewhere)).await;
            assert_eq!(elsewhere, (0, false, 20));
        }
    }

    #[tokio::test]
    async fn it_waits_while_its_chat_or_one_of_its_cards_asks_you() {
        let (_dir, store) = two_projects().await;
        for (channel, waits) in [
            (Some("shop"), true),
            (Some("#2"), true),
            (Some("all"), false),
            (Some("export"), false),
            (Some("@qa"), false),
            (None, false),
        ] {
            let asked = after(&store, "shop", 11, move |tx| ask(tx, channel)).await;
            assert_eq!(asked.1, waits, "{channel:?}");
            let closed = after(&store, "shop", 12, |tx| {
                let pending = approvals::with_status(tx.conn(), ApprovalStatus::Pending, 1)?;
                approvals::close(tx, pending[0].id, Closed::Expired, "forge")
            });
            assert!(!closed.await.1, "{channel:?} answered");
        }
    }
}
