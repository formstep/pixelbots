//! The model settings wire contract, with a socket stand-in only.
use super::*;
use crate::tui::settings::models::Choice;
use forge_proto::{HelloResult, PROTOCOL_VERSION, Request, Response, RpcError, code, encode};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixListener;

async fn exchange(action: Action, result: Result<Value, &'static str>) -> (Request, Msg) {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("mock.sock");
    let listener = UnixListener::bind(&socket).unwrap();
    let server = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        let hello: Request =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        assert_eq!(hello.method, method::HELLO);
        write
            .write_all(
                encode(&Response::ok(
                    hello.id,
                    HelloResult {
                        daemon_version: "mock".into(),
                        protocol: PROTOCOL_VERSION,
                        min_protocol: PROTOCOL_VERSION,
                    },
                ))
                .as_bytes(),
            )
            .await
            .unwrap();
        let request: Request =
            serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
        let answer = match result {
            Ok(value) => Response::ok(request.id, value),
            Err(why) => Response::err(Some(request.id), RpcError::new(code::CONFLICT, why)),
        };
        write.write_all(encode(&answer).as_bytes()).await.unwrap();
        request
    });
    let client = Client::connect(&socket).await.unwrap();
    let reply = call(
        &client,
        Some("selected-factory".into()),
        Call {
            generation: 42,
            action,
        },
    )
    .await;
    (server.await.unwrap(), reply)
}

#[tokio::test]
async fn reading_uses_preview_not_post_in_the_selected_factory() {
    let (request, reply) = exchange(Action::Read, Ok(json!({"channel":"all", "mentioned":false,"runs":[],"unknown_mentions":[],"note":":model default"}))).await;
    assert_eq!(request.method, method::CHANNEL_PREVIEW);
    assert_eq!(
        request.params,
        json!({"factory":"selected-factory","channel":"all","text":":model"})
    );
    assert!(matches!(
        reply,
        Msg::Models(Call { generation: 42, .. }, Reply::Read(Ok(_)))
    ));
}

#[tokio::test]
async fn each_explicit_save_posts_exactly_one_command_and_failure_is_returned() {
    for choice in [
        Choice::Defaults,
        Choice::Codex("gpt-6.1-terra".into()),
        Choice::Claude("haiku".into()),
    ] {
        let (request, reply) = exchange(Action::Save(choice.clone()), Err("disk full")).await;
        assert_eq!(request.method, method::CHANNEL_POST);
        assert_eq!(
            request.params,
            json!({"factory":"selected-factory","channel":"all","text":choice.command()})
        );
        assert!(matches!(reply, Msg::Models(_, Reply::Saved(Err(why))) if why == "disk full"));
    }
}

#[tokio::test]
async fn successful_write_has_no_runs_and_must_be_reloaded() {
    let message = crate::tui::app::tests::message(1, "all", "you", "you", ":model default");
    let (_, reply) = exchange(
        Action::Save(Choice::Defaults),
        Ok(json!({"message":message,"runs":[],"unknown_mentions":[],"note":null})),
    )
    .await;
    assert!(matches!(reply, Msg::Models(_, Reply::Saved(Ok(())))));
}
