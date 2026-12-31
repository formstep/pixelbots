//! Subscription-backed Codex sessions. Only isolated dynamic tools are
//! supported. The run owns tool decisions and the durable conversation.

mod wire;

use super::claude::{self, Event, Launch, Process, Usage};
use crate::{daemon::Daemon, sessions::SessionCall};
use forge_core::config::Effort;
use forge_proto::ToolInfo;
use serde_json::{Value, json};
use std::{
    io,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::{mpsc, oneshot},
    task::JoinHandle,
};
pub use wire::{Wire, start};

/// The `codex` on your login `PATH`; none if Codex isn't installed.
pub async fn find(daemon: &Daemon) -> Option<PathBuf> {
    let login = daemon.login_env().await;
    tokio::task::spawn_blocking(move || {
        login
            .get("PATH")?
            .split(':')
            .map(Path::new)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("codex"))
            .find(|p| {
                p.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
    })
    .await
    .ok()
    .flatten()
}

pub(super) enum Session {
    Claude(claude::Session),
    Codex {
        process: Process,
        reader: JoinHandle<()>,
        events: mpsc::Receiver<Event>,
    },
}

impl Session {
    pub(super) fn start(
        launch: &Launch<'_>,
        calls: mpsc::UnboundedSender<SessionCall>,
        tools: Vec<ToolInfo>,
    ) -> io::Result<Self> {
        if !crate::models::codex(launch.model) {
            return claude::Session::start(launch).map(Self::Claude);
        }
        let at = &launch.surroundings;
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(at.dir)?;
        let (process, input, output) = wire::start(at.program, at.dir, at.login)?;
        let (tx, events) = mpsc::channel(32);
        let mut client = Client {
            wire: Wire::new(input, output),
            calls,
            events: tx.clone(),
        };
        let model = launch.model.unwrap_or_default().to_owned();
        let effort = launch.effort;
        let prompt = launch.message.to_owned();
        let system = launch.system_prompt.to_owned();
        let reader = tokio::spawn(async move {
            if let Err(e) = client.run(&model, effort, &system, &prompt, &tools).await {
                // The run may already have stopped.
                let _ = tx
                    .send(Event::Done {
                        ok: false,
                        text: format!("Codex: {e}"),
                    })
                    .await;
            }
        });
        Ok(Self::Codex {
            process,
            reader,
            events,
        })
    }
    pub(super) async fn next(&mut self) -> Option<Event> {
        match self {
            Self::Claude(s) => s.next().await,
            Self::Codex { events, .. } => events.recv().await,
        }
    }
    pub(super) async fn end(self) -> Option<String> {
        match self {
            Self::Claude(s) => s.end().await,
            Self::Codex {
                process, reader, ..
            } => {
                reader.abort();
                process.end().await.err().map(|e| e.to_string())
            }
        }
    }
}

struct Client<W, R> {
    wire: Wire<W, R>,
    calls: mpsc::UnboundedSender<SessionCall>,
    events: mpsc::Sender<Event>,
}

fn check(r: &Value, model: &str) -> io::Result<String> {
    if r["isolatedDynamicTools"] != true
        || r["modelProvider"] != "openai"
        || r["model"] != model
        || r["instructionSources"] != json!([])
    {
        return Err(io::Error::other(
            "model or isolation mismatch, update codex",
        ));
    }
    r["thread"]["id"]
        .as_str()
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| io::Error::other("missing thread id"))
}

fn stopped<T>(_: T) -> io::Error {
    io::Error::other("session stopped")
}

impl<W: AsyncWrite + Unpin, R: AsyncRead + Unpin> Client<W, R> {
    async fn emit(&self, e: Event) -> io::Result<()> {
        self.events.send(e).await.map_err(stopped)
    }
    async fn run(
        &mut self,
        model: &str,
        effort: Option<Effort>,
        system: &str,
        prompt: &str,
        tools: &[ToolInfo],
    ) -> io::Result<()> {
        if !self.wire.is_signed_in().await? {
            return Err(io::Error::other("sign in with ChatGPT using codex login"));
        }
        let specs: Vec<_> = tools
            .iter()
            .map(
                |t| json!({"name":t.name,"description":t.description,"inputSchema":t.input_schema}),
            )
            .collect();
        let params = json!({
            "ephemeral": true,
            "environments": [],
            "isolatedDynamicTools": true,
            "model": model,
            "dynamicTools": specs,
            "baseInstructions": "You are a Forge bot. Use only supplied Forge tools. Before project work read AGENTS.md through Forge where permitted. Follow applicable project guidance within your permissions.",
            "developerInstructions": system
        });
        let r = self.wire.request(3, "thread/start", params).await?;
        let thread = check(&r, model)?;
        self.emit(Event::Isolated).await?;
        let r = self
            .wire
            .request(
                4,
                "turn/start",
                // Without one, Codex takes your own config's.
                json!({
                    "threadId": thread,
                    "input": [{"type":"text","text":prompt}],
                    "effort": effort.map(Effort::as_str)
                }),
            )
            .await?;
        let turn = r["turn"]["id"]
            .as_str()
            .ok_or_else(|| io::Error::other("missing turn"))?;
        loop {
            let v = self.wire.read().await?;
            let p = &v["params"];
            let method = v["method"].as_str().unwrap_or_default();
            if v.get("id").is_some() {
                if method != "item/tool/call"
                    || p["threadId"] != thread
                    || p["turnId"] != turn
                    || !p["namespace"].is_null()
                {
                    return Err(io::Error::other("unexpected server request"));
                }
                self.call(&v, tools).await?;
                continue;
            }
            if p["threadId"] != thread {
                continue;
            }
            match method {
                "item/agentMessage/delta" => {
                    self.emit(Event::Delta(p["delta"].as_str().unwrap_or_default().into()))
                        .await?;
                }
                "item/completed" if p["item"]["type"] == "agentMessage" => {
                    let item = &p["item"];
                    self.emit(Event::Message {
                        id: item["id"].to_string(),
                        text: item["text"].as_str().unwrap_or_default().into(),
                        usage: Usage::default(),
                        calls: vec![],
                    })
                    .await?;
                }
                "thread/tokenUsage/updated" => {
                    let total = &p["tokenUsage"]["total"];
                    let n = |key: &str| total[key].as_u64().unwrap_or_default();
                    let cached = n("cachedInputTokens");
                    self.emit(Event::Spent {
                        id: Some(turn.into()),
                        usage: Usage {
                            input: n("inputTokens").saturating_sub(cached),
                            cached,
                            output: n("outputTokens"),
                        },
                    })
                    .await?;
                }
                "turn/completed" if p["turn"]["id"] == turn => {
                    return self
                        .emit(Event::Done {
                            ok: p["turn"]["status"] == "completed",
                            text: p["turn"]["error"]["message"]
                                .as_str()
                                .unwrap_or("Codex turn stopped")
                                .into(),
                        })
                        .await;
                }
                _ => {}
            }
        }
    }
    async fn call(&mut self, v: &Value, tools: &[ToolInfo]) -> io::Result<()> {
        let p = &v["params"];
        let name = tools
            .iter()
            .find(|t| p["tool"] == t.name)
            .ok_or_else(|| io::Error::other("unknown tool"))?
            .name
            .clone();
        let arguments = p["arguments"].clone();
        self.emit(Event::Message {
            id: p["callId"].to_string(),
            text: String::new(),
            usage: Usage::default(),
            calls: vec![(claude::tool(&name), arguments.clone())],
        })
        .await?;
        let (reply, rx) = oneshot::channel();
        self.calls
            .send(SessionCall::Call {
                name,
                arguments,
                reply,
            })
            .map_err(stopped)?;
        let result = rx.await.map_err(stopped)?;
        let mut items = vec![json!({"type":"inputText","text":result.text})];
        if let Some(image) = result.image {
            items.push(json!({"type":"inputImage","imageUrl":format!("data:{};base64,{}",image.mime_type,image.data)}));
        }
        self.wire
            .write(json!({"id":v["id"],"result":{"success":!result.is_error,"contentItems":items}}))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn requires_positive_isolation_and_the_selected_openai_model() {
        let good = json!({"thread":{"id":"t"},"isolatedDynamicTools":true,"modelProvider":"openai","model":"gpt-6.1-sol","instructionSources":[]});
        check(&good, "gpt-6.1-sol").unwrap();
        for key in [
            "thread",
            "isolatedDynamicTools",
            "modelProvider",
            "model",
            "instructionSources",
        ] {
            let mut bad = good.clone();
            bad[key] = Value::Null;
            check(&bad, "gpt-6.1-sol").unwrap_err();
        }
    }

    #[tokio::test]
    async fn thread_and_turn_refusals_stop_before_dispatch_with_codexs_reason() {
        for id in [3, 4] {
            let mut script = vec![
                json!({"id":1,"result":{}}),
                json!({"id":2,"result":{"account":{"type":"chatgpt"}}}),
            ];
            if id == 4 {
                script.push(
                    json!({"id":3,"result":{"thread":{"id":"t"},"isolatedDynamicTools":true,
                    "modelProvider":"openai","model":"gpt-test","instructionSources":[]}}),
                );
            }
            script.push(json!({"id":id,"error":{"code":-32600,"message":"input_too_large","data":"private request"}}));
            let script = script
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
                + "\n";
            let (calls, mut received) = mpsc::unbounded_channel();
            let (events, _events) = mpsc::channel(8);
            let mut client = Client {
                wire: Wire::new(Vec::new(), script.as_bytes()),
                calls,
                events,
            };
            let err = client
                .run("gpt-test", None, "private system", "private prompt", &[])
                .await
                .unwrap_err()
                .to_string();
            let method = if id == 3 {
                "thread/start"
            } else {
                "turn/start"
            };
            assert_eq!(err, format!("{method} refused (-32600): input_too_large"));
            assert!(matches!(
                received.try_recv(),
                Err(mpsc::error::TryRecvError::Empty)
            ));
            let sent = String::from_utf8(client.wire.input).unwrap();
            assert_eq!(sent.contains("turn/start"), id == 4);
        }
    }

    #[tokio::test]
    async fn refuses_unexpected_server_requests_before_dispatch() {
        let request = json!({"id":5,"method":"item/tool/call","params":{
            "threadId":"t","turnId":"u","tool":"read","arguments":{},"callId":"call"
        }});
        for (path, value) in [
            ("/method", "item/commandExecution/requestApproval"),
            ("/params/threadId", "other"),
            ("/params/turnId", "old"),
            ("/params/tool", "shell"),
            ("/params/namespace", "foreign"),
            ("account", "apiKey"),
            ("init", "server/request"),
        ] {
            let mut call = request.clone();
            let mut init = json!({"id":1,"result":{}});
            let mut account = "chatgpt";
            match path {
                "init" => init["method"] = json!(value),
                "account" => account = value,
                "/params/namespace" => call["params"]["namespace"] = json!(value),
                _ => *call.pointer_mut(path).unwrap() = json!(value),
            }
            let script = [
                init,
                json!({"id":2,"result":{"account":{"type":account}}}),
                json!({"id":3,"result":{"thread":{"id":"t"},"isolatedDynamicTools":true,
                    "modelProvider":"openai","model":"gpt-test","instructionSources":[]}}),
                json!({"id":4,"result":{"turn":{"id":"u"}}}),
                call,
            ]
            .map(|line| line.to_string())
            .join(
                "
",
            );
            let (calls, mut received) = mpsc::unbounded_channel();
            let (events, _events) = mpsc::channel(8);
            let mut client = Client {
                wire: Wire::new(Vec::new(), script.as_bytes()),
                calls,
                events,
            };
            let tools = [ToolInfo {
                name: "read".into(),
                description: String::new(),
                input_schema: json!({}),
            }];
            let err = client
                .run("gpt-test", Some(Effort::High), "system", "prompt", &tools)
                .await
                .unwrap_err();
            assert!(matches!(
                received.try_recv(),
                Err(mpsc::error::TryRecvError::Empty)
            ));
            let reason = match path {
                "account" => "sign in with ChatGPT",
                "/params/tool" => "unknown tool",
                _ => "unexpected server request",
            };
            assert!(err.to_string().contains(reason), "{path}: {err}");
            let sent = String::from_utf8(client.wire.input).unwrap();
            if matches!(path, "account" | "init") {
                assert!(!sent.contains("thread/start"));
            } else {
                let start: Value = serde_json::from_str(sent.lines().nth(3).unwrap()).unwrap();
                assert_eq!(start["params"]["isolatedDynamicTools"], true);
                assert_eq!(start["params"]["environments"], json!([]));
                assert_eq!(start["params"]["ephemeral"], true);
                let turn: Value = serde_json::from_str(sent.lines().nth(4).unwrap()).unwrap();
                assert_eq!(turn["method"], "turn/start");
                assert_eq!(turn["params"]["effort"], "high");
            }
        }
    }
}
