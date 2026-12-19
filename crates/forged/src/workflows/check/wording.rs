//! The wording check, `glossary_lint` (spec §9.3 step 7, ADR 18): the lines
//! a run's branch adds from its base, against the avoid list of the
//! factory's glossary as its folder has it, never the branch's. It reads
//! git and a file and runs nothing of the bots'.

use super::{Checked, Pinned};
use crate::files::{self, Unreadable};
use crate::git::step;
use forge_core::files::GLOSSARY;
use forge_core::glossary::{self, Avoided};
use serde_json::json;
use std::path::Path;

/// The most of a branch's diff the check reads.
const MOST_READ: usize = 16 * 1024 * 1024;

pub(super) async fn check(factory: &Path, at: &Pinned<'_>, base: Option<&str>) -> Checked {
    let pin = at.commit.clone();
    let passed =
        move |summary: String| Checked::Passed(json!({ "summary": summary, "commit": pin }));
    let factory = factory.to_path_buf();
    let list = match blocking(move || avoided(&factory)).await {
        Ok(Some(list)) => list,
        Ok(None) => {
            let pin = &at.commit;
            return passed(format!(
                "The factory has no glossary: no word is avoided at {pin}."
            ));
        }
        Err(broken) => return broken,
    };
    let pin = &at.commit;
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
    let n = list.len();
    // Up to 16 MB against every word: off the runtime's threads.
    let said = blocking(move || {
        let used = glossary::uses(&glossary::added(&diff), &list);
        Ok((!used.is_empty()).then(|| glossary::said(&used)))
    });
    match said.await {
        Ok(None) => passed(format!(
            "No line added from {base} to {pin} uses any of the {n} words the glossary avoids."
        )),
        Ok(Some(said)) => Checked::Failed(said),
        Err(broken) => broken,
    }
}

/// The avoid list of the factory's glossary, as its folder has it; `None`
/// if it has none. Blocking: it reads a file.
fn avoided(factory: &Path) -> Result<Option<Vec<Avoided>>, Checked> {
    let text = match files::read(factory, GLOSSARY) {
        Ok(text) => text,
        Err(Unreadable::Gone) => return Ok(None),
        Err(e) => return Err(Checked::Broken(format!("the factory's `{GLOSSARY}`: {e}"))),
    };
    glossary::avoid_list(&text)
        .map(Some)
        .map_err(|e| Checked::Broken(format!("the factory's `{GLOSSARY}` can't be read, {e}")))
}

/// Do `work` off the runtime's threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Checked> + Send + 'static,
) -> Result<T, Checked> {
    tokio::task::spawn_blocking(work).await.unwrap_or_else(|e| {
        Err(Checked::Broken(format!(
            "the check failed unexpectedly: {e}"
        )))
    })
}
