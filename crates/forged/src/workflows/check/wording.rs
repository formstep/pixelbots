//! The wording check, `glossary_lint` (spec §9.3 step 7, ADR 18): the lines
//! a run's branch adds from its base, against the avoid list of the
//! factory's glossary as its folder has it, never the branch's. It reads
//! git and a file and runs nothing of the bots'.

use super::{Checked, Pinned};
use crate::files::{self, Unreadable};
use crate::git::step;
use forge_core::glossary;
use serde_json::json;
use std::path::Path;

/// Where the factory keeps its glossary.
const GLOSSARY: &str = "knowledge/GLOSSARY.md";

/// The most of a branch's diff the check reads.
const MOST_READ: usize = 16 * 1024 * 1024;

pub(super) async fn check(factory: &Path, at: &Pinned<'_>, base: Option<&str>) -> Checked {
    let pin = &at.commit;
    let passed = |summary: String| Checked::Passed(json!({ "summary": summary, "commit": pin }));
    let text = match files::read(factory, GLOSSARY) {
        Ok(text) => text,
        Err(Unreadable::Gone) => {
            return passed(format!(
                "The factory has no glossary: no word is avoided at {pin}."
            ));
        }
        Err(e) => return Checked::Broken(format!("the factory's `{GLOSSARY}`: {e}")),
    };
    let list = match glossary::avoid_list(&text) {
        Ok(list) => list,
        Err(e) => return Checked::Broken(format!("the factory's `{GLOSSARY}` can't be read, {e}")),
    };
    if list.is_empty() {
        return passed(format!(
            "The glossary avoids no word: nothing to check at {pin}."
        ));
    }
    let Some(base) = base else {
        return Checked::Broken("the run has no commit its branch started at".into());
    };
    let diff = match step::diff(at.top, &at.git_env, base, pin, MOST_READ).await {
        Ok(Some(diff)) => diff,
        Ok(None) => {
            let most = MOST_READ >> 20;
            let why = format!("the branch's diff from {base} is more than the {most} MB it reads");
            return Checked::Broken(why);
        }
        Err(e) => return Checked::Broken(format!("the branch's diff can't be read: {e}")),
    };
    let added = glossary::added(&diff);
    let used = glossary::uses(&added, &list);
    if used.is_empty() {
        let n = list.len();
        passed(format!(
            "No line added from {base} to {pin} uses any of the {n} words the glossary avoids."
        ))
    } else {
        Checked::Failed(glossary::said(&used))
    }
}
