//! How much a server may ask of Forge at once.
//!
//! A server may ask too: whether Forge is there, or for something Forge
//! doesn't do. The SDK answers each request in a task of its own and lets
//! them pile up, so a server that asks and never takes an answer would fill
//! forged's memory. Past a limit it's hung up on instead.

use crate::requests::Requests;
use rmcp::RoleClient;
use rmcp::model::{GetMeta, JsonRpcMessage, RequestId, ServerNotification};
use rmcp::service::{RxJsonRpcMessage, TxJsonRpcMessage};
use rmcp::transport::Transport;
use std::collections::HashSet;
use std::sync::Arc;

/// The most requests of a server that wait for Forge's answer, or for the
/// server to take it.
const MAX_ASKED: usize = 16;

/// A transport that ends once the server has asked too much, and what's
/// sent to it with it.
pub(crate) struct Bounded<T> {
    transport: T,
    requests: Requests,
    /// Its requests no answer is being sent to yet.
    asked: HashSet<RequestId>,
    /// Held by each answer being sent.
    answering: Arc<()>,
}

impl<T> Bounded<T> {
    pub(crate) fn new(transport: T, requests: Requests) -> Self {
        Self {
            transport,
            requests,
            asked: HashSet::new(),
            answering: Arc::default(),
        }
    }

    /// Note what the server sent; whether it has asked too much by now.
    fn too_much(&mut self, message: &RxJsonRpcMessage<RoleClient>) -> bool {
        match message {
            JsonRpcMessage::Request(request) => {
                self.asked.insert(request.id.clone());
            }
            JsonRpcMessage::Notification(notification) => {
                // It's sent no answer, unless one is on its way already.
                if let ServerNotification::CancelledNotification(taken_back) =
                    &notification.notification
                    && let Some(id) = &taken_back.params.request_id
                {
                    self.asked.remove(id);
                }
            }
            JsonRpcMessage::Response(_) | JsonRpcMessage::Error(_) => {}
        }
        let answering = Arc::strong_count(&self.answering) - 1;
        self.asked.len() + answering > MAX_ASKED
    }
}

impl<T: Transport<RoleClient>> Transport<RoleClient> for Bounded<T> {
    type Error = T::Error;

    fn send(
        &mut self,
        item: TxJsonRpcMessage<RoleClient>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send + 'static {
        let answered = match &item {
            JsonRpcMessage::Response(response) => Some(&response.id),
            JsonRpcMessage::Error(error) => error.id.as_ref(),
            JsonRpcMessage::Request(_) | JsonRpcMessage::Notification(_) => None,
        };
        let answering = answered.map(|id| {
            self.asked.remove(id);
            Arc::clone(&self.answering)
        });
        let sending = self.transport.send(item);
        async move {
            let sent = sending.await;
            drop(answering);
            sent
        }
    }

    async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleClient>> {
        let mut message = self.transport.receive().await?;
        // Forge reports no progress, and the SDK would keep the token of each
        // request that's taken back: the last 1,024, however long they are.
        if let JsonRpcMessage::Request(request) = &mut message {
            request.request.get_meta_mut().remove("progressToken");
        }
        if self.too_much(&message) {
            tracing::warn!("a server asked more than {MAX_ASKED} things at once; hung up on it");
            self.requests.shut();
            return None;
        }
        Some(message)
    }

    async fn close(&mut self) -> Result<(), Self::Error> {
        self.transport.close().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::collections::VecDeque;
    use std::convert::Infallible;

    /// A server that says `says`, and takes an answer only if it `takes`
    /// them.
    struct Server {
        says: VecDeque<Value>,
        takes: bool,
    }

    impl Transport<RoleClient> for Server {
        type Error = Infallible;

        fn send(
            &mut self,
            _: TxJsonRpcMessage<RoleClient>,
        ) -> impl Future<Output = Result<(), Infallible>> + Send + 'static {
            let takes = self.takes;
            async move {
                if !takes {
                    std::future::pending::<()>().await;
                }
                Ok(())
            }
        }

        async fn receive(&mut self) -> Option<RxJsonRpcMessage<RoleClient>> {
            let message = self.says.pop_front()?;
            Some(serde_json::from_value(message).expect("a message"))
        }

        async fn close(&mut self) -> Result<(), Infallible> {
            Ok(())
        }
    }

    fn server(takes: bool, says: impl IntoIterator<Item = Value>) -> Bounded<Server> {
        let says = says.into_iter().collect();
        Bounded::new(Server { says, takes }, Requests::default())
    }

    fn ping(id: usize) -> Value {
        json!({ "jsonrpc": "2.0", "id": id, "method": "ping" })
    }

    /// A ping, then that it needs no answer.
    fn taken_back(id: usize) -> [Value; 2] {
        let (method, params) = ("notifications/cancelled", json!({ "requestId": id }));
        let back = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        [ping(id), back]
    }

    fn pong(id: usize) -> TxJsonRpcMessage<RoleClient> {
        let pong = json!({ "jsonrpc": "2.0", "id": id, "result": {} });
        serde_json::from_value(pong).expect("a message")
    }

    /// How many messages come before it's hung up on.
    async fn heard(server: &mut Bounded<Server>) -> usize {
        let mut heard = 0;
        while server.receive().await.is_some() {
            heard += 1;
        }
        heard
    }

    #[tokio::test]
    async fn a_server_that_asks_too_much_at_once_is_hung_up_on() {
        assert_eq!(
            heard(&mut server(true, (0..100).map(ping))).await,
            MAX_ASKED
        );

        // Also once the answers are on their way, taken back or not.
        let mut slow = server(false, (0..100).flat_map(taken_back));
        let mut answers = Vec::new();
        for id in 0..MAX_ASKED {
            slow.receive().await.expect("a ping");
            answers.push(tokio::spawn(slow.send(pong(id))));
            slow.receive().await.expect("it's taken back");
        }
        assert_eq!(heard(&mut slow).await, 0);
    }

    /// The SDK would keep it once the request is taken back.
    #[tokio::test]
    async fn what_a_server_would_have_progress_reported_by_isnt_passed_on() {
        let mut asks = ping(1);
        asks["params"] = json!({ "_meta": { "progressToken": "t1", "other": "kept" } });
        let mut server = server(true, [asks]);
        let heard = server.receive().await.expect("a ping");
        let heard = serde_json::to_value(heard).expect("json");
        assert_eq!(heard["params"]["_meta"], json!({ "other": "kept" }));
    }

    #[tokio::test]
    async fn a_server_that_takes_its_answers_may_ask_on() {
        let mut quick = server(true, (0..100).map(ping));
        for id in 0..100 {
            quick.receive().await.expect("a ping");
            quick.send(pong(id)).await.expect("taken");
        }
        let mut unsure = server(true, (0..100).flat_map(taken_back));
        assert_eq!(heard(&mut unsure).await, 200);
    }
}
