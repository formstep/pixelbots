//! Results and a signed Done yes through a paired phone's real channel.
use super::*;
use crate::done_asks::next_done;
use crate::harness::MAIN;
use crate::phone_writes::{connected, refusal as phone_refusal, write};
use forge_phone::answer::Answer;
use forge_testkit::fake_phone::Connected;

async fn refuses_non_results(link: &mut Connected, picture: &Value) {
    for forbidden in ["path", "file", "picture"] {
        let mut bad = picture.clone();
        bad[forbidden] = json!(".env");
        let no = phone_refusal(link.call(method::RESULT_PICTURE, bad).await);
        assert_eq!(no.0, code::INVALID_PARAMS, "{forbidden}");
    }
    for bad in [
        json!({"factory":MAIN,"card":1,"side":"before"}),
        json!({"factory":MAIN,"card":2,"side":"after"}),
    ] {
        assert_eq!(
            phone_refusal(link.call(method::RESULT_PICTURE, bad).await).0,
            code::NOT_FOUND
        );
    }
    assert_eq!(
        phone_refusal(
            link.call(
                method::RESULT_PICTURE,
                json!({"factory":MAIN,"card":u64::MAX,"side":"after"})
            )
            .await
        )
        .0,
        code::INVALID_PARAMS
    );
    assert_eq!(
        phone_refusal(link.call(method::RESULT_LIST, json!({})).await).0,
        code::INVALID_PARAMS
    );
    assert_eq!(
        phone_refusal(
            link.call(
                method::RESULT_LIST,
                json!({"project":MAIN,"before":{"at_ms":7,"card":1}})
            )
            .await
        )
        .0,
        code::INVALID_PARAMS
    );
}

fn assert_safe_result(result: &Value) {
    assert_eq!(result["card"], 1);
    assert_eq!(result["words"], "The export opens in Excel");
    let allowed = [
        "card",
        "title",
        "project",
        "bot",
        "run",
        "words",
        "tried",
        "tainted",
        "at_ms",
        "done_at_ms",
        "pictures",
    ];
    assert!(
        result
            .as_object()
            .expect("a result is an object")
            .keys()
            .all(|key| allowed.contains(&key.as_str()))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_previews_a_pending_done_result_and_lists_it_only_after_a_signed_yes() {
    let (mut d, _dir) = shown("always", show(None)).await;
    let (client, mut notes) = d.watcher().await;
    let (_relay, phone, mut link) = connected(&d).await;
    let asked = next_done(&client, &mut notes).await;
    let listed = json!({"factory": MAIN, "limit":20});
    let project_page = json!({"factory":MAIN,"project":MAIN,"limit":1});
    assert_eq!(
        link.call(method::RESULT_LIST, project_page.clone())
            .await
            .unwrap(),
        json!({"results":[],"total":0,"next":null})
    );
    assert_eq!(
        link.call(method::RESULT_LIST, listed.clone())
            .await
            .unwrap(),
        json!([])
    );
    let picture = json!({"factory":MAIN,"card":1,"side":"after"});
    let part = link
        .call(method::RESULT_PICTURE, picture.clone())
        .await
        .unwrap();
    assert_eq!(part["data"], "iVBORw0KGgoAAAANSUhEUgAABQAAAALQbm93");
    assert_eq!(part["offset"], 0);
    assert_eq!(part["total"], PNG.len());
    refuses_non_results(&mut link, &picture).await;
    let ask = link
        .call(method::APPROVAL_GET, json!({"factory":MAIN,"id":asked.id}))
        .await
        .unwrap();
    assert!(ask["shown"].is_string());
    assert_eq!(
        ask["ask"]["tainted"],
        serde_json::to_value(&asked).unwrap()["ask"]["tainted"]
    );
    // Unsigned and switched-off answers still do nothing.
    let unsigned = json!({"factory":MAIN,"id":asked.id,"answer":"once"});
    assert_eq!(
        phone_refusal(write(&mut link, method::APPROVAL_RESOLVE, unsigned).await).0,
        code::FORBIDDEN
    );
    let _: Value = call(&client, method::PHONE_SET, json!({"signed_answers":false})).await;
    let yes = phone.answers(MAIN, &ask, Answer::Once).unwrap();
    assert_eq!(
        phone_refusal(link.call(method::APPROVAL_RESOLVE, yes).await).0,
        code::FORBIDDEN
    );
    let _: Value = call(&client, method::PHONE_SET, json!({"signed_answers":true})).await;
    let yes = phone.answers(MAIN, &ask, Answer::Once).unwrap();
    let answered = link
        .call(method::APPROVAL_RESOLVE, yes.clone())
        .await
        .unwrap();
    assert_eq!(answered["status"], "approved");
    assert_eq!(
        link.call(method::APPROVAL_RESOLVE, yes).await.unwrap(),
        answered,
        "a replay does nothing twice"
    );
    let results = link
        .call(method::RESULT_LIST, listed.clone())
        .await
        .unwrap();
    assert_safe_result(&results[0]);
    let page = link
        .call(method::RESULT_LIST, project_page.clone())
        .await
        .unwrap();
    assert_safe_result(&page["results"][0]);
    assert_eq!(page["total"], 1);
    assert!(page["next"].is_null());

    other_factory_results_stay_separate(&mut d, &mut link).await;
    // Removing a phone closes its existing channel, including the two new reads.
    let _: Value = call(&client, method::PHONE_REMOVE, json!({"number":1})).await;
    link.call(method::RESULT_LIST, listed).await.unwrap_err();
    link.call(method::RESULT_LIST, project_page)
        .await
        .unwrap_err();
    link.call(method::RESULT_PICTURE, picture)
        .await
        .unwrap_err();
    d.stop().await;
    let accepted_at = accepted_at(&d).await;
    assert_eq!(results[0]["done_at_ms"], accepted_at);
    assert_eq!(page["results"][0]["done_at_ms"], accepted_at);
    let id = i64::try_from(asked.id).unwrap();
    let kept = d
        .stopped_store()
        .read(move |c| forge_store::approvals::get(c, id))
        .await
        .unwrap()
        .unwrap();
    let via = kept.via.unwrap();
    assert_eq!(via.phone, 1);
    assert_eq!(via.signed.unwrap().shown, ask["shown"].as_str().unwrap());
}

async fn accepted_at(d: &Daemon) -> i64 {
    let activity = d
        .stopped_store()
        .read(|c| forge_store::events::about(c, "card:1", 100))
        .await
        .expect("the stopped store keeps card activity");
    activity
        .iter()
        .rev()
        .find(|e| e.kind == "card.moved" && e.data["to"] == "done")
        .expect("the signed yes moved the card to Done")
        .ts_ms
}

async fn other_factory_results_stay_separate(d: &mut Daemon, link: &mut Connected) {
    // A registered factory with no such result is not a route to this one's.
    let other_dir = tempfile::tempdir().expect("another factory folder");
    let _other = d.another_factory(other_dir.path(), |_| {}).await;
    assert_eq!(
        link.call(method::RESULT_LIST, json!({"factory":"zeta"}))
            .await
            .expect("another factory's results"),
        json!([])
    );
    assert_eq!(
        link.call(
            method::RESULT_LIST,
            json!({"factory":"zeta","project":"zeta"})
        )
        .await
        .expect("another project's results"),
        json!({"results":[],"total":0,"next":null})
    );
    assert_eq!(
        phone_refusal(
            link.call(
                method::RESULT_LIST,
                json!({"factory":"zeta","project":MAIN})
            )
            .await
        )
        .0,
        code::NOT_FOUND
    );
    assert_eq!(
        phone_refusal(
            link.call(
                method::RESULT_PICTURE,
                json!({"factory":"zeta","card":1,"side":"after"})
            )
            .await
        )
        .0,
        code::NOT_FOUND
    );
}
