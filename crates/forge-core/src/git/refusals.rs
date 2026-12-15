//! The forms of git commands Forge refuses whatever the rules say, besides
//! the options its table refuses.

use super::GitRefusal;
use super::args::Args;

/// The commands refused by what they are, not by an option: the filter,
/// merge and diff tools and `submodule foreach` and `bisect run` run other
/// programs; `maintenance register` and `start` write your git config and
/// schedule git with launchd, outside the project.
pub(super) fn refused_command(sub: &str, rest: &[&str]) -> Option<GitRefusal> {
    if matches!(
        sub,
        "filter-branch" | "filter-repo" | "mergetool" | "difftool"
    ) || (sub == "submodule" && rest.contains(&"foreach"))
        || (sub == "bisect" && rest.contains(&"run"))
    {
        return Some(GitRefusal::RunsPrograms(sub.into()));
    }
    if sub == "maintenance"
        && let Some(what) = rest
            .iter()
            .find(|w| matches!(**w, "register" | "unregister" | "start" | "stop"))
    {
        return Some(GitRefusal::OtherFiles(format!("maintenance {what}")));
    }
    None
}

/// Whether a word, or an option's value, names a path that may be outside
/// the project: absolute, from home, a `file:` URL, or through `..`. Git
/// diffs two such paths without `--no-index` and reads or writes them for
/// `commit -F`, `hash-object`, `worktree add`, `bundle create`, `clone`
/// and more, which the file permissions never see. Revision ranges like
/// `main..topic` have no `..` part and stay allowed.
pub(super) fn names_outside(word: &str) -> bool {
    let mut values = vec![word];
    if let Some((_, value)) = word.split_once('=') {
        values.push(value);
    }
    // A short option's value can be attached: `-F/etc/passwd`.
    if !word.starts_with("--")
        && let Some(value) = word.strip_prefix('-').and_then(|w| w.get(1..))
    {
        values.push(value);
    }
    values.into_iter().any(|v| {
        v.starts_with('/')
            || v.starts_with('~')
            || v.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("file:"))
            || v.split('/').any(|part| part == "..")
    })
}

/// Whether a refspec could change or publish `refs/forge/` without naming
/// it: a pattern covering it where refs are written (a fetch's
/// destination, deleted too with `--prune`), and for a push on either side
/// (the source is published, the destination overwritten or pruned).
pub(super) fn may_touch_forge_refs(sub: &str, word: &str) -> bool {
    let sides = match (sub, word.split_once(':')) {
        ("fetch" | "pull" | "remote" | "clone", Some((_, dst))) => [dst, ""],
        ("push", Some((src, dst))) => [src, dst],
        ("push", None) => [word, ""],
        _ => return false,
    };
    sides.into_iter().any(|side| {
        let side = side.trim_start_matches('+').to_ascii_lowercase();
        side.split_once('*')
            .is_some_and(|(prefix, _)| "refs/forge/".starts_with(prefix))
    })
}

/// Whether a push goes to this repository itself (`git push . a:b`), which
/// changes its refs by refspec: the `refs/forge` checks are made for the
/// commands that name refs, not for this.
pub(super) fn pushes_to_itself(sub: &str, args: &Args<'_>) -> bool {
    let repo = args
        .options
        .iter()
        .find(|o| o.spec.long == "repo")
        .and_then(|o| o.value)
        .or_else(|| args.words.first().copied());
    sub == "push"
        && repo.is_some_and(|r| {
            let r = r.trim_end_matches('/');
            matches!(r.strip_prefix("./").unwrap_or(r), "." | ".git")
        })
}
