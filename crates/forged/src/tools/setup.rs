//! `finish_setup` (spec §6.3, ADR 23): a bot says its setup is done. It's
//! offered only to a run that's part of its bot's open setup, and checked
//! again as it's written: anywhere else it changes nothing.

use super::{Outcome, Write};
use crate::setups::Finished;
use serde_json::json;

pub fn spec() -> (&'static str, serde_json::Value) {
    (
        "Say your setup is done, once you've learned what your setup skill asks. Forge tells \
         them and offers the next bot's setup. Only while your setup is open, in your own chat.",
        json!({ "type": "object", "properties": {}, "additionalProperties": false }),
    )
}

/// The call, to write with its result.
pub fn finish(done: Finished) -> Outcome {
    Outcome::writing(Write::Setup(Box::new(done)))
}
