//! The bots' faces (spec §17.4), kept so that a bot's stays the same while
//! others join and leave. Which face a new bot gets is [`Face::pick`]'s.

use crate::{Result, Tx};
use forge_core::face::Face;
use rusqlite::{Connection, params};
use std::collections::BTreeMap;

/// The face of each of `bots`, the factory's bots now: one that has a face
/// keeps it, those of bots that are gone are free again, and then each new
/// bot gets one, in the order given.
///
/// No event says so: the bots changed, which `factory.loaded` tells.
pub fn settle(tx: &mut Tx<'_>, bots: &[String]) -> Result<BTreeMap<String, Face>> {
    let (mut faces, gone): (BTreeMap<_, _>, BTreeMap<_, _>) = all(tx.conn())?
        .into_iter()
        .partition(|(bot, _)| bots.contains(bot));
    for bot in gone.keys() {
        tx.conn()
            .execute("DELETE FROM bot_faces WHERE bot = ?1", [bot])?;
    }
    for bot in bots {
        if faces.contains_key(bot) {
            continue;
        }
        let others: Vec<Face> = faces.values().copied().collect();
        let face = Face::pick(bot, &others);
        tx.conn().execute(
            "INSERT INTO bot_faces (bot, shape, hue) VALUES (?1, ?2, ?3)",
            params![bot, face.shape, face.hue],
        )?;
        faces.insert(bot.clone(), face);
    }
    Ok(faces)
}

fn all(conn: &Connection) -> Result<BTreeMap<String, Face>> {
    let mut stmt = conn.prepare("SELECT bot, shape, hue FROM bot_faces")?;
    let rows = stmt.query_map([], |r| {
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
            assert_eq!(store.read(all).await.unwrap(), faces, "as it's kept");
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
}
