//! A `codex app-server` and what's said to it: started on your `ChatGPT`
//! login alone, one JSON message a line. What a session does with it, and
//! what's read of your limits, isn't here.

use super::super::claude::Process;
use crate::platform::process;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader, Lines};
use tokio::process::{ChildStdin, ChildStdout, Command};

/// Start `program`'s app-server in `dir`, in a process group of its own.
/// Codex ignores a saved login that isn't `ChatGPT`'s, and gets no key of
/// yours.
pub fn start(
    program: &Path,
    dir: &Path,
    login: &BTreeMap<String, String>,
) -> io::Result<(Process, ChildStdin, ChildStdout)> {
    let mut cmd = Command::new(program);
    cmd.args(["app-server", "--forced-login-method", "chatgpt"])
        .env_clear()
        .envs(
            login.iter().filter(|(k, _)| {
                matches!(k.as_str(), "HOME" | "USER" | "PATH" | "TMPDIR" | "LANG")
            }),
        )
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .kill_on_drop(true);
    let mut process = Process::of(process::spawn(&mut cmd)?)?;
    let input = process
        .child
        .stdin
        .take()
        .ok_or_else(|| io::Error::other("no codex input"))?;
    let output = process.stdout()?;
    Ok((process, input, output))
}

/// What's said to an app-server and what it says.
pub struct Wire<W, R> {
    pub(super) input: W,
    output: Lines<BufReader<R>>,
}

impl<W: AsyncWrite + Unpin, R: AsyncRead + Unpin> Wire<W, R> {
    pub fn new(input: W, output: R) -> Self {
        let output = BufReader::new(output).lines();
        Self { input, output }
    }

    pub async fn write(&mut self, v: Value) -> io::Result<()> {
        self.input
            .write_all((v.to_string() + "\n").as_bytes())
            .await
    }

    pub async fn read(&mut self) -> io::Result<Value> {
        let line = self
            .output
            .next_line()
            .await?
            .ok_or_else(|| io::Error::other("app-server closed"))?;
        Ok(serde_json::from_str(&line)?)
    }

    /// The result of `method`. A request of the server's own meanwhile is
    /// none Forge takes.
    pub async fn request(&mut self, id: u32, method: &str, params: Value) -> io::Result<Value> {
        self.write(json!({"id":id,"method":method,"params":params}))
            .await?;
        loop {
            let v = self.read().await?;
            if v.get("id").is_none() {
                continue;
            }
            if v["id"] != id || v.get("method").is_some() {
                return Err(io::Error::other(format!(
                    "{method}: unexpected server request or response id"
                )));
            }
            if let Some(error) = v.get("error") {
                // Only the response's reason and numeric code, never params or error data
                // (which may echo the request containing the run's prompt).
                let reason = error["message"].as_str().unwrap_or("no reason supplied");
                let code = error["code"]
                    .as_i64()
                    .map(|c| format!(" ({c})"))
                    .unwrap_or_default();
                return Err(io::Error::other(format!(
                    "{method} refused{code}: {reason}"
                )));
            }
            return Ok(v["result"].clone());
        }
    }

    /// Say who's there, and whether Codex is signed in with `ChatGPT`. Takes
    /// the requests 1 and 2.
    pub async fn is_signed_in(&mut self) -> io::Result<bool> {
        let init = json!({
            "clientInfo": {"name":"forge","version":env!("CARGO_PKG_VERSION")},
            "capabilities": {"experimentalApi":true}
        });
        self.request(1, "initialize", init).await?;
        self.write(json!({"method":"initialized"})).await?;
        let account = self
            .request(2, "account/read", json!({"refreshToken":false}))
            .await?;
        Ok(account["account"]["type"] == "chatgpt")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn refusals_name_the_method_code_and_reason_not_the_request_or_error_data() {
        for method in ["thread/start", "turn/start"] {
            let reply = json!({"id":3,"error":{"code":-32600,"message":"input_too_large: maximum is 1048576 characters","data":{"request":"private request"}}}).to_string() + "\n";
            let mut wire = Wire::new(Vec::new(), reply.as_bytes());
            let err = wire
                .request(3, method, json!({"text":"private prompt"}))
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains(method), "{err}");
            assert!(err.contains("-32600"), "{err}");
            assert!(
                err.contains("input_too_large: maximum is 1048576 characters"),
                "{err}"
            );
            assert!(!err.contains("private"), "{err}");
        }
    }

    #[tokio::test]
    async fn mismatched_responses_and_server_requests_never_become_results() {
        for reply in [
            json!({"id":4,"result":{}}),
            json!({"id":3,"method":"server/request","error":{"message":"not a response"}}),
        ] {
            let text = reply.to_string() + "\n";
            let mut wire = Wire::new(Vec::new(), text.as_bytes());
            let err = wire
                .request(3, "thread/start", json!({}))
                .await
                .unwrap_err()
                .to_string();
            assert!(err.contains("unexpected server request"), "{err}");
            assert!(!err.contains("not a response"), "{err}");
        }
    }
}
