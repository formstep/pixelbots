//! `forge card not-done 80 "no header row"`: your no to `#80 is finished:
//! done?` (spec §8.4), by the card's number. The words are the answer, so
//! there's none without them.

use anyhow::Context;
use forge::Client;
use forge::text::one_line;
use forge_proto::{
    ApprovalInfo, ApprovalListParams, ApprovalResolveParams, Ask, GrantScope, method,
};

/// The most asks the background service gives in one answer.
const ASKS: u32 = 500;

/// Answer the ask whether card `number` is done with what's missing: who
/// works on with it.
pub(super) async fn not_done(
    client: &Client,
    factory: Option<String>,
    number: u64,
    words: &str,
) -> anyhow::Result<String> {
    let params = ApprovalListParams {
        factory: factory.clone(),
        all: false,
        limit: ASKS,
    };
    let asks: Vec<ApprovalInfo> = client.call(method::APPROVAL_LIST, params).await?;
    let id = asks.iter().find_map(|ask| match &ask.ask {
        Ask::Done(d) if d.card == number => Some(ask.id),
        _ => None,
    });
    let id = id.with_context(|| {
        format!(
            "Pixelbots isn't asking whether card #{number} is done; `pixelbots say --card {number} \
             \"…\"` writes on it"
        )
    })?;
    let answer = ApprovalResolveParams {
        factory,
        id,
        answer: GrantScope::Deny,
        command: None,
        words: Some(words.into()),
    };
    let answered: ApprovalInfo = client.call(method::APPROVAL_RESOLVE, answer).await?;
    let bot = match &answered.ask {
        Ask::Done(done) => done.works_on.as_deref(),
        _ => None,
    };
    let bot = bot.map_or_else(|| "its bot".into(), one_line);
    Ok(format!("card #{number} isn't done: {bot} works on"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged::{self, ok};
    use forge_proto::{ApprovalStatus, DoneAsk};

    fn asked(id: u64, card: u64) -> ApprovalInfo {
        ApprovalInfo {
            id,
            status: ApprovalStatus::Pending,
            run: Some(3),
            requested_by: "developer".into(),
            channel: Some(format!("#{card}")),
            ask: Ask::Done(Box::new(DoneAsk {
                card,
                title: "Export".into(),
                workflow: None,
                said: None,
                tainted: false,
                edited: Vec::new(),
                branch: None,
                starts: Vec::new(),
                stays: Vec::new(),
                sets_off: Vec::new(),
                works_on: Some("developer".into()),
                changed: None,
                agreed_at_ms: None,
                missed: None,
            })),
            answer: None,
            said: None,
            created_at_ms: 0,
        }
    }

    #[tokio::test]
    async fn what_is_missing_answers_the_ask_of_that_card() {
        let (client, forged) = fake_forged::start(|call| match call.method.as_str() {
            method::APPROVAL_LIST => ok(call, [asked(32, 81), asked(31, 80)]),
            method::APPROVAL_RESOLVE => ok(call, asked(31, 80)),
            other => panic!("not expected: {other}"),
        })
        .await;
        let said = not_done(&client, None, 80, "no header").await;
        assert_eq!(
            said.expect("taken"),
            "card #80 isn't done: developer works on"
        );
        let none = not_done(&client, None, 82, "no header").await;
        let why = none.expect_err("nothing asks about #82").to_string();
        assert!(why.contains("pixelbots say --card 82"), "{why}");
        drop(client);
        let calls = forged.calls().await;
        let answers = calls
            .iter()
            .filter(|c| c.method == method::APPROVAL_RESOLVE);
        let answers: Vec<_> = answers.map(|c| &c.params).collect();
        assert_eq!(answers.len(), 1, "{answers:?}");
        assert_eq!(answers[0]["id"], 31);
        assert_eq!(answers[0]["answer"], "deny");
        assert_eq!(answers[0]["words"], "no header");
    }
}
