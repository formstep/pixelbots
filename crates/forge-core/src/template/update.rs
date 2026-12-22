//! Updating an installed template (ADR 26), file by file.
//!
//! Each of its files is sorted by three hashes, the lock's (the base), your
//! copy's and the new commit's, into what the update takes, what stays
//! yours, and what you both changed. Lines are never merged: a file is kept
//! or taken whole.

use super::digest;
use std::collections::{BTreeMap, BTreeSet};

/// Who changed a file since the template was installed or last updated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    /// The template: its file is taken (or, gone from it, yours removed).
    Theirs,
    /// You: yours stays.
    Yours,
    /// Both of you, differently: yours stays unless you take theirs.
    Both,
}

/// A file one of you changed, by its path in the template, with who did.
/// A file both changed the same way, or neither, isn't one.
pub fn sort(
    base: &BTreeMap<String, String>,
    yours: &BTreeMap<String, String>,
    theirs: &BTreeMap<String, String>,
) -> BTreeMap<String, Changed> {
    let paths: BTreeSet<&String> = base
        .keys()
        .chain(yours.keys())
        .chain(theirs.keys())
        .collect();
    paths
        .into_iter()
        .filter_map(|path| {
            let (b, y, t) = (base.get(path), yours.get(path), theirs.get(path));
            if y == t {
                return None;
            }
            // Yours and theirs differ, so at most one is the base.
            let changed = match (y == b, t == b) {
                (true, _) => Changed::Theirs,
                (false, true) => Changed::Yours,
                (false, false) => Changed::Both,
            };
            Some((path.clone(), changed))
        })
        .collect()
}

/// What applying an update shown with these hashes, and these files taken,
/// must find again: the lock's commit and hashes, your copy's, the new
/// commit's and the files you take, in one hash.
pub fn update_digest(
    locked: (&str, &BTreeMap<String, String>),
    yours: &BTreeMap<String, String>,
    theirs: (&str, &BTreeMap<String, String>),
    taken: &BTreeSet<String>,
) -> String {
    // Each part's paths under a prefix of its own: no path holds a `:`
    // that could pass for another part's (`Part::of`).
    let mut all = BTreeMap::new();
    all.insert("base-commit".to_string(), locked.0.to_string());
    all.insert("theirs-commit".to_string(), theirs.0.to_string());
    let parts = [
        ("base:", locked.1),
        ("yours:", yours),
        ("theirs:", theirs.1),
    ];
    for (prefix, hashes) in parts {
        all.extend(
            hashes
                .iter()
                .map(|(p, h)| (format!("{prefix}{p}"), h.clone())),
        );
    }
    all.extend(taken.iter().map(|p| (format!("take:{p}"), String::new())));
    digest(&all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(p, h)| ((*p).to_string(), (*h).to_string()))
            .collect()
    }

    #[test]
    fn each_file_is_sorted_by_who_changed_it() {
        let base = map(&[
            ("same", "1"),
            ("theirs", "1"),
            ("yours", "1"),
            ("both", "1"),
            ("alike", "1"),
            ("they-removed", "1"),
            ("you-removed", "1"),
            ("you-removed-they-changed", "1"),
            ("you-changed-they-removed", "1"),
        ]);
        let yours = map(&[
            ("same", "1"),
            ("theirs", "1"),
            ("yours", "2"),
            ("both", "2"),
            ("alike", "2"),
            ("they-removed", "1"),
            ("you-changed-they-removed", "2"),
            ("you-added", "5"),
        ]);
        let theirs = map(&[
            ("same", "1"),
            ("theirs", "3"),
            ("yours", "1"),
            ("both", "3"),
            ("alike", "2"),
            ("you-removed", "1"),
            ("you-removed-they-changed", "3"),
            ("they-added", "6"),
        ]);
        let sorted = sort(&base, &yours, &theirs);
        let expected = [
            ("both", Changed::Both),
            ("they-added", Changed::Theirs),
            ("they-removed", Changed::Theirs),
            ("theirs", Changed::Theirs),
            ("you-added", Changed::Yours),
            ("you-changed-they-removed", Changed::Both),
            ("you-removed", Changed::Yours),
            ("you-removed-they-changed", Changed::Both),
            ("yours", Changed::Yours),
        ];
        let expected: BTreeMap<String, Changed> = expected
            .iter()
            .map(|(p, c)| ((*p).to_string(), *c))
            .collect();
        assert_eq!(sorted, expected);
    }

    #[test]
    fn the_digest_changes_with_anything_shown() {
        let (a, b) = (map(&[("x", "1")]), map(&[("x", "2")]));
        let none = BTreeSet::new();
        let taken: BTreeSet<String> = ["x".to_string()].into();
        let shown = update_digest(("c1", &a), &a, ("c2", &b), &none);
        for other in [
            update_digest(("c0", &a), &a, ("c2", &b), &none),
            update_digest(("c1", &b), &a, ("c2", &b), &none),
            update_digest(("c1", &a), &b, ("c2", &b), &none),
            update_digest(("c1", &a), &a, ("c3", &b), &none),
            update_digest(("c1", &a), &a, ("c2", &a), &none),
            update_digest(("c1", &a), &a, ("c2", &b), &taken),
        ] {
            assert_ne!(shown, other);
        }
        assert_eq!(shown, update_digest(("c1", &a), &a, ("c2", &b), &none));
    }
}
