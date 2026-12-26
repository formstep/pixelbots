//! A fake GitHub on this Mac (spec §9).
//!
//! For forged's GitHub client and the scenarios that open, check and merge
//! pull requests. It answers the few calls Forge makes, as GitHub does, for
//! one repository and one token, and keeps every request it got. It serves
//! a few connections at a time, each as a task, and reads a bounded
//! request: a test can't make it fill this Mac. It can serve a bare
//! repository's files too, for git to fetch as from a plain web server.

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, oneshot};

/// The most connections it serves at once.
const MOST_AT_ONCE: usize = 32;
/// The longest request it reads.
const MOST_READ: usize = 1 << 20;
/// What it lists in one page unless asked for fewer.
const PAGE: usize = 30;
/// The largest file of a repository it serves.
const MOST_SERVED: u64 = 8 << 20;

/// A request the fake got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Got {
    pub method: String,
    /// The path and its query.
    pub target: String,
    pub token: Option<String>,
    /// The `Authorization` header as it came.
    pub authorization: Option<String>,
    pub if_none_match: Option<String>,
    pub body: String,
}

/// How git says it has `token` for GitHub: as a password, in Basic
/// authorization.
fn basic(token: &str) -> String {
    use base64::Engine;
    let pair = format!("x-access-token:{token}");
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(pair)
    )
}

/// An answer the fake gives instead of its own, once.
#[derive(Debug, Clone)]
pub struct Canned {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

#[derive(Debug, Default)]
struct State {
    repo: String,
    token: String,
    default_branch: String,
    pulls: Vec<Value>,
    reviews: BTreeMap<u64, Vec<Value>>,
    check_runs: BTreeMap<String, Vec<Value>>,
    statuses: BTreeMap<String, Vec<Value>>,
    required: Option<Vec<String>>,
    merged: Vec<(u64, String)>,
    /// Changes with each change to the pull requests.
    version: u64,
    canned: Vec<Canned>,
    /// The other end of a [`Held`] listing, until it's asked for.
    held: Option<(oneshot::Sender<()>, oneshot::Receiver<()>)>,
    got: Vec<Got>,
    clock: i64,
    /// The bare repository whose files it serves at `/<owner>/<name>.git/`
    /// to who gives the token, as GitHub does.
    git: Option<PathBuf>,
    /// Where it sends git instead, if anywhere.
    git_moved: Option<String>,
    /// What each request for git's files said who it was from.
    git_got: Vec<Option<String>>,
}

/// A listing of the pull requests whose answer is held back
/// ([`FakeGithub::hold_list`]) until this is let go or dropped.
#[derive(Debug)]
pub struct Held {
    asked: oneshot::Receiver<()>,
    go: oneshot::Sender<()>,
}

impl Held {
    /// Wait until it's asked for: what it says is settled then.
    pub async fn asked(&mut self) {
        (&mut self.asked).await.expect("the fake holds it");
    }

    /// Have it answered.
    pub fn let_go(self) {
        self.go.send(()).expect("who asked still waits");
    }
}

/// GitHub for repository `owner/name`, with one token.
#[derive(Debug, Clone)]
pub struct FakeGithub {
    pub api: String,
    state: Arc<Mutex<State>>,
}

impl FakeGithub {
    /// A fake for `repo` that takes `token`, on a port of this Mac.
    pub async fn start(repo: &str, token: &str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let api = format!("http://{}", listener.local_addr().expect("its address"));
        let state = State {
            repo: repo.into(),
            token: token.into(),
            default_branch: "main".into(),
            clock: 1_700_000_000,
            ..State::default()
        };
        let fake = Self {
            api,
            state: Arc::new(Mutex::new(state)),
        };
        let serving = fake.clone();
        let room = Arc::new(Semaphore::new(MOST_AT_ONCE));
        tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let Ok(seat) = Arc::clone(&room).acquire_owned().await else {
                    return;
                };
                let fake = serving.clone();
                tokio::spawn(async move {
                    fake.serve(stream).await;
                    drop(seat);
                });
            }
        });
        fake
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.lock().expect("the fake's state"))
    }

    /// Every request it got, in order.
    pub fn got(&self) -> Vec<Got> {
        self.with(|s| s.got.clone())
    }

    /// The pull requests it merged, each with the SHA it was merged at.
    pub fn merged(&self) -> Vec<(u64, String)> {
        self.with(|s| s.merged.clone())
    }

    /// The next request is answered with `canned`, after any given before.
    pub fn answer_next(&self, canned: Canned) {
        self.with(|s| s.canned.push(canned));
    }

    /// Hold back the answer to the next listing of the pull requests: it
    /// says how they are when it's asked for, however late it comes.
    pub fn hold_list(&self) -> Held {
        let (tell, asked) = oneshot::channel();
        let (go, wait) = oneshot::channel();
        self.with(|s| s.held = Some((tell, wait)));
        Held { asked, go }
    }

    /// A pull request from `branch` at `sha` into the default branch, by
    /// `author`; its number.
    pub fn add_pull(&self, branch: &str, sha: &str, author: &str, title: &str) -> u64 {
        self.with(|s| s.add_pull(branch, sha, author, title, ""))
    }

    /// Someone pushed `sha` to pull request `number`'s branch.
    pub fn push(&self, number: u64, sha: &str) {
        self.with(|s| {
            let now = s.tick();
            if let Some(pull) = s.pull_mut(number) {
                pull["head"]["sha"] = json!(sha);
                pull["updated_at"] = json!(now);
            }
        });
    }

    /// Someone merged pull request `number` on GitHub.
    pub fn merge_by_hand(&self, number: u64) {
        self.with(|s| {
            let now = s.tick();
            if let Some(pull) = s.pull_mut(number) {
                pull["state"] = json!("closed");
                pull["merged_at"] = json!(now);
                pull["closed_at"] = json!(now);
                pull["updated_at"] = json!(now);
            }
        });
    }

    /// A review of pull request `number`: `APPROVED`, `CHANGES_REQUESTED`
    /// or `COMMENTED`.
    pub fn review(&self, number: u64, by: &str, state: &str) {
        let id = self.begin_review(number, by);
        self.give_review(number, id, state);
    }

    /// A review of pull request `number` begun by `by`, not given yet: GitHub
    /// numbers it now, and lists it as `PENDING`. Its number.
    pub fn begin_review(&self, number: u64, by: &str) -> u64 {
        self.with(|s| {
            let id = s.reviews.values().map(Vec::len).sum::<usize>() as u64 + 1;
            let sha = s.pull_mut(number).map(|p| p["head"]["sha"].clone());
            s.reviews.entry(number).or_default().push(json!({
                "id": id, "state": "PENDING", "commit_id": sha, "user": { "login": by },
            }));
            id
        })
    }

    /// Review `id` of pull request `number`, begun before, given now.
    pub fn give_review(&self, number: u64, id: u64, state: &str) {
        self.with(|s| {
            let now = s.tick();
            let reviews = s.reviews.entry(number).or_default();
            if let Some(review) = reviews.iter_mut().find(|r| r["id"] == id) {
                review["state"] = json!(state);
                review["submitted_at"] = json!(now);
            }
            if let Some(pull) = s.pull_mut(number) {
                pull["updated_at"] = json!(now);
            }
        });
    }

    /// A review by `by` of each of pull requests `numbers`, all in the
    /// same second, as GitHub writes the time.
    pub fn review_at_once(&self, numbers: &[u64], by: &str, state: &str) {
        self.with(|s| {
            let now = s.tick();
            for &number in numbers {
                let id = s.reviews.values().map(Vec::len).sum::<usize>() as u64 + 1;
                let sha = s.pull_mut(number).map(|p| p["head"]["sha"].clone());
                s.reviews.entry(number).or_default().push(json!({
                    "id": id, "state": state, "commit_id": sha, "user": { "login": by },
                    "submitted_at": now,
                }));
                if let Some(pull) = s.pull_mut(number) {
                    pull["updated_at"] = json!(now);
                }
            }
        });
    }

    /// A check run named `name` of commit `sha`: `None` while it runs,
    /// else its conclusion (`success`, `failure`, …).
    pub fn check(&self, sha: &str, name: &str, conclusion: Option<&str>) {
        self.with(|s| {
            let runs = s.check_runs.entry(sha.into()).or_default();
            runs.retain(|run| run["name"] != name);
            let status = if conclusion.is_some() {
                "completed"
            } else {
                "in_progress"
            };
            runs.push(json!({ "name": name, "status": status, "conclusion": conclusion }));
        });
    }

    /// A commit status of `sha`: `pending`, `success`, `failure` or
    /// `error`.
    pub fn status(&self, sha: &str, context: &str, state: &str) {
        self.with(|s| {
            let statuses = s.statuses.entry(sha.into()).or_default();
            statuses.retain(|status| status["context"] != context);
            statuses.push(json!({ "context": context, "state": state }));
        });
    }

    /// The checks the default branch's protection requires.
    pub fn require(&self, checks: &[&str]) {
        self.with(|s| s.required = Some(checks.iter().map(|c| (*c).to_string()).collect()));
    }

    /// Serve the files of bare repository `bare` for git to fetch, as a
    /// plain web server does: run `git update-server-info` in it after each
    /// change. Its address.
    pub fn serve_git(&self, bare: &Path) -> String {
        self.with(|s| s.git = Some(bare.to_path_buf()));
        self.with(|s| format!("{}/{}.git", self.api, s.repo))
    }

    /// Send git to `to` instead, with what it asked for after it.
    pub fn move_git(&self, to: &str) {
        self.with(|s| s.git_moved = Some(to.to_string()));
    }

    /// What each request for git's files said who it was from: its
    /// `Authorization`, if it had one.
    pub fn git_asked(&self) -> Vec<Option<String>> {
        self.with(|s| s.git_got.clone())
    }

    async fn serve(&self, stream: TcpStream) {
        let mut stream = BufReader::new(stream);
        let Some(got) = read(&mut stream).await else {
            return;
        };
        let path = got
            .target
            .split_once('?')
            .map_or(got.target.as_str(), |(p, _)| p);
        let at = self.with(|s| format!("/{}.git/", s.repo));
        if let Some(file) = path.strip_prefix(at.as_str()) {
            let (bare, moved, token) = self.with(|s| {
                s.git_got.push(got.authorization.clone());
                (s.git.clone(), s.git_moved.clone(), s.token.clone())
            });
            let answer = if let Some(to) = moved {
                let to = format!("{to}/{}", &got.target[at.len()..]);
                format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .into_bytes()
            } else if got.authorization.as_deref() == Some(basic(&token).as_str()) {
                served(bare.and_then(|bare| inside(&bare, file))).await
            } else {
                b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"GitHub\"\r\n\
                  Content-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_vec()
            };
            let _ = stream.get_mut().write_all(&answer).await;
            return;
        }
        let (answer, held) = self.with(|s| {
            s.got.push(got.clone());
            let answer = if s.canned.is_empty() {
                s.answer(&got)
            } else {
                s.canned.remove(0)
            };
            let lists = got.method == "GET" && path == format!("/repos/{}/pulls", s.repo);
            (answer, if lists { s.held.take() } else { None })
        });
        if let Some((tell, wait)) = held {
            // A test that dropped its end holds nothing back.
            let _ = tell.send(());
            let _ = wait.await;
        }
        let mut text = format!("HTTP/1.1 {} {}\r\n", answer.status, reason(answer.status));
        for (name, value) in &answer.headers {
            let _ = write!(text, "{name}: {value}\r\n");
        }
        let _ = write!(
            text,
            "Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            answer.body.len(),
            answer.body
        );
        let _ = stream.get_mut().write_all(text.as_bytes()).await;
    }
}

impl State {
    fn tick(&mut self) -> String {
        self.clock += 60;
        self.version += 1;
        jiff::Timestamp::from_second(self.clock)
            .expect("a time")
            .to_string()
    }

    fn add_pull(&mut self, branch: &str, sha: &str, author: &str, title: &str, body: &str) -> u64 {
        let now = self.tick();
        let number = self.pulls.len() as u64 + 1;
        let base = self.default_branch.clone();
        self.pulls.push(json!({
            "number": number, "title": title, "body": body, "state": "open",
            "merged_at": null, "closed_at": null, "created_at": now, "updated_at": now,
            "head": { "ref": branch, "sha": sha },
            "base": { "ref": base, "sha": "0".repeat(40) },
            "user": { "login": author },
        }));
        number
    }

    fn pull_mut(&mut self, number: u64) -> Option<&mut Value> {
        self.pulls.iter_mut().find(|p| p["number"] == number)
    }

    fn answer(&mut self, got: &Got) -> Canned {
        if got.token.as_deref() != Some(self.token.as_str()) {
            return said(401, &json!({ "message": "Bad credentials" }));
        }
        let (path, query) = got.target.split_once('?').unwrap_or((&got.target, ""));
        let query: BTreeMap<&str, String> = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(k, v)| (k, decoded(v)))
            .collect();
        let Some(rest) = path.strip_prefix(&format!("/repos/{}", self.repo)) else {
            return said(404, &json!({ "message": "Not Found" }));
        };
        let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
        match (got.method.as_str(), parts.as_slice()) {
            ("GET", []) => said(200, &json!({ "default_branch": self.default_branch })),
            ("GET", ["pulls"]) => self.list(&query, got.if_none_match.as_deref()),
            ("POST", ["pulls"]) => self.open(&got.body),
            ("GET", ["pulls", number, "reviews"]) => {
                let number: u64 = number.parse().unwrap_or(0);
                let all = self.reviews.get(&number).cloned().unwrap_or_default();
                said(200, &json!(page(&all, &query)))
            }
            ("PUT", ["pulls", number, "merge"]) => self.merge(number, &got.body),
            ("GET", ["commits", sha, "check-runs"]) => {
                let runs = self.check_runs.get(*sha).cloned().unwrap_or_default();
                said(
                    200,
                    &json!({ "total_count": runs.len(), "check_runs": runs }),
                )
            }
            ("GET", ["commits", sha, "status"]) => {
                let statuses = self.statuses.get(*sha).cloned().unwrap_or_default();
                said(200, &json!({ "statuses": statuses }))
            }
            ("GET", ["branches", _branch, "protection", "required_status_checks"]) => {
                match &self.required {
                    Some(contexts) => said(200, &json!({ "contexts": contexts })),
                    None => said(404, &json!({ "message": "Branch not protected" })),
                }
            }
            _ => said(404, &json!({ "message": "Not Found" })),
        }
    }

    fn list(&self, query: &BTreeMap<&str, String>, if_none_match: Option<&str>) -> Canned {
        let etag = format!("\"v{}\"", self.version);
        if if_none_match == Some(etag.as_str()) {
            return Canned {
                status: 304,
                headers: vec![("ETag".into(), etag)],
                body: String::new(),
            };
        }
        let mut pulls: Vec<Value> = self
            .pulls
            .iter()
            .filter(|p| match query.get("state").map(String::as_str) {
                Some("all") => true,
                Some("closed") => p["state"] == "closed",
                _ => p["state"] == "open",
            })
            .filter(|p| {
                query.get("head").is_none_or(|head| {
                    let branch = head.split_once(':').map_or(head.as_str(), |(_, b)| b);
                    p["head"]["ref"] == branch
                })
            })
            .cloned()
            .collect();
        pulls.sort_by(|a, b| {
            let at = |p: &Value| p["updated_at"].as_str().unwrap_or_default().to_string();
            at(b).cmp(&at(a))
        });
        let mut answer = said(200, &json!(page(&pulls, query)));
        answer.headers.push(("ETag".into(), etag));
        answer
    }

    fn open(&mut self, body: &str) -> Canned {
        let asked: Value = serde_json::from_str(body).unwrap_or_default();
        let head = asked["head"].as_str().unwrap_or_default();
        let open = self
            .pulls
            .iter()
            .any(|p| p["head"]["ref"] == head && p["state"] == "open");
        if head.is_empty() || open {
            return said(422, &json!({ "message": "Validation Failed" }));
        }
        let title = asked["title"].as_str().unwrap_or_default();
        let text = asked["body"].as_str().unwrap_or_default();
        let sha = "1".repeat(40);
        let number = self.add_pull(head, &sha, "forge", title, text);
        let pull = self.pull_mut(number).cloned().unwrap_or_default();
        said(201, &pull)
    }

    fn merge(&mut self, number: &str, body: &str) -> Canned {
        let asked: Value = serde_json::from_str(body).unwrap_or_default();
        let number: u64 = number.parse().unwrap_or(0);
        let now = self.tick();
        let Some(pull) = self.pull_mut(number) else {
            return said(404, &json!({ "message": "Not Found" }));
        };
        let head = pull["head"]["sha"].clone();
        if asked["sha"] != head {
            return said(409, &json!({ "message": "Head branch was modified" }));
        }
        pull["state"] = json!("closed");
        pull["merged_at"] = json!(now);
        pull["closed_at"] = json!(now);
        pull["updated_at"] = json!(now);
        let sha = head.as_str().unwrap_or_default().to_string();
        self.merged.push((number, sha));
        said(200, &json!({ "merged": true }))
    }
}

fn page(all: &[Value], query: &BTreeMap<&str, String>) -> Vec<Value> {
    let per: usize = query
        .get("per_page")
        .and_then(|p| p.parse().ok())
        .unwrap_or(PAGE);
    let page: usize = query.get("page").and_then(|p| p.parse().ok()).unwrap_or(1);
    all.iter()
        .skip(per * page.saturating_sub(1))
        .take(per)
        .cloned()
        .collect()
}

/// `file` of the repository at `bare`, if it names one in it.
fn inside(bare: &Path, file: &str) -> Option<PathBuf> {
    let file = Path::new(file);
    let plain = file.components().all(|c| matches!(c, Component::Normal(_)));
    plain.then(|| bare.join(file))
}

/// The answer that serves `file`: it, or 404.
async fn served(file: Option<PathBuf>) -> Vec<u8> {
    let small = |m: &std::fs::Metadata| m.is_file() && m.len() <= MOST_SERVED;
    let mut found = None;
    if let Some(file) = file
        && tokio::fs::metadata(&file).await.is_ok_and(|m| small(&m))
    {
        found = tokio::fs::read(&file).await.ok();
    }
    let (status, body) = match found {
        Some(body) => ("200 OK", body),
        None => ("404 Not Found", Vec::new()),
    };
    let mut answer = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    answer.extend(body);
    answer
}

fn said(status: u16, body: &Value) -> Canned {
    Canned {
        status,
        headers: Vec::new(),
        body: body.to_string(),
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        304 => "Not Modified",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        _ => "Other",
    }
}

fn decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes
            .get(i + 1..i + 3)
            .and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 3;
            }
            (byte, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

async fn read(stream: &mut BufReader<TcpStream>) -> Option<Got> {
    let mut first = String::new();
    stream.read_line(&mut first).await.ok()?;
    let mut words = first.split(' ');
    let method = words.next()?.to_string();
    let target = words.next()?.to_string();
    let (mut token, mut if_none_match, mut length, mut read) = (None, None, 0, first.len());
    let mut authorization = None;
    loop {
        let mut line = String::new();
        let n = stream.read_line(&mut line).await.ok()?;
        read += n;
        if n == 0 || line == "\r\n" || read > MOST_READ {
            break;
        }
        let (name, value) = line.trim_end().split_once(": ").unwrap_or_default();
        match name.to_ascii_lowercase().as_str() {
            "authorization" => {
                token = value.strip_prefix("Bearer ").map(str::to_string);
                authorization = Some(value.to_string());
            }
            "if-none-match" => if_none_match = Some(value.to_string()),
            "content-length" => length = value.parse().unwrap_or(0),
            _ => {}
        }
    }
    let mut body = vec![0; length.min(MOST_READ)];
    stream.read_exact(&mut body).await.ok()?;
    Some(Got {
        method,
        target,
        token,
        authorization,
        if_none_match,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}
