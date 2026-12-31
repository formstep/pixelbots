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
            if v["id"] != id || v.get("method").is_some() || v.get("error").is_some() {
                return Err(io::Error::other(format!(
                    "{method} failed or unexpected server request"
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
