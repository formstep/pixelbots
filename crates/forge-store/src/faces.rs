//! The bots' faces (spec §17.4), kept so that a bot's stays the same while
//! others join and leave. Which face a new bot gets is [`Face::pick`]'s.
//!
//! One you deleted (ADR 71) keeps its own, on what it said and did. One whose
//! folder went some other way may only be elsewhere, and its face is free.

use crate::{Result, Tx};
use forge_core::face::Face;
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

/// The face of each of `bots`, the factory's bots now.
///
/// One that has a face keeps it, a new one with the id of one you deleted has
/// that one's, those of bots that are gone otherwise are free again, and then
/// each new bot gets one, in the order given.
///
/// No event says so: the bots changed, which `factory.loaded` tells.
pub fn settle(tx: &mut Tx<'_>, bots: &[String]) -> Result<BTreeMap<String, Face>> {
    for bot in bots {
        crate::renamed_bots::must_stay(tx.conn(), bot)?;
    }
    let bots_json = serde_json::json!(bots).to_string();
    tx.conn().execute(
        "DELETE FROM bot_faces
         WHERE deleted = 0 AND bot NOT IN (SELECT value FROM json_each(?1))",
        [&bots_json],
    )?;
    tx.conn().execute(
        "UPDATE bot_faces SET deleted = 0
         WHERE deleted = 1 AND bot IN (SELECT value FROM json_each(?1))",
        [&bots_json],
    )?;
    let mut had = deleted(tx.conn())?;
    let mut faces = read(tx.conn(), false)?;
    had.extend(faces.clone());
    for bot in bots {
        if faces.contains_key(bot) {
            continue;
        }
        let others: Vec<Face> = had.values().copied().collect();
        let face = Face::pick(bot, &others);
        tx.conn().execute(
            "INSERT INTO bot_faces (bot, shape, hue) VALUES (?1, ?2, ?3)",
            params![bot, face.shape, face.hue],
        )?;
        had.insert(bot.clone(), face);
        faces.insert(bot.clone(), face);
    }
    Ok(faces)
}

/// The faces of the bots you deleted, by their ids.
pub fn deleted(conn: &Connection) -> Result<BTreeMap<String, Face>> {
    read(conn, true)
}

/// `bot` is deleted, and its face stays its own.
pub(crate) fn keep(tx: &mut Tx<'_>, bot: &str) -> Result<()> {
    tx.conn()
        .execute("UPDATE bot_faces SET deleted = 1 WHERE bot = ?1", [bot])?;
    Ok(())
}

fn read(conn: &Connection, deleted: bool) -> Result<BTreeMap<String, Face>> {
    let mut stmt = conn.prepare("SELECT bot, shape, hue FROM bot_faces WHERE deleted = ?1")?;
    let rows = stmt.query_map([deleted], |r| {
        let face = Face {
            shape: r.get(1)?,
            hue: r.get(2)?,
        };
        Ok((r.get(0)?, face))
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::store;

    /// Bots join in front of others and leave, past the twelve shapes there
    /// are and back: every bot that stays has the face it had.
    #[tokio::test]
    async fn no_bots_face_changes_as_others_join_and_leave() {
        let (_dir, store) = store().await;
        let bots = |numbers: &[u32]| -> Vec<String> {
            numbers.iter().map(|n| format!("bot-{n:02}")).collect()
        };
        let teams = [
            bots(&[7, 8, 9]),
            bots(&[1, 7, 8, 9]),
            bots(&(1..=15).collect::<Vec<_>>()),
            bots(&[2, 8, 9, 14, 15]),
            bots(&[1, 2, 3, 8, 9, 14, 15, 16]),
        ];
        let mut before = BTreeMap::new();
        for team in teams {
            let asked = team.clone();
            let settled = store.write(1, move |tx| settle(tx, &asked)).await;
            let (faces, _) = settled.unwrap();
            assert!(faces.keys().eq(&team), "one for each, and no other");
            for (bot, face) in &before {
                if let Some(now) = faces.get(bot) {
                    assert_eq!(now, face, "{bot} among {team:?}");
                }
            }
            let kept = store.read(|c| read(c, false)).await.unwrap();
            assert_eq!(kept, faces, "as it's kept");
            before = faces;
        }
    }

    #[tokio::test]
    async fn a_bot_that_left_has_its_face_free_for_the_next() {
        let (_dir, store) = store().await;
        let settled = async |bots: &[&str]| {
            let bots: Vec<String> = bots.iter().map(ToString::to_string).collect();
            store.write(1, move |tx| settle(tx, &bots)).await.unwrap().0
        };
        // Both ids give the shape 3.
        let both = settled(&["developer", "qa"]).await;
        assert_eq!((both["developer"].shape, both["qa"].shape), (3, 4));
        let left = settled(&["qa", "retro-bot"]).await;
        assert_eq!((left["qa"].shape, left["retro-bot"].shape), (4, 3));
    }

    /// What it said shows its face, so no other bot gets that one, but a new
    /// one of its id, which stands beside the same name.
    #[tokio::test]
    async fn a_deleted_bot_keeps_its_face_until_a_bot_has_its_id_again() {
        let (_dir, store) = store().await;
        let settled = async |bots: &[&str]| {
            let bots: Vec<String> = bots.iter().map(ToString::to_string).collect();
            let settle = move |tx: &mut Tx<'_>| Ok((settle(tx, &bots)?, deleted(tx.conn())?));
            store.write(1, settle).await.unwrap().0
        };
        let (first, _) = settled(&["developer", "qa"]).await;
        store
            .write(2, |tx| keep(tx, "developer"))
            .await
            .expect("kept");
        for _load in 0..2 {
            let (faces, gone) = settled(&["qa", "retro-bot"]).await;
            assert_eq!(faces["qa"], first["qa"]);
            assert_ne!(faces["retro-bot"].shape, first["developer"].shape);
            assert_eq!(
                gone,
                BTreeMap::from([("developer".into(), first["developer"])])
            );
        }
        let (faces, gone) = settled(&["developer", "qa"]).await;
        assert_eq!((faces, gone), (first, BTreeMap::new()));
    }
}
