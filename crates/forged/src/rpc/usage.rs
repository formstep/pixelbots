//! `usage.*` (spec §14.2): what the factory's runs used today and this
//! week, on this Mac's days, and how much of your subscription's limits is
//! used on the whole Mac.

use super::{Failure, host, loaded, wire};
use crate::daemon::Daemon;
use crate::limits::{Limit, Limits};
use forge_proto::{
    LimitsRead, ProviderLimits, UsageLimit, UsageLimits, UsageSummary, UsageSummaryParams, Used,
    UsedBy, UsedInDay, UsedOnCard,
};
use forge_store::usage;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, Zoned};
use std::sync::Arc;

/// What was last read of the limits, at once: a read that's due goes on in
/// the background.
pub fn limits(daemon: &Arc<Daemon>) -> UsageLimits {
    let kept = Limits::look(daemon);
    let limit = |limit: Limit| UsageLimit {
        name: limit.name,
        percent: limit.percent,
        resets_at_ms: limit.resets_at_ms,
    };
    UsageLimits {
        providers: vec![ProviderLimits {
            name: "Claude".into(),
            read: kept.read.map(|read| LimitsRead {
                at_ms: read.at_ms,
                limits: read.limits.into_iter().map(limit).collect(),
            }),
            unread: kept.unread.map(|why| why.to_string()),
        }],
    }
}

/// What a project's runs used, or every project's. The day's budget is the
/// factory's either way.
pub async fn summary(daemon: &Daemon, p: UsageSummaryParams) -> Result<UsageSummary, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    if let Some(project) = &p.project
        && host.projects().get(project).is_none()
    {
        return Err(Failure::not_found(format!(
            "there's no project `{project}`"
        )));
    }
    let daily_tokens = loaded(&host)?.factory.forge.budgets.daily_tokens;
    let days = this_week(daemon.now_ms(), &daemon.cfg.here.zone);
    let summary = host.store.read(move |c| {
        let of = p.project.as_deref();
        let day = |[from_ms, to_ms]: [i64; 2]| {
            let used = used(usage::between(c, of, from_ms, to_ms)?);
            Ok::<_, forge_store::StoreError>(UsedInDay { from_ms, used })
        };
        let week = days.into_iter().map(day).collect::<Result<Vec<_>, _>>()?;
        let today = week.last().map_or(0, |day| day.from_ms);
        let by_bot = usage::by_bot(c, of, today)?.into_iter();
        let by_start = usage::by_routine(c, of, today)?.into_iter();
        let by_card = usage::by_card(c, of, today)?.into_iter();
        let (asks, answered_in_ms) = usage::asks(c, of, today)?;
        let by = |(name, spent)| UsedBy {
            name,
            used: used(spent),
        };
        Ok(UsageSummary {
            daily_tokens,
            today: week.last().map(|day| day.used).unwrap_or_default(),
            by_bot: by_bot.map(|(bot, used)| by((Some(bot), used))).collect(),
            by_start: by_start.map(by).collect(),
            by_card: by_card
                .map(|((card, title), spent)| UsedOnCard {
                    card: card.map(wire),
                    title,
                    used: used(spent),
                })
                .collect(),
            week,
            failed: usage::failed(c, of, today)?,
            asks,
            answered_in_ms,
        })
    });
    Ok(summary.await?)
}

fn used(used: usage::Used) -> Used {
    Used {
        tokens: wire(used.tokens),
        runs: used.runs,
    }
}

/// This week's days until now, each from when it began to when the next
/// does, Monday first.
fn this_week(now_ms: i64, zone: &TimeZone) -> Vec<[i64; 2]> {
    let now = Timestamp::from_millisecond(now_ms).unwrap_or_default();
    let today = now.to_zoned(zone.clone());
    let since_monday = i64::from(today.weekday().to_monday_zero_offset());
    let began = |ago: i64| {
        let day = today.checked_sub(ago.days()).ok();
        let day = day.and_then(|day: Zoned| day.start_of_day().ok());
        day.map(|day| day.timestamp().as_millisecond())
    };
    (0..=since_monday)
        .rev()
        .filter_map(|ago| Some([began(ago)?, began(ago - 1)?]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_week_goes_from_monday_to_today_by_the_macs_own_days() {
        let zone = TimeZone::get("Europe/Berlin").expect("a zone");
        let at = |text: &str| {
            let at: Zoned = format!("{text}[Europe/Berlin]").parse().expect(text);
            at.timestamp().as_millisecond()
        };
        // A Thursday, soon after midnight there and still Wednesday in UTC.
        let week = this_week(at("2026-12-24T00:30"), &zone);
        let days = ["21", "22", "23", "24", "25"].map(|d| at(&format!("2026-12-{d}T00:00")));
        let expected: Vec<[i64; 2]> = days.windows(2).map(|d| [d[0], d[1]]).collect();
        assert_eq!(week, expected);
        assert_eq!(this_week(at("2026-12-21T09:00"), &zone).len(), 1);
        // The Sunday the clocks went back has 25 hours.
        let sunday = this_week(at("2026-10-25T23:59"), &zone);
        assert_eq!(sunday.len(), 7);
        assert_eq!(sunday[6][1] - sunday[6][0], 25 * 3_600_000);
    }
}
