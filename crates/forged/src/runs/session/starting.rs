//! A Claude Code that says nothing after it was started (card #81): the
//! run waits, you're told, and it goes on once Claude Code does.
//!
//! macOS holds a program at its start while it asks you about it, as it may
//! after an update: the process is there, takes no processor time and
//! writes nothing. The session isn't ended for that, since it goes on by
//! itself once you've answered, and another would be held the same way.

use super::Agent;
use crate::host::post_notice;
use crate::platform::notify::Notice;
use forge_core::run::{RunStatus, WaitReason};
use forge_store::{StoreError, runs};
use std::sync::Arc;
use tokio::time::Instant;

/// A session that has said nothing yet.
#[derive(Debug)]
pub(super) struct Starting {
    since: Instant,
    /// The run waits for it, and you were told.
    told: bool,
}

impl Starting {
    pub(super) fn now() -> Self {
        Self {
            since: Instant::now(),
            told: false,
        }
    }
}

impl Agent {
    /// Wait until `starting` has taken too long; for ever if it's over, or
    /// said already.
    pub(super) fn late(
        &self,
        starting: Option<&Starting>,
    ) -> impl Future<Output = ()> + Send + use<> {
        let at = starting
            .filter(|starting| !starting.told)
            .map(|starting| starting.since + self.daemon.cfg.starts_within);
        async move {
            match at {
                Some(at) => tokio::time::sleep_until(at).await,
                None => std::future::pending().await,
            }
        }
    }

    /// It has taken too long: the run waits for it, and you're told. It
    /// keeps its slots: it goes on at any moment.
    pub(super) async fn not_starting(
        &self,
        starting: Option<&mut Starting>,
    ) -> Result<(), StoreError> {
        let Some(starting) = starting else {
            return Ok(());
        };
        starting.told = true;
        let (run_id, channel) = (self.run.id.clone(), self.run.channel.clone());
        let notice_id = self.daemon.ids.new_uuid().to_string();
        let text = format!(
            "Run #{} waits: Claude Code was started {} seconds ago and has said nothing. macOS \
             may be asking you about it, in a window of its own, as it can after an update of \
             Claude Code. The run goes on by itself once Claude Code starts.",
            self.run.number,
            starting.since.elapsed().as_secs()
        );
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                let why = Some(WaitReason::Start);
                runs::set_status(tx, &run_id, RunStatus::Waiting, why, None)?;
                post_notice(tx, &notice_id, &channel, &text, Some(&run_id))
            })
            .await?;
        tracing::warn!(run = self.run.number, "Claude Code says nothing");
        let notice = Notice {
            title: "Claude Code doesn't start".into(),
            subtitle: self.host.id.clone(),
            body: format!(
                "{} waits for it. Look for a window in which macOS asks you about it.",
                self.run.bot
            ),
        };
        let (daemon, factory) = (Arc::clone(&self.daemon), self.host.id.clone());
        // macOS may take a while to show it.
        self.daemon.in_background(async move {
            if let Err(e) = daemon.cfg.notices.show(notice).await {
                tracing::warn!(factory, error = %e, "a notification wasn't shown");
            }
        });
        Ok(())
    }

    /// It said something: a run that waited for it goes on.
    pub(super) async fn has_started(&mut self, starting: Starting) -> Result<(), StoreError> {
        self.never_ran(&starting);
        if !starting.told {
            return Ok(());
        }
        let run_id = self.run.id.clone();
        self.host
            .write(self.daemon.now_ms(), move |tx| {
                runs::set_status(tx, &run_id, RunStatus::Running, None, None).map(drop)
            })
            .await
    }

    /// The run did nothing while it waited for its session to start, so
    /// that time doesn't count towards its budget.
    pub(super) fn never_ran(&mut self, starting: &Starting) {
        self.held += starting.since.elapsed();
    }
}
