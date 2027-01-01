//! `pixelbots browser` (spec §11, ADR 7): a headless Chrome of each run's own,
//! which its bot drives with `pixelbots browser …` commands that forged runs
//! itself.
//!
//! A run's first `goto` starts its browser, with a throwaway profile in the
//! run's folder. It stays up between commands, so a snapshot's element refs
//! still hold, and through your answers to asks; it closes when the run
//! ends, and with forged. Every connection it makes goes through the run's
//! [`proxy`]. A page from anywhere but this Mac is external content (spec
//! §16.1): the hosts the page reached are reported with each result, and
//! taint the run, after which the browser reaches only this Mac.

mod cdp;
mod chrome;
mod page;
mod proxy;

pub use chrome::find as find_chrome;
pub(crate) use page::shown;
pub use proxy::Resolve;

use crate::platform::process::signal_group;
use cdp::{Cdp, Event};
use forge_core::browser::{BrowserCommand, Step};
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
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

/// How long Chrome may take to start.
const START: Duration = Duration::from_secs(30);
/// How long past its limit a command may go, waiting on something other
/// than a call: by then its calls have ended and said so.
const LEEWAY: Duration = Duration::from_secs(1);
/// The most console lines kept between two `console` commands.
const MAX_CONSOLE: usize = 200;
/// What a command that acts on the page is told when there's none.
const NO_PAGE: &str = "There's no page open in this run's browser (it starts empty, and again \
                       after Pixelbots restarts): open one with `pixelbots browser goto <address>`.";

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
    /// Hosts outside this Mac the page reached: the run has read them.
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
    open: Mutex<HashMap<String, Arc<Slot>>>,
}

/// A run's browser, while it has one, and what its page may reach: kept
/// apart, so the run can be closed off while a command holds the browser.
#[derive(Debug, Default)]
struct Slot {
    gate: Arc<proxy::Gate>,
    browser: tokio::sync::Mutex<Option<Browser>>,
}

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
        // Before its browser starts, if it has none yet.
        if order.tainted {
            slot.gate.close();
        }
        let mut held = slot.browser.lock().await;
        if held.is_none() {
            match Browser::start(cfg, order.profile, Arc::clone(&slot.gate)).await {
                Ok(started) => *held = Some(started),
                Err(why) => return Done::said(false, format!("The browser can't start: {why}")),
            }
        }
        let Some(browser) = held.as_mut() else {
            return Done::said(false, "The browser can't start.");
        };
        let until = Instant::now() + order.limit;
        let done = tokio::select! {
            done = browser.run(&order, until) => done,
            () = order.stop.cancelled() => Done::said(false, "Stopped."),
            // The command's calls end at `until`, and say which got no
            // reply; this ends what else could hold it.
            () = tokio::time::sleep_until(until + LEEWAY) => {
                Done::said(false, out_of_time(order.limit))
            }
        };
        if let Some(why) = browser.gone() {
            browser.close().await;
            *held = None;
            // What the page reached still taints the run: its gate closed
            // as that was read, and the next browser has the same one.
            return Done {
                outside: done.outside,
                ..Done::said(
                    false,
                    format!("{why} `pixelbots browser goto` an address to start again."),
                )
            };
        }
        done
    }

    /// The run has read untrusted content: from now on its browser, if it
    /// has one, reaches only this Mac, even while a command holds it.
    pub fn taint(&self, run_id: &str) {
        if let Some(slot) = lock(&self.open).get(run_id) {
            slot.gate.close();
        }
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
        let all: Vec<Arc<Slot>> = lock(&self.open).drain().map(|(_, slot)| slot).collect();
        for slot in all {
            close(&slot).await;
        }
    }
}

/// What a command that ran out of `limit` is told.
fn out_of_time(limit: Duration) -> String {
    format!("The browser didn't finish within {}.", cdp::seconds(limit))
}

async fn close(slot: &Slot) {
    if let Some(mut browser) = slot.browser.lock().await.take() {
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
    console: VecDeque<String>,
    /// Lines dropped since the last `console`, over [`MAX_CONSOLE`].
    dropped: usize,
    /// Forge's isolated world in the page now, where the refs are.
    world: Option<i64>,
    /// Why the page is gone, if Chrome said so: it crashed or closed.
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
    /// What the page may reach, and has: the run's.
    gate: Arc<proxy::Gate>,
    proxy: proxy::Proxy,
    seen: Shared,
    events: JoinHandle<()>,
    profile: PathBuf,
    /// A `goto` has opened a page since it started.
    has_page: bool,
    /// When the command it runs must be done: its calls to the page wait
    /// until then. A page's call can wait on the page's own scripts and
    /// its network (an `eval` of a promise, a navigation, an input its
    /// handlers hold up), so nothing shorter than the command's limit
    /// fits all of them.
    until: Instant,
}

impl Browser {
    async fn start(
        cfg: &BrowserConfig,
        profile: &Path,
        gate: Arc<proxy::Gate>,
    ) -> Result<Self, String> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let chrome = chrome::find(cfg.chrome.as_deref(), home.as_deref()).ok_or(
            "no Chrome was found. Install Google Chrome; `pixelbots doctor` says which one Forge uses.",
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
        let proxy = proxy::Proxy::start(Arc::clone(&gate), cfg.resolve.clone())
            .map_err(|e| format!("its proxy can't listen: {e}"))?;
        let started = chrome::start(&chrome, &profile, proxy.own_port())
            .map_err(|e| format!("`{}` didn't start: {e}", chrome.display()))?;
        let (cdp, events) = Cdp::start(started.to, started.from);
        let seen = Shared::default();
        let mut browser = Self {
            child: started.child,
            events: tokio::spawn(listen(events, Arc::clone(&cdp), Arc::clone(&seen))),
            cdp,
            page: String::new(),
            gate,
            proxy,
            seen,
            profile,
            has_page: false,
            until: Instant::now(),
        };
        match browser.open_page(Instant::now() + START).await {
            Ok(()) => Ok(browser),
            Err(why) => {
                browser.close().await;
                Err(why)
            }
        }
    }

    /// Open the page the bot drives, in a browser context of its own whose
    /// every connection, its frames', popups' and workers' too, goes
    /// through the page's proxy; and refuse its downloads. Every call waits
    /// only on Chrome, the page being blank, so all of them end by `until`.
    async fn open_page(&mut self, until: Instant) -> Result<(), String> {
        let cdp = &self.cdp;
        let fail = |e: cdp::CdpError| match e {
            cdp::CdpError::NoReply { .. } => format!("{e} as it started"),
            e => format!("Chrome refused to set up: {e}"),
        };
        cdp.call(None, "Browser.getVersion", json!({}), until)
            .await
            .map_err(fail)?;
        let made = cdp
            .call(
                None,
                "Target.createBrowserContext",
                json!({
                    "proxyServer": format!("socks5://127.0.0.1:{}", self.proxy.page_port()),
                    // This Mac's too: Chrome resolves nothing itself.
                    "proxyBypassList": "<-loopback>",
                }),
                until,
            )
            .await
            .map_err(fail)?;
        let context = made["browserContextId"]
            .as_str()
            .ok_or("Chrome made no browser context")?;
        cdp.call(
            None,
            "Browser.setDownloadBehavior",
            json!({ "behavior": "deny", "eventsEnabled": true, "browserContextId": context }),
            until,
        )
        .await
        .map_err(fail)?;
        let target = cdp
            .call(
                None,
                "Target.createTarget",
                json!({ "url": "about:blank", "browserContextId": context }),
                until,
            )
            .await
            .map_err(fail)?;
        let attached = cdp
            .call(
                None,
                "Target.attachToTarget",
                json!({ "targetId": target["targetId"], "flatten": true }),
                until,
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
            "Log.enable",
            "Inspector.enable",
        ] {
            cdp.call(Some(&page), method, json!({}), until)
                .await
                .map_err(fail)?;
        }
        self.page = page;
        Ok(())
    }

    /// Why the page is gone, if it is: the page crashed or closed, or
    /// Chrome did. That Chrome closed is known as a call fails for it, not
    /// only once its last events have been taken in.
    fn gone(&self) -> Option<String> {
        let page = seen(&self.seen).gone.clone();
        page.or_else(|| self.cdp.closed().then(|| "The browser closed.".into()))
    }

    async fn run(&mut self, order: &Order<'_>, until: Instant) -> Done {
        self.until = until;
        // Nothing the bot does from here reaches what's been cut.
        self.gate.settled().await;
        let reads_page = !matches!(
            order.command,
            BrowserCommand::Step(Step::Goto(_))
                | BrowserCommand::Viewport { .. }
                | BrowserCommand::Console
        );
        if reads_page && !self.has_page {
            return Done::said(false, NO_PAGE);
        }
        self.has_page |= matches!(order.command, BrowserCommand::Step(Step::Goto(_)));
        let mut done = page::run(self, order).await;
        // Whatever the page reached before now could be in what the bot is
        // told; the run reads it, and from now on the page reaches only
        // this Mac.
        done.outside = self.gate.read();
        let kept = self.gate.take_refused();
        if !kept.is_empty() {
            let hosts: Vec<_> = kept.into_iter().collect();
            let _ = write!(
                done.text,
                "\nForge kept the page from reaching {}: this run has read untrusted content, \
                 so its browser reaches only localhost. `pixelbots browser goto` an address to be \
                 asked about opening it.",
                hosts.join(", ")
            );
        }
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

/// Take in the browser's events until it closes.
async fn listen(
    mut events: tokio::sync::mpsc::UnboundedReceiver<Event>,
    cdp: Arc<Cdp>,
    shared: Shared,
) {
    while let Some(e) = events.recv().await {
        let session = e.session.as_deref();
        match e.method.as_str() {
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
