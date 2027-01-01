//! What you do through the client, and what it answers: each call the
//! scenarios make often, failing with what forged said when it's refused.

use super::{Daemon, phone};
use forge::client::{Client, ClientError};
use forge_proto::{
    ApprovalInfo, ApprovalKind, ApprovalListParams, ApprovalNotice, ApprovalParams,
    ApprovalResolveParams, AskEnded, EventQueryParams, EventRecord, FactoryParams, FolderInfo,
    GitRestoreParams, GitSnapshotsParams, GrantScope, HistoryParams, Issue, MessageInfo,
    PostParams, PostResult, ProjectInfo, ProposalEditParams, RestoreResult, RpcError, RunDetail,
    RunListParams, RunParams, RunSummary, SnapshotInfo, method,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;

pub async fn post(client: &Client, place: &str, text: &str) -> PostResult {
    client
        .call(
            method::CHANNEL_POST,
            PostParams {
                factory: None,
                channel: place.into(),
                text: text.into(),
            },
        )
        .await
        .expect("post")
}

/// The messages in `place`, oldest first.
pub async fn history(client: &Client, place: &str) -> Vec<MessageInfo> {
    client
        .call(
            method::CHANNEL_HISTORY,
            HistoryParams {
                factory: None,
                channel: place.into(),
                before: None,
                limit: 200,
            },
        )
        .await
        .expect("channel.history")
}

/// The asks that wait for your answer, newest first.
pub async fn approvals(client: &Client) -> Vec<ApprovalInfo> {
    let params = ApprovalListParams {
        factory: None,
        all: false,
        limit: 100,
    };
    let listed = client.call(method::APPROVAL_LIST, params).await;
    listed.expect("approval.list")
}

/// Every ask, answered or waiting, newest first.
pub async fn all_approvals(client: &Client) -> Vec<ApprovalInfo> {
    let params = ApprovalListParams {
        factory: None,
        all: true,
        limit: 100,
    };
    let listed = client.call(method::APPROVAL_LIST, params).await;
    listed.expect("approval.list")
}

/// Every ask but those whether a card is done, which Forge makes by itself
/// as a card's work ends.
pub async fn asked_by_runs(client: &Client) -> Vec<ApprovalInfo> {
    let mut all = all_approvals(client).await;
    all.retain(|asked| asked.ask.kind() != ApprovalKind::Done);
    all
}

/// The runs, newest first.
pub async fn runs(client: &Client) -> Vec<RunSummary> {
    let params = RunListParams {
        factory: None,
        limit: 100,
    };
    client
        .call(method::RUN_LIST, params)
        .await
        .expect("run.list")
}

/// Why forged refused a call: any other failure isn't one a scenario
/// expects.
pub fn rpc(e: ClientError) -> RpcError {
    match e {
        ClientError::Rpc(refused) => refused,
        other => panic!("forged didn't answer the call: {other}"),
    }
}

/// What Forge's notices in `place` say about approvals, oldest first, as
/// its history has them. The events that brought them live say the same, and
/// of how each ask ended too: that's checked here.
pub async fn approval_notices(client: &Client, place: &str) -> Vec<ApprovalNotice> {
    let history = history(client, place).await;
    let events = events(client).await;
    let heard: HashMap<u64, AskEnded> = events.iter().filter_map(ended).collect();
    for m in &history {
        let told = m.approval.as_ref().and_then(|about| heard.get(&about.id()));
        assert_eq!(m.ended.as_ref(), told, "how the ask of {:?} ended", m.text);
    }
    let posted: Vec<MessageInfo> = events
        .into_iter()
        .filter(|e| e.kind == "message.posted")
        .map(|e| serde_json::from_value(e.data).expect("a message"))
        .filter(|m: &MessageInfo| m.channel == place)
        .collect();
    let about = |messages: Vec<MessageInfo>| -> Vec<ApprovalNotice> {
        messages.into_iter().filter_map(|m| m.approval).collect()
    };
    let (history, posted) = (about(history), about(posted));
    assert_eq!(history, posted, "history and the events say the same");
    history
}

/// Which ask `event` says has ended, and how.
pub fn ended(event: &EventRecord) -> Option<(u64, AskEnded)> {
    if !event.kind.starts_with("approval.") {
        return None;
    }
    let how = event.data.get("ended")?;
    let how = serde_json::from_value(how.clone()).expect("how it ended");
    Some((event.data["id"].as_u64().expect("an id"), how))
}

pub async fn run_detail(client: &Client, run: u64) -> RunDetail {
    client
        .call(method::RUN_GET, RunParams { factory: None, run })
        .await
        .expect("run.get")
}

/// Load the factory again, as after an edit outside Forge.
pub async fn reload(client: &Client) -> forge_proto::FactorySummary {
    client
        .call(method::FACTORY_RELOAD, FactoryParams { factory: None })
        .await
        .expect("factory.reload")
}

/// The snapshots Forge saved, newest first.
pub async fn snapshots(client: &Client) -> Vec<SnapshotInfo> {
    let params = GitSnapshotsParams {
        factory: None,
        limit: 50,
    };
    client
        .call(method::GIT_SNAPSHOTS, params)
        .await
        .expect("the snapshots")
}

/// Put snapshot `id` back, as `pixelbots git restore` does.
pub async fn restore(client: &Client, id: u64) -> Result<RestoreResult, ClientError> {
    let params = GitRestoreParams { factory: None, id };
    client.call(method::GIT_RESTORE, params).await
}

/// What a permission ask is about; it must be one.
pub fn permission(a: &ApprovalInfo) -> &forge_proto::PermissionAsk {
    match &a.ask {
        forge_proto::Ask::Permission(p) => p,
        other => panic!("not a permission ask: {other:?}"),
    }
}

/// What a budget ask is about; it must be one.
pub fn budget(a: &ApprovalInfo) -> &forge_proto::BudgetAsk {
    match &a.ask {
        forge_proto::Ask::Budget(b) => b,
        other => panic!("not a budget ask: {other:?}"),
    }
}

/// What a trust ask is about; it must be one.
pub fn trust(a: &ApprovalInfo) -> &forge_proto::TrustAsk {
    match &a.ask {
        forge_proto::Ask::Trust(t) => t,
        other => panic!("not a trust ask: {other:?}"),
    }
}

/// Answer an approval.
pub async fn resolve(
    client: &Client,
    id: u64,
    answer: GrantScope,
    command: Option<&str>,
) -> Result<ApprovalInfo, RpcError> {
    client
        .call(
            method::APPROVAL_RESOLVE,
            ApprovalResolveParams {
                factory: None,
                id,
                answer,
                command: command.map(String::from),
                words: None,
            },
        )
        .await
        .map_err(rpc)
}

/// Say what's missing, in `words`, to ask `id` whether a card is done.
pub async fn not_done(client: &Client, id: u64, words: &str) -> Result<ApprovalInfo, RpcError> {
    let params = ApprovalResolveParams {
        factory: None,
        id,
        answer: GrantScope::Deny,
        command: None,
        words: Some(words.into()),
    };
    let answered = client.call(method::APPROVAL_RESOLVE, params).await;
    answered.map_err(rpc)
}

/// Every ask stored, as the store reads it back; stops the daemon.
pub async fn stored_asks(d: &mut Daemon) -> Vec<String> {
    d.stop().await;
    d.store()
        .read(|c| forge_store::approvals::recent(c, 50))
        .await
        .expect("the asks")
        .into_iter()
        .map(|a| format!("{:?}", a.ask))
        .collect()
}

/// Every event in the log so far, oldest first.
pub async fn events(client: &Client) -> Vec<EventRecord> {
    let events: Vec<EventRecord> = client
        .call(
            method::EVENT_QUERY,
            EventQueryParams {
                factory: None,
                after_seq: Some(0),
                before_seq: None,
                kind: None,
                text: None,
                limit: 1000,
            },
        )
        .await
        .expect("event.query");
    events.iter().for_each(phone::is_as_recorded);
    events
}

/// Call `method`, for a call no helper here makes; it must work.
pub async fn call<R: DeserializeOwned>(client: &Client, method: &str, params: Value) -> R {
    client
        .call(method, params.clone())
        .await
        .unwrap_or_else(|e| panic!("{method} {params}: {e}"))
}

/// Link `path` as the folder `name`.
pub async fn link_folder(client: &Client, name: &str, path: &Path) -> FolderInfo {
    let folder = json!({ "name": name, "path": path.display().to_string() });
    call(client, method::FOLDER_LINK, json!({ "folder": folder })).await
}

/// Make the project `name`, which works in `folder`, if in one.
pub async fn make_project(client: &Client, name: &str, folder: Option<&str>) -> ProjectInfo {
    let new = json!({ "name": name, "folder": folder });
    call(client, method::PROJECT_NEW, new).await
}

/// Make the project `name` with `bots` in it, which works where the main one
/// does.
pub async fn project_of(client: &Client, name: &str, bots: &[&str]) -> ProjectInfo {
    let main = projects(client).await.into_iter().find(|p| p.main);
    let folder = main.expect("a main project").folder;
    let new = json!({ "name": name, "bots": bots, "folder": folder });
    call(client, method::PROJECT_NEW, new).await
}

/// Make the project `incidents`, with developer in it.
pub async fn incidents(client: &Client) -> ProjectInfo {
    project_of(client, "incidents", &["developer"]).await
}

/// Have the project `name` work in `folder` from now on.
pub async fn works_in(client: &Client, name: &str, folder: &str) -> ProjectInfo {
    let change = json!({ "name": name, "folder": { "to": folder } });
    call(client, method::PROJECT_CHANGE, change).await
}

/// Call `method`, which must be refused: the code, and what's said of it.
pub async fn refusal(client: &Client, method: &str, params: Value) -> (i64, String) {
    match client.call::<_, Value>(method, params.clone()).await {
        Err(ClientError::Rpc(e)) => (e.code, e.message),
        other => panic!("{method} {params} wasn't refused: {other:?}"),
    }
}

/// Load the factory, which must be refused: what's wrong, each with its file.
pub async fn load_refused(client: &Client) -> String {
    let params = FactoryParams { factory: None };
    let loaded = client.call::<_, Value>(method::FACTORY_RELOAD, params);
    let refused = rpc(loaded.await.expect_err("it loaded"));
    let issues = refused.data.expect("the issues");
    let issues: Vec<Issue> = serde_json::from_value(issues).expect("issues");
    let each = issues.iter().map(|i| format!("{}: {}", i.file, i.message));
    each.collect::<Vec<_>>().join("\n")
}

/// `e` is `code`, and says `says`.
pub fn assert_refused(e: &RpcError, code: i64, says: &str) {
    assert_eq!(e.code, code, "{}", e.message);
    assert!(e.message.contains(says), "{says}: {}", e.message);
}

/// The ask `id`, waiting or answered.
pub async fn approval(client: &Client, id: u64) -> ApprovalInfo {
    client
        .call(method::APPROVAL_GET, ApprovalParams { factory: None, id })
        .await
        .expect("approval.get")
}

/// Put `content` in the place of what the proposal `id` would write.
pub async fn edit_proposal(
    client: &Client,
    id: u64,
    content: &str,
) -> Result<ApprovalInfo, RpcError> {
    let params = ProposalEditParams {
        factory: None,
        id,
        content: content.into(),
    };
    let edited = client.call(method::PROPOSAL_EDIT, params).await;
    edited.map_err(rpc)
}

/// The factory's projects, the oldest first.
pub async fn projects(client: &Client) -> Vec<ProjectInfo> {
    call(client, method::PROJECT_LIST, json!({})).await
}

/// Whether the run `number` has read untrusted content.
pub async fn tainted(d: &Daemon, number: u64) -> bool {
    let number = i64::try_from(number).expect("a run number");
    d.store()
        .read(move |c| forge_store::runs::by_number(c, number))
        .await
        .expect("the store reads")
        .expect("the run")
        .tainted
}
