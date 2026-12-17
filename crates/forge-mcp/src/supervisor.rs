//! The servers forged keeps running: one instance of each server for its
//! factory's runs to share, or one per run for a server that keeps state
//! (spec §11). An instance starts when it's first used, starts again after
//! it stops, waiting longer each time it keeps stopping.

use crate::McpError;
use crate::connection::{Connection, Transport};
use crate::stderr::Clear;
use crate::tool::{Called, Tool};
use rmcp::model::JsonObject;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::OwnedMutexGuard;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

/// The longest wait before a server that keeps stopping is started again.
const MAX_BACKOFF: Duration = Duration::from_secs(60);

/// How long whoever stops a server waits for refreshes of its sign-in: the
/// SDK gives a request of one 30 s.
const REFRESHED_WITHIN: Duration = Duration::from_secs(40);

/// Which instance of a server.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Instance {
    /// The server's id, unique among its factory's servers.
    pub server: String,
    /// The factory it belongs to.
    pub factory: String,
    /// The run it's kept for, or `None` for the one its factory's runs
    /// share.
    pub run: Option<String>,
}

/// How long a server has to start and to list its tools.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub start: Duration,
    pub list: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            start: Duration::from_secs(30),
            list: Duration::from_secs(30),
        }
    }
}

/// What's known of an instance now, for `/doctor` and `forge mcp servers`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Status {
    pub running: bool,
    /// A local server's process id.
    pub pid: Option<u32>,
    /// How many tools it listed last.
    pub tools: Option<usize>,
    /// Why it last failed, if it did since it last worked.
    pub last_error: Option<String>,
}

#[derive(Debug, Default)]
struct Slot {
    connection: Option<Arc<Connection>>,
    /// Refreshes of its sign-in under way, for any of its connections, the
    /// ones that never opened included.
    refreshes: TaskTracker,
    /// How it was started, so a change to it starts it again.
    transport: Option<Transport>,
    /// How many tools it listed last.
    tools: Option<usize>,
    /// Failures since it last worked.
    failures: u32,
    /// When it may be started again after failing.
    retry_at: Option<Instant>,
    last_error: Option<String>,
}

impl Slot {
    /// An open connection made as `transport` says: the one there is, or a
    /// new one unless the last attempt failed too recently. `cut` cuts its
    /// start short.
    async fn ready(
        &mut self,
        transport: &Transport,
        limits: Limits,
        clear: &Clear,
        cut: &CancellationToken,
    ) -> Result<Arc<Connection>, McpError> {
        if self.transport.as_ref() != Some(transport) {
            self.stop().await;
            self.transport = Some(transport.clone());
            self.failures = 0;
            self.retry_at = None;
        }
        if let Some(c) = &self.connection
            && c.closed()
        {
            let stderr = c.stderr();
            let why = if stderr.is_empty() {
                "it stopped".to_string()
            } else {
                format!("it stopped; it said: {}", stderr.join(" / "))
            };
            self.stop().await;
            self.failed(why);
        }
        if let Some(c) = &self.connection {
            return Ok(Arc::clone(c));
        }
        if let Some(at) = self.retry_at
            && Instant::now() < at
        {
            return Err(McpError::Down {
                why: self.last_error.clone().unwrap_or_default(),
                retry_in: at - Instant::now(),
            });
        }
        let opened = tokio::select! {
            biased;
            () = cut.cancelled() => return Err(McpError::Stopped),
            opened = Connection::open(transport, limits.start, &self.refreshes, clear) => opened,
        };
        match opened {
            Ok(c) => {
                let c = Arc::new(c);
                self.connection = Some(Arc::clone(&c));
                Ok(c)
            }
            Err(e) => {
                self.failed(e.to_string());
                Err(e)
            }
        }
    }

    fn failed(&mut self, why: String) {
        self.failures = self.failures.saturating_add(1);
        let exponent = self.failures.saturating_sub(1).min(6);
        let wait = Duration::from_secs(1 << exponent).min(MAX_BACKOFF);
        self.retry_at = Some(Instant::now() + wait);
        self.last_error = Some(why);
    }

    fn worked(&mut self) {
        self.failures = 0;
        self.retry_at = None;
        self.last_error = None;
    }

    /// Close its connection, and wait until every refresh of its sign-in is
    /// kept: a server may take a refresh token only once, so tokens that
    /// come after forged is gone would sign you out.
    async fn stop(&mut self) {
        self.tools = None;
        if let Some(c) = self.connection.take() {
            c.close().await;
        }
        let refreshes = std::mem::take(&mut self.refreshes);
        refreshes.close();
        let kept = tokio::time::timeout(REFRESHED_WITHIN, refreshes.wait()).await;
        if kept.is_err() {
            tracing::warn!("a sign-in wasn't refreshed within {REFRESHED_WITHIN:?}");
        }
    }
}

/// Note how a request over `connection` went; the slot, held, if that's
/// still its connection and it worked.
///
/// A server that stops fails every request it had: the first to get here
/// counts it, and the rest say nothing of the one that's started next.
async fn settle(
    slot: Arc<tokio::sync::Mutex<Slot>>,
    connection: &Arc<Connection>,
    failed: Option<&McpError>,
) -> Result<Option<OwnedMutexGuard<Slot>>, McpError> {
    let mut slot = slot.lock_owned().await;
    let current = slot.connection.as_ref();
    if !current.is_some_and(|c| Arc::ptr_eq(c, connection)) {
        return Ok(None);
    }
    match failed {
        None => {
            slot.worked();
            Ok(Some(slot))
        }
        // The server may still be fine.
        Some(McpError::TimedOut(_) | McpError::NotListed(_)) => Ok(None),
        Some(e) => {
            // The next use starts the server again, once it's waited.
            let why = e.to_string();
            whole(async move {
                slot.stop().await;
                slot.failed(why);
            })
            .await?;
            Ok(None)
        }
    }
}

/// Do `work`, which starts or stops a server whose slot it holds, in a task
/// of its own. Whoever asked for it may be given up meanwhile, as a run you
/// stop is, and a server left half started or half stopped would still be
/// sent requests once a stop that came after had returned.
async fn whole<R: Send + 'static>(
    work: impl Future<Output = R> + Send + 'static,
) -> Result<R, McpError> {
    tokio::spawn(work)
        .await
        .map_err(|e| McpError::Failed(e.to_string()))
}

/// What a server's transport was read under.
///
/// It counts how many times the server had been stopped as a whole
/// ([`Supervisor::stop_server`]), and its run's servers
/// ([`Supervisor::stop_run`]). A transport read before such a stop is stale,
/// and nothing is started with it: what it carries may have been taken back,
/// or the run it was for may be over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fence {
    server: u64,
    run: u64,
}

/// What is stopped as a whole.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Stopped {
    Server { factory: String, server: String },
    Run(String),
}

/// Every running server instance.
#[derive(Debug, Default)]
pub struct Supervisor {
    slots: Arc<Mutex<Slots>>,
    limits: Limits,
    clear: Clear,
}

#[derive(Debug, Default)]
struct Slots {
    open: HashMap<Instance, Arc<tokio::sync::Mutex<Slot>>>,
    /// How many times each was stopped.
    stops: HashMap<Stopped, u64>,
    /// Whether everything was stopped for good.
    over: bool,
}

impl Slots {
    fn fence(&self, instance: &Instance) -> Fence {
        let count = |stopped: &Stopped| self.stops.get(stopped).copied().unwrap_or(0);
        Fence {
            server: count(&Stopped::Server {
                factory: instance.factory.clone(),
                server: instance.server.clone(),
            }),
            run: instance
                .run
                .as_ref()
                .map_or(0, |run| count(&Stopped::Run(run.clone()))),
        }
    }
}

fn locked(slots: &Mutex<Slots>) -> MutexGuard<'_, Slots> {
    slots
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Supervisor {
    pub fn new(limits: Limits) -> Self {
        Self {
            limits,
            ..Self::default()
        }
    }

    /// A supervisor that shows what its servers write to stderr through
    /// `clear`.
    pub fn clearing(clear: Clear) -> Self {
        Self {
            clear,
            ..Self::default()
        }
    }

    fn slots(&self) -> MutexGuard<'_, Slots> {
        locked(&self.slots)
    }

    /// The fence to read `instance`'s transport under: take it first.
    pub fn fence(&self, instance: &Instance) -> Fence {
        self.slots().fence(instance)
    }

    fn slot(&self, instance: &Instance) -> Arc<tokio::sync::Mutex<Slot>> {
        Arc::clone(self.slots().open.entry(instance.clone()).or_default())
    }

    /// Fence off what was read before now for `stopped`. Done before its
    /// instances are stopped: one started after that is fenced off already.
    fn fence_off(&self, stopped: Stopped) {
        *self.slots().stops.entry(stopped).or_default() += 1;
    }

    /// `instance`'s slot and its open connection, unless its server or its
    /// run was stopped since `fence`, or everything was. The slot is held
    /// only meanwhile: what's asked of one instance runs side by side.
    ///
    /// That's checked once the slot is held, since whoever waited for it may have
    /// waited for the stop, and again once the connection is open, which can
    /// take a while.
    async fn ready(
        &self,
        instance: &Instance,
        transport: &Transport,
        fence: Fence,
    ) -> Result<(Arc<tokio::sync::Mutex<Slot>>, Arc<Connection>), McpError> {
        let fenced = || {
            let slots = self.slots();
            if !slots.over && slots.fence(instance) == fence {
                Ok(())
            } else {
                Err(McpError::Stopped)
            }
        };
        let mut slot = self.slot(instance).lock_owned().await;
        fenced()?;
        // A local server nobody waits for anymore is killed as it starts; a
        // remote one is first sent what it's being sent.
        let cut = CancellationToken::new();
        let local = matches!(transport, Transport::Stdio(_));
        let _waiting = local.then(|| cut.clone().drop_guard());
        let (transport, limits, clear) = (transport.clone(), self.limits, self.clear.clone());
        let (slot, connection) = whole(async move {
            let connection = slot.ready(&transport, limits, &clear, &cut).await;
            (slot, connection)
        })
        .await?;
        let connection = connection?;
        fenced()?;
        Ok((Arc::clone(OwnedMutexGuard::mutex(&slot)), connection))
    }

    /// The instance's tools as it lists them now, starting it if it isn't
    /// running. `transport` was read under `fence`.
    ///
    /// They're listed each time: not every server says when they change,
    /// and you OK'd a tool as it was described.
    pub async fn tools(
        &self,
        instance: &Instance,
        transport: &Transport,
        fence: Fence,
    ) -> Result<Vec<Tool>, McpError> {
        let (slot, connection) = self.ready(instance, transport, fence).await?;
        let listed = connection.tools(self.limits.list).await;
        let slot = settle(slot, &connection, listed.as_ref().err()).await?;
        let listed = listed?;
        if let Some(mut slot) = slot {
            slot.tools = Some(listed.len());
        }
        Ok(listed)
    }

    /// Call `tool` on the instance, starting it if it isn't running.
    /// `transport` was read under `fence`.
    pub async fn call(
        &self,
        instance: &Instance,
        transport: &Transport,
        fence: Fence,
        tool: &str,
        arguments: JsonObject,
        limit: Duration,
    ) -> Result<Called, McpError> {
        let (slot, connection) = self.ready(instance, transport, fence).await?;
        let called = connection.call(tool, arguments, limit).await;
        settle(slot, &connection, called.as_ref().err()).await?;
        called
    }

    /// What's known of the instance now; nothing of one not used since it
    /// was stopped.
    pub async fn status(&self, instance: &Instance) -> Status {
        let Some(slot) = self.slots().open.get(instance).cloned() else {
            return Status::default();
        };
        let slot = slot.lock().await;
        let open = slot.connection.as_ref().filter(|c| !c.closed());
        Status {
            running: open.is_some(),
            pid: open.and_then(|c| c.pid()),
            tools: slot.tools,
            last_error: slot.last_error.clone(),
        }
    }

    /// Stop the instances that match, side by side (one can take a while),
    /// and forget each as it's stopped, unless someone has asked for it
    /// since. Whoever else stops one meanwhile returns only once it's
    /// stopped too.
    async fn stop_where(&self, matches: impl Fn(&Instance) -> bool) {
        let stopping: Vec<_> = {
            let slots = self.slots();
            let matching = slots.open.iter().filter(|(i, _)| matches(i));
            matching
                .map(|(i, slot)| (i.clone(), Arc::clone(slot)))
                .collect()
        };
        // All begin now, and go on if whoever asked is given up.
        let stops: Vec<_> = stopping
            .into_iter()
            .map(|(instance, slot)| {
                let slots = Arc::clone(&self.slots);
                tokio::spawn(async move {
                    let mut slot = slot.lock_owned().await;
                    slot.stop().await;
                    *slot = Slot::default();
                    // Two have it when nobody waits for it: this, and the
                    // slots, which nobody can ask meanwhile.
                    let mut slots = locked(&slots);
                    if Arc::strong_count(OwnedMutexGuard::mutex(&slot)) == 2 {
                        slots.open.remove(&instance);
                    }
                })
            })
            .collect();
        for stop in stops {
            if let Err(e) = stop.await {
                tracing::warn!(error = %e, "a server wasn't stopped");
            }
        }
    }

    /// Stop a run's own instances: the run has ended, or waits to go on. A
    /// transport read for one before now starts nothing.
    pub async fn stop_run(&self, run: &str) {
        self.fence_off(Stopped::Run(run.to_string()));
        self.stop_where(|i| i.run.as_deref() == Some(run)).await;
    }

    /// Stop a server's every instance in a factory: it changed, or you
    /// signed out of it. A transport read for it before now starts nothing.
    pub async fn stop_server(&self, factory: &str, server: &str) {
        self.fence_off(Stopped::Server {
            factory: factory.to_string(),
            server: server.to_string(),
        });
        self.stop_where(|i| i.factory == factory && i.server == server)
            .await;
    }

    /// Stop everything for good: forged is stopping. What waited for a
    /// server meanwhile starts nothing.
    pub async fn stop_all(&self) {
        self.slots().over = true;
        self.stop_where(|_| true).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_stopped_runs_servers_are_forgotten_unless_asked_for_since() {
        let supervisor = Supervisor::default();
        let of = |run: &str| Instance {
            factory: "acme".into(),
            server: "docs".into(),
            run: Some(run.into()),
        };
        let known = || {
            let slots = supervisor.slots();
            let mut runs: Vec<_> = slots.open.keys().filter_map(|i| i.run.clone()).collect();
            runs.sort();
            runs
        };
        let asked_for = supervisor.slot(&of("r1"));
        drop(supervisor.slot(&of("r2")));
        assert_eq!(known(), ["r1", "r2"]);
        supervisor.stop_run("r1").await;
        assert_eq!(known(), ["r1", "r2"], "someone has it");
        drop(asked_for);
        supervisor.stop_run("r1").await;
        assert_eq!(known(), ["r2"]);
        supervisor.status(&of("r1")).await;
        assert_eq!(known(), ["r2"], "looking isn't using");
    }
}
