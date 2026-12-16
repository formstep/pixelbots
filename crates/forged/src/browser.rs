//! `forge browser` (spec §11, ADR 7): a headless Chrome of each run's own,
//! which its bot drives with `forge browser …` commands that forged runs
//! itself.
//!
//! A run's first `goto` starts its browser, with a throwaway profile in the
//! run's folder. It stays up between commands, so a snapshot's element refs
//! still hold, and through your answers to asks; it closes when the run
//! ends, and with forged. Every connection it makes goes through the run's
//! [`proxy`]. A page from anywhere but this Mac is external content (spec
//! §16.1): the hosts a page loaded from are reported with each result, and
//! taint the run, after which the browser reaches only this Mac.

mod cdp;
mod chrome;
mod page;
mod proxy;

pub use chrome::find as find_chrome;
pub use proxy::Resolve;

use crate::platform::process::signal_group;
use cdp::{Cdp, Event};
use forge_core::browser::{BrowserCommand, is_local_host};
use nix::sys::signal::Signal;
use serde_json::json;
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::fmt::Write as _;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::process::Child;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

/// How long Chrome may take to start.
const START: Duration = Duration::from_secs(30);
/// The most console lines kept between two `console` commands.
const MAX_CONSOLE: usize = 200;
/// The most hosts outside this Mac noted between two commands; past it the
/// rest are one more, `(more hosts)`, which taints the run as well.
const MAX_HOSTS: usize = 100;
/// What a command that acts on the page is told when there's none.
const NO_PAGE: &str = "There's no page open in this run's browser (it starts empty, and again \
                       after Forge restarts): open one with `forge browser goto <address>`.";

/// What the browsers need from the daemon's settings.
#[derive(Debug, Clone, Default)]
pub struct BrowserConfig {
    /// The Chrome to start; `None` finds one where Chrome is installed.
    pub chrome: Option<PathBuf>,
    /// Names the browsers' proxies look up themselves (tests only).
    pub resolve: Resolve,
}

/// What a command did.
#[derive(Debug, Default)]
pub struct Done {
    pub ok: bool,
    /// What the bot is told.
    pub text: String,
    /// A screenshot's PNG, for the caller to write to the workspace.
    pub png: Option<Vec<u8>>,
    /// Hosts outside this Mac the page loaded from: the run has read them.
    pub outside: BTreeSet<String>,
}

impl Done {
    fn said(ok: bool, text: impl Into<String>) -> Self {
        Self {
            ok,
            text: text.into(),
            ..Self::default()
        }
    }
}

/// Every run's browser. Each run has a slot of its own, so one starting
/// Chrome holds up no other.
#[derive(Debug, Default)]
pub struct Browsers {
    open: Mutex<HashMap<String, Slot>>,
}

/// A run's browser, while it has one.
type Slot = Arc<tokio::sync::Mutex<Option<Browser>>>;

/// One command, with what it needs to know about its run.
#[derive(Debug)]
pub struct Order<'a> {
    pub run_id: &'a str,
    /// Where its browser keeps its profile: made fresh as it starts, and
    /// removed as it closes.
    pub profile: &'a Path,
    pub command: &'a BrowserCommand,
    /// Whether the run has read untrusted content.
    pub tainted: bool,
    /// What a page says is redacted with it before it's cut.
    pub secrets: &'a forge_core::redact::Redactor,
    pub limit: Duration,
    pub stop: &'a CancellationToken,
}

impl Browsers {
    /// Run a command in its run's browser, starting one if it has none.
    pub async fn run(&self, cfg: &BrowserConfig, order: Order<'_>) -> Done {
        let slot = Arc::clone(
            lock(&self.open)
                .entry(order.run_id.to_string())
                .or_default(),
        );
        let mut slot = slot.lock().await;
        if slot.is_none() {
            match Browser::start(cfg, order.profile).await {
                Ok(started) => *slot = Some(started),
                Err(why) => return Done::said(false, format!("The browser can't start: {why}")),
            }
        }
        let Some(browser) = slot.as_mut() else {
            return Done::said(false, "The browser can't start.");
        };
        let done = tokio::select! {
            done = browser.run(&order) => done,
            () = order.stop.cancelled() => Done::said(false, "Stopped."),
            () = tokio::time::sleep(order.limit) => Done::said(
                false,
                format!("The browser didn't finish within {}s.", order.limit.as_secs()),
            ),
        };
        if let Some(why) = browser.gone() {
            browser.close().await;
            *slot = None;
            return Done::said(
                false,
                format!("{why} `forge browser goto` an address to start again."),
            );
        }
        done
    }

    /// Close a run's browser, if it has one, once its command is done.
    pub async fn close(&self, run_id: &str) {
        let slot = lock(&self.open).remove(run_id);
        if let Some(slot) = slot {
            close(&slot).await;
        }
    }

    /// Close every browser: forged is stopping.
    pub async fn close_all(&self) {
        let all: Vec<Slot> = lock(&self.open).drain().map(|(_, slot)| slot).collect();
        for slot in all {
            close(&slot).await;
        }
    }
}

async fn close(slot: &Slot) {
    if let Some(mut browser) = slot.lock().await.take() {
        browser.close().await;
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What the browser's events have told since the last command.
#[derive(Debug, Default)]
struct Seen {
    /// Hosts outside this Mac the page and its workers asked for.
    outside: BTreeSet<String>,
    console: VecDeque<String>,
    /// Lines dropped since the last `console`, over [`MAX_CONSOLE`].
    dropped: usize,
    /// Forge's isolated world in the page now, where the refs are.
    world: Option<i64>,
    /// Why the page is gone, if it is.
    gone: Option<String>,
}

type Shared = Arc<Mutex<Seen>>;

fn seen(shared: &Shared) -> std::sync::MutexGuard<'_, Seen> {
    lock(shared.as_ref())
}

/// A run's Chrome, and the page it shows.
#[derive(Debug)]
pub struct Browser {
    child: Child,
    cdp: Arc<Cdp>,
    /// The page's session.
    page: String,
    proxy: proxy::Proxy,
    seen: Shared,
    events: JoinHandle<()>,
    profile: PathBuf,
    /// A `goto` has opened a page since it started.
    has_page: bool,
}

impl Browser {
    async fn start(cfg: &BrowserConfig, profile: &Path) -> Result<Self, String> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let chrome = chrome::find(cfg.chrome.as_deref(), home.as_deref()).ok_or(
            "no Chrome was found. Install Google Chrome; `/doctor` says which one Forge uses.",
        )?;
        let profile = profile.to_path_buf();
        let fresh = profile.clone();
        tokio::task::spawn_blocking(move || {
            let _ = std::fs::remove_dir_all(&fresh);
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&fresh)
        })
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("its profile folder can't be made: {e}"))?;
        let proxy = proxy::Proxy::start(cfg.resolve.clone())
            .await
            .map_err(|e| format!("its proxy can't listen: {e}"))?;
        let started = chrome::start(&chrome, &profile, proxy.port())
            .map_err(|e| format!("`{}` didn't start: {e}", chrome.display()))?;
        let (cdp, events) = Cdp::start(started.to, started.from);
        let seen = Shared::default();
        let mut browser = Self {
            child: started.child,
            events: tokio::spawn(listen(events, Arc::clone(&cdp), Arc::clone(&seen))),
            cdp,
            page: String::new(),
            proxy,
            seen,
            profile,
            has_page: false,
        };
        match tokio::time::timeout(START, browser.open_page()).await {
            Ok(Ok(())) => Ok(browser),
            Ok(Err(why)) => {
                browser.close().await;
                Err(why)
            }
            Err(_) => {
                browser.close().await;
                Err(format!("Chrome didn't answer within {}s", START.as_secs()))
            }
        }
    }

    /// Open the page the bot drives, and have every worker it starts, and
    /// every service worker, report what it asks for.
    async fn open_page(&mut self) -> Result<(), String> {
        let cdp = &self.cdp;
        let fail = |e: cdp::CdpError| format!("Chrome refused to set up: {e}");
        cdp.call(None, "Browser.getVersion", json!({}))
            .await
            .map_err(fail)?;
        cdp.call(
            None,
            "Browser.setDownloadBehavior",
            json!({ "behavior": "deny", "eventsEnabled": true }),
        )
        .await
        .map_err(fail)?;
        cdp.call(
            None,
            "Target.setAutoAttach",
            json!({
                "autoAttach": true,
                "waitForDebuggerOnStart": true,
                "flatten": true,
                // Popups too: a page the bot's page opens may load what
                // the bot's page then reads.
                "filter": [
                    { "type": "page" },
                    { "type": "service_worker" },
                    { "type": "shared_worker" },
                    { "exclude": true },
                ],
            }),
        )
        .await
        .map_err(fail)?;
        let target = cdp
            .call(None, "Target.createTarget", json!({ "url": "about:blank" }))
            .await
            .map_err(fail)?;
        let attached = cdp
            .call(
                None,
                "Target.attachToTarget",
                json!({ "targetId": target["targetId"], "flatten": true }),
            )
            .await
            .map_err(fail)?;
        let page = attached["sessionId"]
            .as_str()
            .ok_or("Chrome gave no page")?
            .to_string();
        for method in [
            "Page.enable",
            "Runtime.enable",
            "Network.enable",
            "Log.enable",
            "Inspector.enable",
        ] {
            cdp.call(Some(&page), method, json!({}))
                .await
                .map_err(fail)?;
        }
        cdp.call(Some(&page), "Target.setAutoAttach", attach_children())
            .await
            .map_err(fail)?;
        self.page = page;
        Ok(())
    }

    /// Why the page is gone, if it is: Chrome closed or the page crashed.
    fn gone(&self) -> Option<String> {
        seen(&self.seen).gone.clone()
    }

    async fn run(&mut self, order: &Order<'_>) -> Done {
        if order.tainted {
            self.proxy.close();
        }
        let reads_page = !matches!(
            order.command,
            BrowserCommand::Goto(_) | BrowserCommand::Viewport { .. } | BrowserCommand::Console
        );
        if reads_page && !self.has_page {
            return Done::said(false, NO_PAGE);
        }
        self.has_page |= matches!(order.command, BrowserCommand::Goto(_));
        let mut done = page::run(self, order).await;
        // Chrome's own requests go through the proxy too; only what the
        // page asked for is the bot's. A host the proxy refused was
        // refused all along: it's refused only once the run is tainted.
        let refused = self.proxy.take_refused();
        let asked = std::mem::take(&mut seen(&self.seen).outside);
        let (kept, outside): (BTreeSet<String>, BTreeSet<String>) =
            asked.into_iter().partition(|h| refused.contains(h));
        if !outside.is_empty() {
            // The run is reading them: from now on, only this Mac.
            self.proxy.close();
        }
        if !kept.is_empty() {
            let hosts: Vec<_> = kept.into_iter().collect();
            let _ = write!(
                done.text,
                "\nForge kept the page from reaching {}: this run has read untrusted content, \
                 so its browser reaches only localhost. `forge browser goto` an address to be \
                 asked about opening it.",
                hosts.join(", ")
            );
        }
        done.outside = outside;
        done
    }

    async fn close(&mut self) {
        self.events.abort();
        if let Some(pid) = self.child.id() {
            let _ = signal_group(pid, Signal::SIGKILL);
        }
        let _ = self.child.kill().await;
        let profile = self.profile.clone();
        let _ = tokio::task::spawn_blocking(move || std::fs::remove_dir_all(profile)).await;
    }
}

/// How a page, or a frame in it, attaches what it starts: workers and
/// frames from other sites wait until they report what they ask for.
fn attach_children() -> serde_json::Value {
    json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true })
}

/// Take in the browser's events until it closes.
async fn listen(
    mut events: tokio::sync::mpsc::UnboundedReceiver<Event>,
    cdp: Arc<Cdp>,
    shared: Shared,
) {
    while let Some(e) = events.recv().await {
        let session = e.session.as_deref();
        match e.method.as_str() {
            "Target.attachedToTarget" => {
                let child = e.params["sessionId"].as_str().unwrap_or_default();
                let kind = e.params["targetInfo"]["type"].as_str().unwrap_or_default();
                cdp.send(Some(child), "Network.enable", json!({}));
                if matches!(kind, "iframe" | "page") {
                    cdp.send(Some(child), "Target.setAutoAttach", attach_children());
                }
                cdp.send(Some(child), "Runtime.runIfWaitingForDebugger", json!({}));
            }
            "Network.requestWillBeSent" => {
                note_host(&shared, e.params["request"]["url"].as_str());
            }
            "Network.webSocketCreated" => note_host(&shared, e.params["url"].as_str()),
            "Runtime.consoleAPICalled" => {
                let args: Vec<String> = e.params["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|a| match &a["value"] {
                        serde_json::Value::String(s) => s.clone(),
                        serde_json::Value::Null => {
                            a["description"].as_str().unwrap_or("").to_string()
                        }
                        v => v.to_string(),
                    })
                    .collect();
                let kind = e.params["type"].as_str().unwrap_or("log");
                log(&shared, format!("{kind}: {}", args.join(" ")));
            }
            "Runtime.exceptionThrown" => {
                let details = &e.params["exceptionDetails"];
                let text = details["exception"]["description"]
                    .as_str()
                    .or_else(|| details["text"].as_str())
                    .unwrap_or("an error");
                log(&shared, format!("uncaught: {text}"));
            }
            "Log.entryAdded" => {
                let entry = &e.params["entry"];
                log(
                    &shared,
                    format!(
                        "{}: {}",
                        entry["level"].as_str().unwrap_or("info"),
                        entry["text"].as_str().unwrap_or_default()
                    ),
                );
            }
            "Page.javascriptDialogOpening" => {
                // Nobody is there to answer one; the page goes on as if
                // it was dismissed, but leaves when it asks to stay.
                let kind = e.params["type"].as_str().unwrap_or("dialog");
                let accept = kind == "beforeunload";
                cdp.send(
                    session,
                    "Page.handleJavaScriptDialog",
                    json!({ "accept": accept }),
                );
                let text = e.params["message"].as_str().unwrap_or_default();
                log(&shared, format!("{kind} dismissed: {text}"));
            }
            // Downloads are refused; the bot reads why in the console.
            "Browser.downloadWillBegin" => {
                let name = e.params["suggestedFilename"].as_str().unwrap_or_default();
                log(&shared, format!("Forge refused a download of `{name}`."));
            }
            "Browser.downloadProgress" if e.params["state"] == "completed" => {
                log(
                    &shared,
                    "A download finished, though Forge refuses them.".into(),
                );
            }
            "Runtime.executionContextsCleared" => seen(&shared).world = None,
            "Page.frameNavigated" if e.params["frame"]["parentId"].is_null() => {
                seen(&shared).world = None;
            }
            // Only the page has the Inspector domain on.
            "Inspector.targetCrashed" => {
                seen(&shared).gone = Some("The page crashed.".into());
            }
            "Inspector.detached" => {
                seen(&shared)
                    .gone
                    .get_or_insert_with(|| "The browser's page closed.".into());
            }
            _ => {}
        }
    }
    seen(&shared).gone = Some("The browser closed.".into());
}

/// Note a request's host if it's outside this Mac.
fn note_host(shared: &Shared, url: Option<&str>) {
    if let Some(host) = url.and_then(web_host).filter(|h| !is_local_host(h)) {
        let mut s = seen(shared);
        if s.outside.len() < MAX_HOSTS || s.outside.contains(&host) {
            s.outside.insert(host);
        } else {
            s.outside.insert("(more hosts)".into());
        }
    }
}

/// The host of a web address as Chrome writes it (`http`, `https`, `ws`,
/// `wss`); `None` for others (`data:`, `blob:`, `about:`).
fn web_host(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    if !matches!(scheme, "http" | "https" | "ws" | "wss") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_port = authority.rsplit('@').next()?;
    let host = match host_port.strip_prefix('[') {
        Some(v6) => v6.split(']').next()?,
        None => host_port.split(':').next()?,
    };
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

fn log(shared: &Shared, line: String) {
    let mut s = seen(shared);
    if s.console.len() >= MAX_CONSOLE {
        s.console.pop_front();
        s.dropped += 1;
    }
    s.console.push_back(line);
}

#[cfg(test)]
mod tests;
