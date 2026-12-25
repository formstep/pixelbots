//! The board's calls: each [`BoardCall`] to forged, and its answer as the
//! [`BoardMsg`] the board takes in.

use crate::tui::board::{BoardCall, BoardMsg, Commented, Hold};
use forge::Client;
use forge_proto::{
    BoardParams, CardEditParams, CardInfo, CardParams, FactoryParams, PostParams, PostResult,
    WorkflowRunInfo, WorkflowRunParams, method,
};

/// A board call forged didn't take, said where the board shows it; a
/// prompt you sent stays open.
pub(super) fn refused(call: &BoardCall, why: String) -> BoardMsg {
    match call {
        BoardCall::Load(_) | BoardCall::Open(_) => BoardMsg::Failed(why),
        BoardCall::Comment { .. } | BoardCall::CommentPreview { .. } => {
            BoardMsg::Commented(Err(why))
        }
        BoardCall::Edit(_) => BoardMsg::Changed(Err(why)),
        BoardCall::Hold { .. } => BoardMsg::Held(Err(why)),
        // Offers only: none to offer until it's there.
        BoardCall::Workflows => BoardMsg::Workflows(Vec::new()),
        BoardCall::Boards => BoardMsg::Boards(Vec::new()),
    }
}

/// Make a board call; whatever forged says comes back as a [`BoardMsg`].
pub(super) async fn make(client: &Client, factory: Option<String>, call: BoardCall) -> BoardMsg {
    let reply = match call.clone() {
        BoardCall::Load(project) => client
            .call(method::BOARD_SHOW, BoardParams { factory, project })
            .await
            .map(BoardMsg::Loaded),
        BoardCall::Boards => client
            .call(method::BOARD_LIST, FactoryParams { factory })
            .await
            .map(BoardMsg::Boards),
        BoardCall::Open(number) => client
            .call(method::CARD_SHOW, CardParams { factory, number })
            .await
            .map(|d| BoardMsg::Opened(Box::new(d))),
        BoardCall::Edit(params) => client
            .call::<_, CardInfo>(method::CARD_EDIT, CardEditParams { factory, ..params })
            .await
            .map(|card| BoardMsg::Changed(Ok(Box::new(card)))),
        BoardCall::Comment { number, text } => client
            .call::<_, PostResult>(method::CHANNEL_POST, on_card(factory, number, text))
            .await
            .map(|done| {
                BoardMsg::Commented(Ok(Commented {
                    number,
                    started: done.runs.into_iter().map(|r| (r.bot, r.number)).collect(),
                    unknown: done.unknown_mentions,
                }))
            }),
        BoardCall::CommentPreview { number, text } => client
            .call(
                method::CHANNEL_PREVIEW,
                on_card(factory, number, text.clone()),
            )
            .await
            .map(|preview| BoardMsg::Previewed {
                number,
                text,
                preview,
            }),
        BoardCall::Hold { run, hold } => held(client, factory, run, hold).await,
        BoardCall::Workflows => client
            .call(method::WORKFLOW_LIST, FactoryParams { factory })
            .await
            .map(BoardMsg::Workflows),
    };
    reply.unwrap_or_else(|e| refused(&call, e.to_string()))
}

/// `text` as a message on card `number`.
fn on_card(factory: Option<String>, number: u64, text: String) -> PostParams {
    PostParams {
        factory,
        channel: format!("#{number}"),
        text,
    }
}

/// Pause workflow run `run`, or let it go on; what it is now.
async fn held(
    client: &Client,
    factory: Option<String>,
    run: u64,
    hold: Hold,
) -> Result<BoardMsg, forge::ClientError> {
    let method = match hold {
        Hold::Pause => method::WORKFLOW_PAUSE,
        Hold::Resume => method::WORKFLOW_RESUME,
    };
    let params = WorkflowRunParams {
        factory,
        number: run,
    };
    let now: WorkflowRunInfo = client.call(method, params).await?;
    Ok(BoardMsg::Held(Ok((now.number, now.status))))
}
