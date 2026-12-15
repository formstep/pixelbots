//! The forms of git commands Forge refuses whatever the rules say.

use super::args::{has_long, has_short};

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

/// Whether a fetch could delete `refs/forge/` without naming it: a refspec
/// whose destination is a pattern covering it (`+refs/*:refs/*` with
/// `--prune`), or a mirror remote that fetches that way.
pub(super) fn may_prune_forge_refs(sub: &str, word: &str) -> bool {
    if !matches!(sub, "fetch" | "pull" | "remote" | "clone") {
        return false;
    }
    if word.starts_with("--mirror") {
        return true;
    }
    word.split_once(':').is_some_and(|(_, dest)| {
        let dest = dest.to_ascii_lowercase();
        dest.split_once('*')
            .is_some_and(|(prefix, _)| "refs/forge/".starts_with(prefix))
    })
}

/// The forms that make git read or write a file it names itself, which the
/// file permissions and the runner's path checks never see: a diff, log or
/// archive written to `--output`, `format-patch -o`, a diff of files
/// outside the repo (`--no-index`), `blame --contents`, and ref updates
/// read from stdin (a redirect), which the `refs/forge` check can't read.
pub(super) fn other_files(sub: &str, args: &[&str]) -> Option<String> {
    let long = ["--output", "--output-directory", "--no-index", "--contents"]
        .into_iter()
        .find(|option| has_long(args, option));
    if let Some(option) = long {
        return Some(format!("{sub} {option}"));
    }
    if matches!(sub, "format-patch" | "archive") && has_short(args, 'o') {
        return Some(format!("{sub} -o"));
    }
    if matches!(sub, "update-ref" | "fetch" | "push") && has_long(args, "--stdin") {
        return Some(format!("{sub} --stdin"));
    }
    None
}

/// The forms that make git run another program: `rebase --exec`,
/// `filter-branch`, the merge and diff tools, `--upload-pack` and its
/// kin, and a pager for `grep`'s matches.
pub(super) fn runs_programs(sub: &str, args: &[&str]) -> Option<String> {
    let has = |word: &str| args.contains(&word);
    if sub == "rebase" && (has_short(args, 'x') || has_long(args, "--exec")) {
        return Some("rebase --exec".into());
    }
    if matches!(
        sub,
        "filter-branch" | "filter-repo" | "mergetool" | "difftool"
    ) || (sub == "submodule" && has("foreach"))
        || (sub == "bisect" && has("run"))
    {
        return Some(sub.to_string());
    }
    for option in [
        "--upload-pack",
        "--receive-pack",
        "--exec",
        "--open-files-in-pager",
    ] {
        if has_long(args, option) {
            return Some(format!("{sub} {option}"));
        }
    }
    if sub == "clone" && has_short(args, 'u') {
        return Some("clone -u".into());
    }
    if sub == "grep" && has_short(args, 'O') {
        return Some("grep -O".into());
    }
    None
}
