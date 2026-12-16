//! The servers forged keeps running: one instance of each server for its
//! factory's runs to share, or one per run for a server that keeps state
//! (spec §11). An instance starts when it's first used, starts again after
//! it stops, waiting longer each time it keeps stopping, and keeps its tools
//! until the server says they changed.

use crate::McpError;
use crate::connection::{Connection, Transport};
use crate::tool::{Called, Tool};
use rmcp::model::JsonObject;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// The longest wait before a server that keeps stopping is started again.
const MAX_BACKOFF: Duration = Duration::from_secs(60);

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
    /// How it was started, so a change to it starts it again.
    transport: Option<Transport>,
    tools: Option<Vec<Tool>>,
    /// Failures since it last worked.
    failures: u32,
    /// When it may be started again after failing.
    retry_at: Option<Instant>,
    last_error: Option<String>,
}

impl Slot {
    /// An open connection made as `transport` says: the one there is, or a
    /// new one unless the last attempt failed too recently.
    async fn ready(
        &mut self,
        transport: &Transport,
        limits: Limits,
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
        match Connection::open(transport, limits.start).await {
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

    async fn stop(&mut self) {
        self.tools = None;
        if let Some(c) = self.connection.take() {
            c.close().await;
        }
    }
}

/// Every running server instance.
#[derive(Debug, Default)]
pub struct Supervisor {
    slots: Mutex<HashMap<Instance, Arc<tokio::sync::Mutex<Slot>>>>,
    limits: Limits,
}

impl Supervisor {
    pub fn new(limits: Limits) -> Self {
        Self {
            slots: Mutex::default(),
            limits,
        }
    }

    fn slot(&self, instance: &Instance) -> Arc<tokio::sync::Mutex<Slot>> {
        let mut slots = self
            .slots
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(slots.entry(instance.clone()).or_default())
    }

    /// The instance's tools: the ones listed last, unless the server said
    /// they changed, starting it if it isn't running.
    pub async fn tools(
        &self,
        instance: &Instance,
        transport: &Transport,
    ) -> Result<Vec<Tool>, McpError> {
        let slot = self.slot(instance);
        let mut slot = slot.lock().await;
        let connection = slot.ready(transport, self.limits).await?;
        if let Some(tools) = &slot.tools
            && !connection.tools_changed()
        {
            return Ok(tools.clone());
        }
        match connection.tools(self.limits.list).await {
            Ok(tools) => {
                slot.tools = Some(tools.clone());
                slot.worked();
                Ok(tools)
            }
            Err(e) => {
                slot.failed(e.to_string());
                Err(e)
            }
        }
    }

    /// Call `tool` on the instance, starting it if it isn't running. Calls
    /// to one instance run side by side; the instance is held only while
    /// it's made ready.
    pub async fn call(
        &self,
        instance: &Instance,
        transport: &Transport,
        tool: &str,
        arguments: JsonObject,
        limit: Duration,
    ) -> Result<Called, McpError> {
        let slot = self.slot(instance);
        let connection = slot.lock().await.ready(transport, self.limits).await?;
        let called = connection.call(tool, arguments, limit).await;
        let mut slot = slot.lock().await;
        match &called {
            Ok(_) => slot.worked(),
            // Past its time the server may still be fine.
            Err(McpError::TimedOut(_)) => {}
            Err(e) => {
                // The connection it failed on is done with; the next use
                // starts the server again, once it's waited.
                if slot
                    .connection
                    .as_ref()
                    .is_some_and(|c| Arc::ptr_eq(c, &connection))
                {
                    slot.stop().await;
                }
                slot.failed(e.to_string());
            }
        }
        called
    }

    /// What's known of the instance now.
    pub async fn status(&self, instance: &Instance) -> Status {
        let slot = self.slot(instance);
        let slot = slot.lock().await;
        let open = slot.connection.as_ref().filter(|c| !c.closed());
        Status {
            running: open.is_some(),
            pid: open.and_then(|c| c.pid()),
            tools: slot.tools.as_ref().map(Vec::len),
            last_error: slot.last_error.clone(),
        }
    }

    /// Stop the instances that match, and forget them.
    async fn stop_where(&self, matches: impl Fn(&Instance) -> bool) {
        let stopped: Vec<_> = {
            let mut slots = self
                .slots
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let keys: Vec<Instance> = slots.keys().filter(|i| matches(i)).cloned().collect();
            keys.iter().filter_map(|k| slots.remove(k)).collect()
        };
        for slot in stopped {
            slot.lock().await.stop().await;
        }
    }

    /// Stop one instance.
    pub async fn stop(&self, instance: &Instance) {
        self.stop_where(|i| i == instance).await;
    }

    /// Stop a run's own instances: the run has ended.
    pub async fn stop_run(&self, run: &str) {
        self.stop_where(|i| i.run.as_deref() == Some(run)).await;
    }

    /// Stop a server's every instance in a factory: it changed, or you
    /// signed out of it.
    pub async fn stop_server(&self, factory: &str, server: &str) {
        self.stop_where(|i| i.factory == factory && i.server == server)
            .await;
    }

    /// Stop everything: forged is stopping.
    pub async fn stop_all(&self) {
        self.stop_where(|_| true).await;
    }
}
