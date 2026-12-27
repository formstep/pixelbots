//! Your no to an ask with why (spec §8.4), and what's known of it when forged
//! doesn't say that it took it.

use crate::tui::app::Msg;
use crate::tui::saying_no::No;
use forge::{Client, ClientError};
use forge_proto::{ApprovalInfo, ApprovalResolveParams, GrantScope, method};

/// Send `no`. Refused by forged it wasn't taken; cut off before the answer,
/// it may have been.
pub async fn say(client: &Client, factory: Option<String>, no: No, command: Option<String>) -> Msg {
    let id = no.to.id;
    let params = ApprovalResolveParams {
        factory,
        id,
        answer: GrantScope::Deny,
        command,
        words: Some(no.words.clone()),
    };
    let answered: Result<ApprovalInfo, _> = client.call(method::APPROVAL_RESOLVE, params).await;
    match answered {
        // forged refuses in words of its own, so an answer that can't be read
        // says that it took it.
        Ok(_) | Err(ClientError::Decode(_)) => Msg::Answered { id, reply: Ok(()) },
        Err(ClientError::Rpc(refused)) => Msg::NoRefused {
            no,
            why: refused.to_string(),
        },
        Err(cut @ (ClientError::Io(_) | ClientError::Closed)) => Msg::NoInDoubt {
            no,
            why: cut.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::not_done::tests::done_ask;
    use crate::tui::saying_no::NoTo;
    use forge_proto::{HelloResult, PROTOCOL_VERSION, Request, Response, RpcError, code, encode};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::UnixListener;

    /// What comes of a no at a forged that reads it and answers with `answer`,
    /// or with none closes the connection.
    async fn said(answer: Option<fn(u64) -> Response>) -> (No, Msg) {
        let dir = tempfile::tempdir().expect("a folder");
        let socket = dir.path().join("forged.sock");
        let listener = UnixListener::bind(&socket).expect("bound");
        // It ends with the test's runtime.
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("a client");
            let (read, mut write) = stream.into_split();
            let mut lines = BufReader::new(read).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let call: Request = serde_json::from_str(&line).expect("a request");
                let answered = if call.method == method::HELLO {
                    let hello = HelloResult {
                        daemon_version: "test".into(),
                        protocol: PROTOCOL_VERSION,
                        min_protocol: PROTOCOL_VERSION,
                    };
                    Response::ok(call.id, hello)
                } else {
                    assert_eq!(call.params["words"], "the header");
                    let Some(answer) = answer else { return };
                    answer(call.id)
                };
                let sent = write.write_all(encode(&answered).as_bytes()).await;
                sent.expect("written");
            }
        });
        let client = Client::connect(&socket).await.expect("connected");
        let no = No {
            to: NoTo::of(&done_ask(7)).expect("it takes words"),
            words: "the header".into(),
        };
        let came = say(&client, Some("acme".into()), no.clone(), None).await;
        (no, came)
    }

    #[tokio::test]
    async fn a_no_that_was_cut_off_is_in_doubt_and_a_refused_one_isnt() {
        let (no, cut) = said(None).await;
        assert!(
            matches!(&cut, Msg::NoInDoubt { no: kept, why }
                if *kept == no && why == "forged closed the connection"),
            "{cut:?}"
        );
        let too_late = |id| Response::err(Some(id), RpcError::new(code::CONFLICT, "too late"));
        let (no, refused) = said(Some(too_late)).await;
        assert!(
            matches!(&refused, Msg::NoRefused { no: kept, why } if *kept == no && why == "too late"),
            "{refused:?}"
        );
    }

    #[tokio::test]
    async fn an_answer_that_cant_be_read_says_it_was_taken() {
        let (_, taken) = said(Some(|id| Response::ok(id, "of another build"))).await;
        let took = matches!(
            taken,
            Msg::Answered {
                id: 7,
                reply: Ok(())
            }
        );
        assert!(took, "{taken:?}");
    }
}
