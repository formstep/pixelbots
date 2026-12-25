//! `factory_overview` (ADR 48): how the whole factory is doing, for the bot
//! that leads it. It only reads, and asks nobody.

use crate::context::overview::Part;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OverviewArgs {
    /// The part of it to give; all of it if none.
    #[serde(default)]
    pub part: Option<Part>,
}

/// What any other bot that calls it is told.
pub const NOT_THE_LEAD: &str = "Not run: only the factory's lead is given the overview of the \
    factory. Answer from what you know or can read, and say that the rest is the lead's to tell.";

/// What the model is told about `factory_overview`.
pub fn spec() -> (&'static str, Value) {
    (
        "How the factory is now: what needs a look, what's going on, what waits for the person, \
         each board's open cards, what ended in the last 24 hours, what's due next and what's \
         paused or switched off. Give `part` for one part of it: `board`, `runs` (what needs a \
         look, goes on or ended), `waiting` or `next`. It changes nothing and asks nobody. Words \
         written after reading outside content are left out of it.",
        json!({
            "type": "object",
            "properties": {
                "part": {
                    "type": "string",
                    "enum": Part::ALL.map(Part::name),
                    "description": "One part of it; the whole if left out"
                }
            },
            "additionalProperties": false
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_called_by_its_name() {
        let part = |args: &str| serde_json::from_str::<OverviewArgs>(args).map(|args| args.part);
        for wanted in Part::ALL {
            let args = json!({ "part": wanted.name() }).to_string();
            assert_eq!(part(&args).expect("a part"), Some(wanted));
        }
        assert_eq!(part("{}").expect("the whole"), None);
        for refused in [r#"{"part":"secrets"}"#, r#"{"bot":"qa"}"#] {
            part(refused).expect_err(refused);
        }
    }
}
