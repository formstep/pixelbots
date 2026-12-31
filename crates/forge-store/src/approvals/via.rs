//! Which paired phone an answer was given on, and what it signed
//! (docs/spec-relay.md §5.8, §6.2): kept with the answer, in its
//! transaction.

use super::{Approval, answer, corrupt};
use crate::{Result, Tx};
use forge_core::approval::{Resolution, Signed, Via};
use rusqlite::{Row, params};

/// Where the answer in this row came from: its columns `via`, `via_shown`
/// and `via_signature`, starting at `at`.
pub(super) fn read(r: &Row<'_>, at: usize) -> rusqlite::Result<Option<Via>> {
    let (phone, shown, signature) = (r.get(at)?, r.get(at + 1)?, r.get(at + 2)?);
    let signed = match (shown, signature) {
        (Some(shown), Some(signature)) => Some(Signed { shown, signature }),
        (None, None) => None,
        _ => return Err(corrupt("half of an answer's signature".into())),
    };
    match (phone, signed) {
        (Some(phone), signed) => Ok(Some(Via { phone, signed })),
        (None, None) => Ok(None),
        (None, Some(_)) => Err(corrupt("a signed answer of no phone".into())),
    }
}

/// [`answer`], given by you on the phone `via` says, or on this Mac.
pub fn answer_from(
    tx: &mut Tx<'_>,
    id: i64,
    resolution: &Resolution,
    via: Option<&Via>,
) -> Result<Approval> {
    let signed = via.and_then(|via| via.signed.as_ref());
    // Before it's answered, so that its event says so. One that can't be
    // answered takes this back with it.
    tx.conn().execute(
        "UPDATE approvals SET via = ?2, via_shown = ?3, via_signature = ?4
         WHERE id = ?1 AND status = 'pending'",
        params![
            id,
            via.map(|via| via.phone),
            signed.map(|signed| &signed.shown),
            signed.map(|signed| &signed.signature)
        ],
    )?;
    answer(tx, id, resolution, "you")
}

#[cfg(test)]
mod tests {
    use super::super::tests::{answered, asking, permission};
    use super::super::{NewApproval, ask, get};
    use super::*;
    use crate::testing::store;
    use forge_core::approval::GrantScope;
    use serde_json::json;

    #[tokio::test]
    async fn an_answer_given_on_a_phone_says_on_which_and_keeps_what_it_signed() {
        let (_dir, store) = store().await;
        let signed = Signed {
            shown: "ab".into(),
            signature: "MEUC".into(),
        };
        for via in [
            None,
            Some(Via {
                phone: 3,
                signed: None,
            }),
            Some(Via {
                phone: 3,
                signed: Some(signed),
            }),
        ] {
            let given = via.clone();
            let (kept, events) = store
                .write(5, move |tx| {
                    let asking = asking();
                    let new = NewApproval {
                        run_id: None,
                        call_key: None,
                        ..permission("", &asking)
                    };
                    let asked = ask(tx, new)?;
                    let once = answered(GrantScope::Once);
                    answer_from(tx, asked.id, &once, given.as_ref())?;
                    get(tx.conn(), asked.id)
                })
                .await
                .unwrap();
            assert_eq!(kept.expect("it's there").via, via);
            // Its number alone: the signature is only for who looks later.
            let said: Vec<_> = events.iter().map(|e| e.data.get("via").cloned()).collect();
            let phone = via.map(|_| json!({ "phone": 3 }));
            assert_eq!(said, [None, phone], "the ask, and its answer");
        }
    }

    #[tokio::test]
    async fn half_a_signature_is_corrupt() {
        let (_dir, store) = store().await;
        for half in ["via_shown = 'ab'", "via_shown = 'ab', via_signature = 'x'"] {
            let read = store
                .write(5, move |tx| {
                    let asking = asking();
                    let new = NewApproval {
                        run_id: None,
                        call_key: None,
                        ..permission("", &asking)
                    };
                    let asked = ask(tx, new)?;
                    let sql = format!("UPDATE approvals SET {half} WHERE id = ?1");
                    tx.conn().execute(&sql, [asked.id])?;
                    Ok(get(tx.conn(), asked.id).is_err())
                })
                .await;
            assert!(read.unwrap().0, "{half}");
        }
    }
}
