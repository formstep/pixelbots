//! One call for each of several runs: what stops a roll call (spec §6.2) and
//! what lets the runs that asked go on after your limit (§7.2). Nothing is
//! said of a run where it's done, as the line that counted it goes.

use crate::tui::app::Msg;
use forge::{Client, ClientError};
use forge_proto::{RunParams, RunSummary, code};

/// Call `method` for each of `runs`, in that order. One that ended or went on
/// meanwhile is as it should be; whatever else fails for one doesn't keep it
/// from the rest, and is said once.
pub async fn run(
    client: &Client,
    factory: Option<String>,
    method: &str,
    runs: Vec<u64>,
) -> Result<Option<Msg>, ClientError> {
    let mut failed = None;
    for run in runs {
        let factory = factory.clone();
        let params = RunParams { factory, run };
        let done: Result<RunSummary, _> = client.call(method, params).await;
        match done {
            Ok(_) => {}
            Err(ClientError::Rpc(why)) if why.code == code::CONFLICT => {}
            Err(e) => {
                failed.get_or_insert(e);
            }
        }
    }
    failed.map_or(Ok(None), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::keys::tests::run as a_run;
    use forge_proto::{
        HelloResult, PROTOCOL_VERSION, Request, Response, RpcError, RunStatus, encode, method,
    };
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixListener;

    /// Call `asks` for `runs` at a forged that refuses each in `refused` with
    /// its code and words; the runs it was asked of, and what came of it.
    async fn asked(
        asks: &'static str,
        runs: Vec<u64>,
        refused: &'static [(u64, i64, &str)],
    ) -> (Vec<u64>, Result<Option<Msg>, ClientError>) {
        let dir = tempfile::tempdir().expect("a folder");
        let socket = dir.path().join("forged.sock");
        let listener = UnixListener::bind(&socket).expect("bound");
        let (tell, mut told) = tokio::sync::mpsc::unbounded_channel();
        // It ends with the test's runtime.
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("a client");
            let (read, mut write) = stream.into_split();
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let call: Request = serde_json::from_str(&line).expect("a request");
                let answer = if call.method == method::HELLO {
                    let hello = HelloResult {
                        daemon_version: "test".into(),
                        protocol: PROTOCOL_VERSION,
                        min_protocol: PROTOCOL_VERSION,
                    };
                    Response::ok(call.id, hello)
                } else {
                    assert_eq!(call.method, asks);
                    let number = call.params["run"].as_u64().expect("a run");
                    tell.send(number).expect("the test listens");
                    match refused.iter().find(|(of, ..)| *of == number) {
                        Some((_, code, why)) => {
                            Response::err(Some(call.id), RpcError::new(*code, *why))
                        }
                        None => Response::ok(call.id, a_run(number, "all", RunStatus::Queued)),
                    }
                };
                let sent = write.write_all(encode(&answer).as_bytes()).await;
                sent.expect("written");
            }
        });
        let client = Client::connect(&socket).await.expect("connected");
        let came = run(&client, Some("acme".into()), asks, runs).await;
        let mut calls = Vec::new();
        while let Ok(number) = told.try_recv() {
            calls.push(number);
        }
        (calls, came)
    }

    #[tokio::test]
    async fn each_run_is_asked_for_and_one_that_ended_meanwhile_is_no_failure() {
        let ended = &[(5, code::CONFLICT, "run #5 is completed")];
        for asks in [method::RUN_CANCEL, method::RUN_RESUME] {
            let (calls, came) = asked(asks, vec![5, 4, 6], ended).await;
            assert_eq!(calls, [5, 4, 6]);
            let said = came.expect("done");
            assert!(said.is_none(), "nothing is said: {said:?}");
        }
    }

    #[tokio::test]
    async fn what_fails_is_said_once_and_the_rest_are_done_all_the_same() {
        let failing = &[
            (5, code::INTERNAL, "the disk is full"),
            (4, code::INTERNAL, "the disk is full still"),
        ];
        let (calls, came) = asked(method::RUN_CANCEL, vec![5, 4, 6], failing).await;
        assert_eq!(calls, [5, 4, 6]);
        let why = came.expect_err("two go on").to_string();
        assert_eq!(why, "the disk is full");
    }
}
