//! How much of your `ChatGPT` plan's limits Codex has used: what its
//! app-server says when it's asked for just that. No thread is started, so
//! no model, tool or MCP server is there.
//!
//! The answer is input from outside, read as Claude's is ([`super::report`]):
//! whole or not at all, its words marked and cut. Your account, plan and
//! credits, which it also has, go nowhere.

use super::report::{self, Limit, MOST, Odd};
use crate::runs::codex::{self, Wire};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};

/// The most of its output that's read. An answer is a few thousand bytes.
const MOST_SAID: u64 = 1024 * 1024;

/// The limits every use of Codex counts against, whose name isn't said.
const ORDINARY: &str = "codex";

/// Why the limits can't be read, in Forge's own words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Unread {
    #[error("Codex can't be started")]
    NotStarted,
    #[error("Codex didn't answer in time")]
    Late,
    #[error("Codex stopped without an answer")]
    NoAnswer,
    #[error("Codex gave an answer Forge doesn't know")]
    Odd,
}

/// Start an app-server in `dir`, which is emptied first, read your limits
/// from it `within` a time, and end it. None if Codex isn't signed in with
/// `ChatGPT`; `signed_in` is told as soon as it's known that it is.
pub async fn read(
    program: &Path,
    dir: &Path,
    login: &BTreeMap<String, String>,
    within: Duration,
    signed_in: impl FnOnce(),
) -> Result<Option<Vec<Limit>>, Unread> {
    let started = super::empty(dir).and_then(|()| codex::start(program, dir, login));
    let (process, input, output) = started.map_err(|error| {
        tracing::warn!(%error, "codex can't be started");
        Unread::NotStarted
    })?;
    let mut wire = Wire::new(input, output.take(MOST_SAID));
    let answer = tokio::time::timeout(within, ask(&mut wire, signed_in)).await;
    // Its answer counts, not how it ended: Forge may have killed it.
    let _ = process.end().await;
    match answer {
        Err(_elapsed) => Err(Unread::Late),
        // What went wrong may name your account.
        Ok(Err(_said)) => Err(Unread::NoAnswer),
        Ok(Ok(None)) => Ok(None),
        Ok(Ok(Some(said))) => limits(&said).map(Some).map_err(|Odd| Unread::Odd),
    }
}

async fn ask<W: AsyncWrite + Unpin, R: AsyncRead + Unpin>(
    wire: &mut Wire<W, R>,
    signed_in: impl FnOnce(),
) -> io::Result<Option<Value>> {
    if !wire.is_signed_in().await? {
        return Ok(None);
    }
    signed_in();
    let only = json!({ "excludeResetCreditDetails": true });
    let said = wire.request(3, "account/rateLimits/read", only).await?;
    Ok(Some(said))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Said {
    #[serde(rename = "rateLimits")]
    ordinary: Bucket,
    /// Each of them, by its id. An older Codex has only the one above.
    #[serde(rename = "rateLimitsByLimitId")]
    by_id: Option<BTreeMap<String, Bucket>>,
}

/// What some of your use counts against.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Bucket {
    limit_name: Option<String>,
    primary: Option<Window>,
    secondary: Option<Window>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Window {
    used_percent: f64,
    #[serde(rename = "windowDurationMins")]
    minutes: Option<u64>,
    /// In seconds.
    resets_at: Option<i64>,
}

/// The limits in an answer, the ones all use counts against first.
fn limits(said: &Value) -> Result<Vec<Limit>, Odd> {
    let said = Said::deserialize(said).map_err(|_odd| Odd)?;
    let mut buckets = said.by_id.unwrap_or_default();
    let ordinary = buckets.remove(ORDINARY).unwrap_or(said.ordinary);
    let mut limits = of(&ordinary, None)?;
    for (id, bucket) in &buckets {
        let name = bucket.limit_name.as_deref().unwrap_or(id);
        limits.extend(of(bucket, Some(&report::word(name)?))?);
    }
    if limits.len() > MOST {
        return Err(Odd);
    }
    Ok(limits)
}

fn of(bucket: &Bucket, whose: Option<&str>) -> Result<Vec<Limit>, Odd> {
    let windows = [&bucket.primary, &bucket.secondary];
    let limit = |window: &Window| {
        let every = every(window.minutes);
        let resets_at_ms = window.resets_at.map(|s| s.checked_mul(1000).ok_or(Odd));
        Ok(Limit {
            name: whose.map_or(every.clone(), |whose| format!("{every}, {whose}")),
            percent: report::percent(window.used_percent)?,
            resets_at_ms: resets_at_ms.transpose()?,
        })
    };
    windows.into_iter().flatten().map(limit).collect()
}

/// What a limit over so many minutes is called.
fn every(minutes: Option<u64>) -> String {
    const HOUR: u64 = 60;
    const DAY: u64 = 24 * HOUR;
    match minutes {
        None | Some(0) => "limit".into(),
        Some(m) if m == 7 * DAY => "week".into(),
        Some(DAY) => "day".into(),
        Some(m) if m % DAY == 0 => format!("{} days", m / DAY),
        Some(HOUR) => "hour".into(),
        Some(m) if m % HOUR == 0 => format!("{} hours", m / HOUR),
        Some(m) => format!("{m} minutes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(used: &Value, minutes: &Value, resets: &Value) -> Value {
        json!({ "usedPercent": used, "windowDurationMins": minutes, "resetsAt": resets })
    }

    fn bucket(name: &Value, primary: &Value, secondary: &Value) -> Value {
        json!({ "limitId": "x", "limitName": name, "primary": primary, "secondary": secondary,
            "credits": { "hasCredits": true, "unlimited": false, "balance": "12.50" },
            "planType": "pro" })
    }

    fn shown(said: &Value) -> Result<Vec<(String, u32, Option<i64>)>, Odd> {
        let limits = limits(said)?.into_iter();
        Ok(limits
            .map(|l| (l.name, l.percent, l.resets_at_ms))
            .collect())
    }

    /// As codex-cli 0.180.0's own schema has them.
    #[test]
    fn each_limit_goes_by_how_long_it_counts_and_whose_it_is() {
        let ordinary = bucket(
            &json!(null),
            &window(&json!(12), &json!(300), &json!(1_798_243_200)),
            &window(&json!(99.6), &json!(10_080), &json!(null)),
        );
        let other = bucket(
            &json!("GPT-6_Spark"),
            &window(&json!(3), &json!(60), &json!(null)),
            &json!(null),
        );
        let said = json!({ "rateLimits": ordinary, "accountId": "me",
            "rateLimitsByLimitId": { "a_first": other, "codex": ordinary } });
        assert_eq!(
            shown(&said),
            Ok(vec![
                ("5 hours".into(), 12, Some(1_798_243_200_000)),
                ("week".into(), 99, None),
                ("hour, GPT-6 Spark".into(), 3, None),
            ])
        );
        // An older Codex has only the one.
        let said = json!({ "rateLimits": ordinary });
        assert_eq!(shown(&said).map(|all| all.len()), Ok(2));
        // Another's never stands without its name.
        let mut nameless = other;
        nameless["limitName"] = json!(null);
        let said = json!({ "rateLimits": bucket(&json!(null), &json!(null), &json!(null)),
            "rateLimitsByLimitId": { "spark_x": nameless } });
        assert_eq!(shown(&said), Ok(vec![("hour, spark x".into(), 3, None)]));
    }

    #[test]
    fn how_long_a_limit_counts_is_said_in_the_largest_unit_it_fills() {
        for (minutes, says) in [
            (None, "limit"),
            (Some(0), "limit"),
            (Some(45), "45 minutes"),
            (Some(60), "hour"),
            (Some(300), "5 hours"),
            (Some(1_440), "day"),
            (Some(10_080), "week"),
            (Some(43_200), "30 days"),
        ] {
            assert_eq!(every(minutes), says, "{minutes:?}");
        }
    }

    #[test]
    fn no_limits_are_no_error() {
        let none = bucket(&json!(null), &json!(null), &json!(null));
        assert_eq!(shown(&json!({ "rateLimits": none })), Ok(Vec::new()));
    }

    /// One odd limit and none is shown: a list that lacks one would say
    /// there's more left than there is.
    #[test]
    fn a_changed_or_odd_answer_isnt_read_in_part() {
        let good = window(&json!(1), &json!(300), &json!(null));
        let with = |primary: Value| json!({ "rateLimits": bucket(&json!(null), &good, &primary) });
        let named = |name: Value| {
            json!({ "rateLimits": bucket(&json!(null), &good, &json!(null)),
                "rateLimitsByLimitId": { "a": bucket(&name, &good, &json!(null)) } })
        };
        let many: BTreeMap<_, _> = (0..=MOST)
            .map(|n| (n.to_string(), bucket(&json!("a"), &good, &json!(null))))
            .collect();
        for odd in [
            json!(null),
            json!({}),
            json!({ "rateLimits": null }),
            json!({ "rateLimits": 3 }),
            with(json!("12%")),
            with(json!({ "windowDurationMins": 300 })),
            with(window(&json!("12"), &json!(300), &json!(null))),
            with(window(&json!(-1), &json!(300), &json!(null))),
            with(window(&json!(1e300), &json!(300), &json!(null))),
            with(window(&json!(1), &json!(-300), &json!(null))),
            with(window(&json!(1), &json!(300), &json!("tuesday"))),
            with(window(&json!(1), &json!(300), &json!(i64::MAX))),
            named(json!(3)),
            named(json!(" ")),
            json!({ "rateLimits": bucket(&json!(null), &good, &json!(null)),
                "rateLimitsByLimitId": many }),
        ] {
            assert_eq!(shown(&odd), Err(Odd), "{odd}");
        }
    }
}
