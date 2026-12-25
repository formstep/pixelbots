//! The calls that stop a roll call (spec §6.2): each of its runs is
//! cancelled as one you stop by itself is, and nothing is said of it, as the
//! chat's line goes.

use crate::tui::app::Msg;
use forge::{Client, ClientError};
use forge_proto::{RunParams, RunSummary, code, method};

/// Stop `runs`, in that order. One that ended meanwhile is as it should be;
/// whatever else keeps one going doesn't keep the rest from being stopped,
/// and is said once.
pub async fn stop(
    client: &Client,
    factory: Option<String>,
    runs: Vec<u64>,
) -> Result<Option<Msg>, ClientError> {
    let mut failed = None;
    for run in runs {
        let factory = factory.clone();
        let params = RunParams { factory, run };
        let stopped: Result<RunSummary, _> = client.call(method::RUN_CANCEL, params).await;
        match stopped {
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
    use crate::tui::keys::tests::run;
    use forge_proto::{
        HelloResult, PROTOCOL_VERSION, Request, Response, RpcError, RunStatus, encode,
    };
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixListener;

    /// Stop `runs` at a forged that refuses each in `refused` with its code
    /// and words; the runs it was asked to cancel, and what came of it.
    async fn stopped(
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
                    assert_eq!(call.method, method::RUN_CANCEL);
                    let number = call.params["run"].as_u64().expect("a run");
                    tell.send(number).expect("the test listens");
                    match refused.iter().find(|(of, ..)| *of == number) {
                        Some((_, code, why)) => {
                            Response::err(Some(call.id), RpcError::new(*code, *why))
                        }
                        None => Response::ok(call.id, run(number, "all", RunStatus::Cancelled)),
                    }
                };
                let sent = write.write_all(encode(&answer).as_bytes()).await;
                sent.expect("written");
            }
        });
        let client = Client::connect(&socket).await.expect("connected");
        let came = stop(&client, Some("acme".into()), runs).await;
        let mut asked = Vec::new();
        while let Ok(number) = told.try_recv() {
            asked.push(number);
        }
        (asked, came)
    }

    #[tokio::test]
    async fn each_run_is_cancelled_and_one_that_ended_meanwhile_is_no_failure() {
        let ended = &[(5, code::CONFLICT, "run #5 is completed")];
        let (asked, came) = stopped(vec![5, 4, 6], ended).await;
        assert_eq!(asked, [5, 4, 6]);
        let said = came.expect("stopped");
        assert!(said.is_none(), "nothing is said: {said:?}");
    }

    #[tokio::test]
    async fn what_fails_is_said_once_and_the_rest_are_stopped_all_the_same() {
        let failing = &[
            (5, code::INTERNAL, "the disk is full"),
            (4, code::INTERNAL, "the disk is full still"),
        ];
        let (asked, came) = stopped(vec![5, 4, 6], failing).await;
        assert_eq!(asked, [5, 4, 6]);
        let why = came.expect_err("two go on").to_string();
        assert_eq!(why, "the disk is full");
    }
}
