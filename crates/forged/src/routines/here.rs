//! This Mac, as routines see it: its name, its clock and where it is.

use crate::platform::process;
use forge_core::routine::{Routine, Trigger};
use forge_core::{Clock, SystemClock};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::sync::Arc;
use std::time::Duration;

/// How often forged looks at what happened.
const LOOKS_EVERY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct Here {
    /// This Mac's name, by which a factory says it runs its routines
    /// (`[routines] host` in `forge.toml`).
    pub name: Option<String>,
    pub clock: Arc<dyn Clock>,
    /// Schedules are in this zone's wall-clock time.
    pub zone: TimeZone,
    pub looks_every: Duration,
}

impl Default for Here {
    fn default() -> Self {
        Self {
            name: name(),
            clock: Arc::new(SystemClock),
            zone: TimeZone::system(),
            looks_every: LOOKS_EVERY,
        }
    }
}

impl Here {
    /// Whether this is the Mac `host` names; no Mac is when it's not set.
    pub fn is(&self, host: Option<&str>) -> bool {
        match (&self.name, host) {
            (Some(name), Some(host)) => plain(name) == plain(host),
            _ => false,
        }
    }

    /// When the day of `now_ms` began here.
    pub fn day_began(&self, now_ms: i64) -> i64 {
        let now = Timestamp::from_millisecond(now_ms).unwrap_or_default();
        let day = now.to_zoned(self.zone.clone()).start_of_day();
        day.map_or(now_ms, |day| day.timestamp().as_millisecond())
    }

    /// When the schedule of `routine` next starts it after `now_ms`; `None`
    /// for one that something else starts.
    pub fn next(&self, routine: &Routine, now_ms: i64) -> Option<i64> {
        let Trigger::Schedule(schedule) = &routine.trigger else {
            return None;
        };
        let now = Timestamp::from_millisecond(now_ms).ok()?;
        let next = schedule.next(now, &self.zone)?;
        Some(next.timestamp().as_millisecond())
    }
}

/// A name as it's compared: in any case, with or without `.local`.
fn plain(name: &str) -> String {
    let name = name.trim().to_lowercase();
    name.strip_suffix(".local").unwrap_or(&name).to_string()
}

/// This Mac's name on the local network, as `scutil --get LocalHostName`
/// and the Sharing settings show it. The other one, `hostname`, changes
/// with the network.
fn name() -> Option<String> {
    let mut cmd = std::process::Command::new("/usr/sbin/scutil");
    let said = process::output_blocking(cmd.args(["--get", "LocalHostName"]))
        .ok()
        .filter(|out| out.status.success())?;
    let name = String::from_utf8_lossy(&said.stdout).trim().to_string();
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_mac_a_factory_names_is_its_host() {
        let named = |name: Option<&str>| Here {
            name: name.map(Into::into),
            ..Here::default()
        };
        for (host, is) in [
            (Some("Erik-MBP"), true),
            (Some("erik-mbp"), true),
            (Some("erik-mbp.local"), true),
            (Some("erik-mbp-2"), false),
            (Some("mbp"), false),
            (Some(""), false),
            (None, false),
        ] {
            assert_eq!(named(Some("Erik-MBP")).is(host), is, "{host:?}");
        }
        assert!(!named(None).is(None), "neither has a name");
        assert!(!named(None).is(Some("")));
    }
}
