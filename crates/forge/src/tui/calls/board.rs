//! The board's calls: each [`BoardCall`] to forged, and its answer as the
//! [`BoardMsg`] the board takes in.

use crate::tui::board::{BoardCall, BoardMsg, Hold};
use forge::Client;
use forge_proto::{
    BoardParams, CardEditParams, CardInfo, CardParams, FactoryParams, WorkflowRunInfo,
    WorkflowRunParams, method,
};

/// A board call forged didn't take, said where the board shows it.
pub(super) fn refused(call: &BoardCall, why: String) -> BoardMsg {
    match call {
        BoardCall::Load(_) => BoardMsg::Failed(why),
        BoardCall::Open(card) => BoardMsg::Unopened { card: *card, why },
        BoardCall::Edit(_) | BoardCall::TakeBack(_) => BoardMsg::Changed(Err(why)),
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
            .call(
                method::BOARD_SHOW,
                BoardParams {
                    factory,
                    project: Some(project),
                },
            )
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
        BoardCall::TakeBack(number) => client
            .call(method::CARD_TAKE_BACK, CardParams { factory, number })
            .await
            .map(|card| BoardMsg::Changed(Ok(Box::new(card)))),
        BoardCall::Hold { run, hold } => held(client, factory, run, hold).await,
        BoardCall::Workflows => client
            .call(method::WORKFLOW_LIST, FactoryParams { factory })
            .await
            .map(BoardMsg::Workflows),
    };
    reply.unwrap_or_else(|e| refused(&call, e.to_string()))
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
