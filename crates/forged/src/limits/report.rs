//! What Claude Code's answer to `/usage` says of the subscription's limits.
//!
//! The answer is input from outside, in a shape Claude Code calls
//! experimental: one that isn't as expected is refused whole, never read in
//! part, and its words are marked and cut. It also names what the session
//! cost, extra credits and more; none of that is looked at.

use forge_core::text::{in_a_line, start};
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::Value;

/// The most limits an answer may have. Claude Code gives three.
pub const MOST: usize = 20;

/// The most characters of a word from the answer.
const WORD: usize = 40;

/// The most a limit can be used, in percent. Over 100 is one that was
/// passed; far over is no percent.
const MOST_USED: f64 = 1000.0;

/// One limit, in words of Forge's where it knows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Limit {
    pub name: String,
    pub percent: u32,
    pub resets_at_ms: Option<i64>,
}

/// The answer isn't one Forge can read.
#[derive(Debug, PartialEq, Eq)]
pub struct Odd;

#[derive(Deserialize)]
struct Row {
    kind: String,
    percent: f64,
    resets_at: Option<String>,
    scope: Option<Scope>,
}

/// What of your use a limit counts, if not all.
#[derive(Deserialize)]
struct Scope {
    model: Option<Model>,
}

#[derive(Deserialize)]
struct Model {
    display_name: Option<String>,
}

/// The limits in `event`, the answer as Claude Code's output has it; none
/// if it says there are none.
pub fn limits(event: &Value) -> Result<Vec<Limit>, Odd> {
    let limits = event
        .pointer("/usage_report/rate_limits/limits")
        .ok_or(Odd)?;
    if limits.is_null() {
        return Ok(Vec::new());
    }
    let rows = limits.as_array().filter(|rows| rows.len() <= MOST);
    rows.ok_or(Odd)?.iter().map(limit).collect()
}

fn limit(row: &Value) -> Result<Limit, Odd> {
    let row = Row::deserialize(row).map_err(|_odd| Odd)?;
    let resets_at = row.resets_at.as_deref().map(str::parse::<Timestamp>);
    let resets_at = resets_at.transpose().map_err(|_odd| Odd)?;
    let model = row.scope.and_then(|scope| scope.model?.display_name);
    Ok(Limit {
        name: name(&row.kind, model.as_deref())?,
        percent: percent(row.percent)?,
        resets_at_ms: resets_at.map(Timestamp::as_millisecond),
    })
}

/// What a limit is called: its own words if it's of a kind Forge doesn't
/// know.
fn name(kind: &str, model: Option<&str>) -> Result<String, Odd> {
    let model = model.map(word).transpose()?;
    Ok(match (kind, model) {
        ("session", None) => "session".into(),
        ("weekly_all", None) => "week".into(),
        ("weekly_scoped", Some(model)) => format!("week, {model}"),
        (kind, None) => word(kind)?,
        (kind, Some(model)) => format!("{}, {model}", word(kind)?),
    })
}

/// A word from the answer as it's shown: on one line, with nothing hidden
/// in it, and not too long.
pub fn word(text: &str) -> Result<String, Odd> {
    // More than is kept of it isn't looked at.
    let text: String = text.chars().take(WORD * 4).collect();
    let word = in_a_line(&text.replace('_', " "));
    match word.trim() {
        "" => Err(Odd),
        word => Ok(start(word, WORD)),
    }
}

/// Rounded down: 99.6% isn't reached.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it's between 0 and MOST_USED"
)]
pub fn percent(used: f64) -> Result<u32, Odd> {
    if (0.0..=MOST_USED).contains(&used) {
        Ok(used as u32)
    } else {
        Err(Odd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn answer(limits: &Value) -> Value {
        json!({ "type": "assistant", "usage_report": { "rate_limits": { "limits": limits } } })
    }

    fn row(kind: &str, percent: &Value) -> Value {
        json!({ "kind": kind, "percent": percent, "resets_at": null, "scope": null })
    }

    fn names(rows: &[Value]) -> Vec<String> {
        let read = limits(&answer(&json!(rows))).expect("read");
        read.into_iter().map(|limit| limit.name).collect()
    }

    /// As Claude Code 2.1.353 says them, in its order.
    #[test]
    fn the_limits_are_read_with_names_you_know() {
        let read = limits(&answer(&json!([
            { "kind": "session", "group": "session", "percent": 47,
              "resets_at": "2026-12-26T00:00:00+00:00", "scope": null,
              "severity": "normal", "is_active": false },
            { "kind": "weekly_all", "group": "weekly", "percent": 49,
              "resets_at": "2026-12-29T09:00:00.25+00:00", "scope": null,
              "severity": "normal", "is_active": false },
            { "kind": "weekly_scoped", "group": "weekly", "percent": 41.9, "resets_at": null,
              "scope": { "model": { "display_name": "Fable" }, "surface": null },
              "severity": "normal", "is_active": false },
        ])));
        let limit = |name: &str, percent, resets_at_ms| Limit {
            name: name.into(),
            percent,
            resets_at_ms,
        };
        let expected = [
            limit("session", 47, Some(1_798_243_200_000)),
            limit("week", 49, Some(1_798_534_800_250)),
            limit("week, Fable", 41, None),
        ];
        assert_eq!(read.as_deref(), Ok(&expected[..]));
    }

    #[test]
    fn a_kind_forge_doesnt_know_goes_by_its_own_words() {
        let mut one_model = row("monthly_scoped", &json!(1));
        one_model["scope"] = json!({ "model": { "display_name": "Fable" } });
        let mut other = row("weekly_scoped", &json!(1));
        other["scope"] = json!({ "model": null, "surface": "desktop" });
        assert_eq!(
            names(&[row("one_time_grant", &json!(1)), one_model, other]),
            ["one time grant", "monthly scoped, Fable", "weekly scoped"]
        );
    }

    #[test]
    fn no_limits_are_no_error() {
        for none in [json!(null), json!([])] {
            assert_eq!(limits(&answer(&none)), Ok(Vec::new()), "{none}");
        }
    }

    #[test]
    fn an_answer_without_its_limits_isnt_read() {
        for missing in [
            json!({ "type": "assistant", "message": { "content": "47% used" } }),
            json!({ "usage_report": null }),
            json!({ "usage_report": { "rate_limits": null } }),
            json!({ "usage_report": { "rate_limits": {} } }),
            json!({ "usage_report": { "rate_limits": [] } }),
            json!([]),
            json!(null),
        ] {
            assert_eq!(limits(&missing), Err(Odd), "{missing}");
        }
    }

    /// One odd row and none is shown: a list that lacks a limit would say
    /// there's more left than there is.
    #[test]
    fn a_changed_or_odd_answer_isnt_read_in_part() {
        let with = |field: &str, value: Value| {
            let mut odd = row("weekly_all", &json!(49));
            odd[field] = value;
            odd
        };
        let without = |field: &str| {
            let mut odd = row("weekly_all", &json!(49));
            odd.as_object_mut().expect("an object").remove(field);
            odd
        };
        for odd in [
            without("kind"),
            without("percent"),
            with("kind", json!(7)),
            with("kind", json!("")),
            with("kind", json!("_ _")),
            with("percent", json!("49")),
            with("percent", json!(null)),
            with("percent", json!(-1)),
            with("percent", json!(1e300)),
            with("resets_at", json!(1_798_243_200)),
            with("resets_at", json!("tuesday")),
            with("resets_at", json!("")),
            with("scope", json!("Fable")),
            with("scope", json!({ "model": "Fable" })),
            with("scope", json!({ "model": { "display_name": 3 } })),
            with("scope", json!({ "model": { "display_name": " " } })),
            json!("session"),
            json!(null),
        ] {
            let rows = json!([row("session", &json!(47)), odd]);
            assert_eq!(limits(&answer(&rows)), Err(Odd), "{odd}");
        }
        for odd in [json!({}), json!("none"), json!(3), json!(false)] {
            assert_eq!(limits(&answer(&odd)), Err(Odd), "{odd}");
        }
    }

    #[test]
    fn an_answer_with_too_many_limits_isnt_read() {
        let rows = |count| json!(vec![row("session", &json!(1)); count]);
        assert_eq!(limits(&answer(&rows(MOST))).map(|l| l.len()), Ok(MOST));
        assert_eq!(limits(&answer(&rows(MOST + 1))), Err(Odd));
    }

    #[test]
    fn its_words_are_marked_and_cut() {
        let long = "very_".repeat(100_000);
        let mut model = row("weekly_scoped", &json!(1));
        let hidden = "Fa\u{1b}[31mble\n\u{202e} \u{200b}2";
        model["scope"] = json!({ "model": { "display_name": hidden } });
        let read = names(&[row(&long, &json!(1)), model]);
        assert_eq!(read[0], format!("{}…", "very ".repeat(8)));
        assert_eq!(read[1], "week, Fa␛[31mble␊⟨U+202E⟩ ⟨U+200B⟩2");
        for name in read {
            assert_eq!(
                forge_core::text::unseen(&name, forge_core::text::Lines::One),
                None
            );
        }
    }

    #[test]
    fn a_percent_is_never_rounded_up() {
        for (used, says) in [
            (0.0, 0),
            (89.99, 89),
            (99.6, 99),
            (100.0, 100),
            (103.0, 103),
        ] {
            assert_eq!(percent(used), Ok(says), "{used}");
        }
        assert_eq!(percent(f64::NAN), Err(Odd));
    }
}
