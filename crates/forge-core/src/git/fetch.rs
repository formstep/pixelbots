//! What a fetch can lose: the refs its refspecs, given or in your config,
//! move by force or name, and the local refs `--prune` deletes.

use super::args::Args;
use super::{GitRefusal, RefAtRisk, RefName};

/// A command that fetches (`fetch`, `pull`, `remote update`) or prunes
/// (`remote prune`).
///
/// Besides the refspecs it's given, git follows the ones in your config
/// (`remote.<name>.fetch`), and fetches every tag if it says so
/// (`remote.<name>.tagOpt`): even a fetch of named refs updates the refs
/// the config maps them to. Only the daemon can read the config, before
/// the command runs: see [`Fetch::configured`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fetch {
    /// The command, as a refusal names it: `fetch --prune`.
    pub shown: String,
    /// It deletes the refs a refspec maps that the remote doesn't have.
    pub prunes: bool,
    /// `--force`: every refspec moves refs, not only those with a `+`.
    pub forced: bool,
}

impl Fetch {
    /// What it loses through `config`, git's settings as `git config
    /// --list` names them (`remote.origin.fetch`, `remote.origin.tagopt`;
    /// others are left out). Refused if a refspec writes into
    /// `refs/forge/`, or the command prunes and a refspec writes local
    /// refs, which no snapshot keeps: git deletes them with their reflogs.
    /// Otherwise the refs it may lose ([`moved`]), for a snapshot.
    pub fn configured(&self, config: &[(String, String)]) -> Result<Vec<RefAtRisk>, GitRefusal> {
        let mut moves = Vec::new();
        for (key, value) in config {
            let Some(setting) = key
                .strip_prefix("remote.")
                .and_then(|k| k.rsplit_once('.'))
                .map(|(_, setting)| setting)
            else {
                continue;
            };
            let shown = || (self.shown.clone(), format!("{key} = {value}"));
            match setting {
                "fetch" if destination(value).is_some_and(|dst| !RefName::from(dst).is_ascii()) => {
                    let (command, set) = shown();
                    return Err(GitRefusal::ConfigRefNotAscii(command, set));
                }
                "fetch" if writes_forge_refs(value) => {
                    let (command, set) = shown();
                    return Err(GitRefusal::ConfigForgeRefs(command, set));
                }
                "fetch" if self.prunes && writes_local_refs(value) => {
                    let (command, set) = shown();
                    return Err(GitRefusal::ConfigPrunes(command, set));
                }
                "fetch" => moves.extend(moved(value, self.forced)),
                "tagopt" if value == "--tags" => moves.extend(moved(TAGS, self.forced)),
                _ => {}
            }
        }
        Ok(moves)
    }
}

/// The refspec `--tags` adds.
const TAGS: &str = "refs/tags/*:refs/tags/*";

/// The fetch `sub` makes, if it fetches or prunes.
pub(super) fn fetch(sub: &str, args: &Args<'_>) -> Option<Fetch> {
    let prunes = args.may_have("prune");
    let shown = match (sub, args.words.first().copied()) {
        ("fetch" | "pull", _) => sub.to_string(),
        ("remote", Some("update")) => "remote update".into(),
        ("remote", Some("prune")) => {
            return Some(Fetch {
                shown: "remote prune".into(),
                prunes: true,
                forced: false,
            });
        }
        _ => return None,
    };
    Some(Fetch {
        shown: if prunes {
            format!("{shown} --prune")
        } else {
            shown
        },
        prunes,
        forced: args.may_have("force"),
    })
}

/// The refs a fetch or pull may lose as its command line says (see
/// [`moved`]); `--tags` adds `refs/tags/*:refs/tags/*`.
pub(super) fn moves(sub: &str, args: &Args<'_>) -> Vec<RefAtRisk> {
    if !matches!(sub, "fetch" | "pull") {
        return Vec::new();
    }
    let forced = args.may_have("force");
    let tags = args.may_have("tags").then(|| TAGS.to_string());
    given(args)
        .into_iter()
        .chain(tags)
        .filter_map(|spec| moved(&spec, forced))
        .collect()
}

/// A fetch's refspecs on its command line, `--refmap`'s first.
pub(super) fn given(args: &Args<'_>) -> Vec<String> {
    let refmaps = args
        .options
        .iter()
        .filter(|o| o.spec.long == "refmap")
        .filter_map(|o| o.value)
        .map(String::from);
    // The first word is the repository; refspecs follow it.
    refmaps
        .chain(refspecs(args.words.get(1..).unwrap_or_default()))
        .collect()
}

/// A fetch's refspecs as git reads them: `tag <name>` is short for
/// `refs/tags/<name>:refs/tags/<name>`.
fn refspecs(words: &[&str]) -> Vec<String> {
    let mut specs = Vec::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        match (*word, words.as_slice().first()) {
            ("tag", Some(name)) => {
                specs.push(format!("refs/tags/{name}:refs/tags/{name}"));
                words.next();
            }
            _ => specs.push((*word).to_string()),
        }
    }
    specs
}

/// Where a fetch refspec writes, as given: `main` in `+topic:main`; none
/// for a refspec that names only what to fetch.
pub(super) fn destination(spec: &str) -> Option<&str> {
    spec.trim_start_matches('+')
        .split_once(':')
        .map(|(_, dst)| dst)
        .filter(|dst| !dst.is_empty())
}

/// Whether a fetch refspec writes anywhere but remote-tracking refs: a
/// destination like `main` or `refs/heads/*` is a local branch.
pub(super) fn writes_local_refs(spec: &str) -> bool {
    destination(spec).is_some_and(|dst| !dst.starts_with("refs/remotes/"))
}

/// Whether a fetch refspec writes into `refs/forge/`, named or by a
/// pattern covering it, on a Mac's disk.
fn writes_forge_refs(spec: &str) -> bool {
    let Some(dst) = destination(spec) else {
        return false;
    };
    let dst = RefName::from(local_ref(dst));
    dst.starts_with("refs/forge/")
        || dst
            .as_str()
            .split_once('*')
            .is_some_and(|(prefix, _)| RefName::from(prefix).starts("refs/forge/"))
}

/// The refs a fetch refspec may lose: those it writes, unless they're
/// remote-tracking refs, whose reflogs keep where they were (only
/// `refs/remotes/` in its own case: git keeps a reflog for that spelling
/// only). With a `+`, or when `forced` (`--force`), it moves them: a tag
/// keeps no reflog, so a commit only it reached goes with `gc`; a branch
/// does, and is kept as well. A pattern moves every ref under its prefix.
/// A named destination is at risk without force too: git looks for it
/// among the packed refs by its bytes, so on a Mac's disk a fetch into
/// `refs/TAGS/v1` writes the file `refs/tags/v1`, which hides a packed
/// `v1`.
fn moved(spec: &str, forced: bool) -> Option<RefAtRisk> {
    let (plus, spec) = match spec.strip_prefix('+') {
        Some(spec) => (true, spec),
        None => (false, spec),
    };
    let (_, dst) = spec.split_once(':')?;
    if dst.is_empty() {
        return None;
    }
    let dst = local_ref(dst);
    if dst.starts_with("refs/remotes/") {
        return None;
    }
    match dst.split_once('*') {
        Some((prefix, _)) => (plus || forced).then(|| RefAtRisk::RefsUnder(prefix.into())),
        None => Some(RefAtRisk::Ref(dst.into())),
    }
}

/// The ref git writes for a fetch destination: a full name as it is,
/// `heads/`, `tags/` and `remotes/` under `refs/`, and anything else as a
/// branch (`v1` is `refs/heads/v1`).
fn local_ref(dst: &str) -> String {
    if dst.starts_with("refs/") {
        dst.into()
    } else if ["heads/", "tags/", "remotes/"]
        .iter()
        .any(|p| dst.starts_with(p))
    {
        format!("refs/{dst}")
    } else {
        format!("refs/heads/{dst}")
    }
}

#[cfg(test)]
mod tests {
    use crate::git::testing::*;
    use crate::git::*;

    fn tag(name: &str) -> RefAtRisk {
        RefAtRisk::Ref(format!("refs/tags/{name}").into())
    }

    fn under(prefix: &str) -> RefAtRisk {
        RefAtRisk::RefsUnder(prefix.into())
    }

    #[test]
    fn a_fetch_that_moves_refs_by_force_saves_them_first() {
        for (cmd, moved) in [
            (
                "git fetch origin +refs/tags/*:refs/tags/*",
                vec![under("refs/tags/")],
            ),
            ("git fetch --tags --force origin", vec![under("refs/tags/")]),
            ("git fetch -ft origin", vec![under("refs/tags/")]),
            (
                "git fetch -f origin refs/tags/*:refs/tags/*",
                vec![under("refs/tags/")],
            ),
            (
                "git fetch origin +refs/tags/v*:refs/tags/v*",
                vec![under("refs/tags/v")],
            ),
            (
                "git fetch origin +refs/tags/v1:refs/tags/v1",
                vec![tag("v1")],
            ),
            // git's own reading of a destination: `tags/v1` is a tag, `v1`
            // a branch.
            ("git fetch origin +main:tags/v1", vec![tag("v1")]),
            (
                "git fetch origin +main:v1",
                vec![RefAtRisk::Ref("refs/heads/v1".into())],
            ),
            ("git fetch -f origin tag v1", vec![tag("v1")]),
            (
                "git fetch origin +main:refs/heads/topic main:other",
                vec![
                    RefAtRisk::Ref("refs/heads/topic".into()),
                    RefAtRisk::Ref("refs/heads/other".into()),
                ],
            ),
            // Named, it may hide a packed ref spelled in another case.
            ("git fetch origin tag v1", vec![tag("v1")]),
            (
                "git fetch origin main:topic",
                vec![RefAtRisk::Ref("refs/heads/topic".into())],
            ),
            (
                "git pull origin main:refs/TAGS/v1",
                vec![RefAtRisk::Ref("refs/TAGS/v1".into())],
            ),
            (
                "git fetch --refmap=+refs/heads/*:refs/tags/* origin main",
                vec![under("refs/tags/")],
            ),
            (
                "git pull origin +refs/tags/*:refs/tags/*",
                vec![under("refs/tags/")],
            ),
            ("git pull --tags -f origin", vec![under("refs/tags/")]),
            (
                "git fetch origin +refs/notes/*:refs/notes/*",
                vec![under("refs/notes/")],
            ),
        ] {
            assert_eq!(destroys(cmd), Some(Destructive::DeleteRef), "{cmd}");
            assert_eq!(refs_at_risk(cmd), moved, "{cmd}");
        }
        for cmd in [
            "git fetch origin",
            "git fetch -f origin",
            "git fetch -f origin main",
            "git fetch origin +main",
            // git refuses to move a tag that exists without force.
            "git fetch --tags origin",
            "git fetch origin refs/tags/*:refs/tags/*",
            // A remote-tracking ref keeps a reflog.
            "git fetch origin +refs/heads/*:refs/remotes/origin/*",
            "git fetch -f origin main:refs/remotes/origin/main",
            "git pull -f origin main",
        ] {
            assert_eq!(destroys(cmd), None, "{cmd}");
        }
    }

    #[test]
    fn what_fetches_and_what_prunes() {
        let fetch = |shown: &str, prunes: bool, forced: bool| {
            Some(Fetch {
                shown: shown.into(),
                prunes,
                forced,
            })
        };
        for (cmd, made) in [
            ("git fetch origin", fetch("fetch", false, false)),
            ("git fetch -p origin", fetch("fetch --prune", true, false)),
            ("git fetch --all -f", fetch("fetch", false, true)),
            ("git pull --prune", fetch("pull --prune", true, false)),
            ("git pull -f origin main", fetch("pull", false, true)),
            (
                "git remote prune origin",
                fetch("remote prune", true, false),
            ),
            ("git remote update", fetch("remote update", false, false)),
            (
                "git remote update -p",
                fetch("remote update --prune", true, false),
            ),
            ("git remote -v", None),
            ("git remote add up https://example.com/x.git", None),
            ("git status", None),
        ] {
            assert_eq!(git(cmd).expect(cmd).fetch, made, "{cmd}");
        }
    }

    fn config(entries: &[(&str, &str)]) -> Vec<(String, String)> {
        entries
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    const USUAL: (&str, &str) = ("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*");

    #[test]
    fn your_configured_refspecs_are_checked_as_given_ones() {
        let fetch = |cmd: &str| git(cmd).expect(cmd).fetch.expect(cmd);
        let set = |entries: &[(&str, &str)]| config(&[&[USUAL][..], entries].concat());
        // Pruning deletes local refs, reflogs and all.
        for (cmd, shown) in [
            ("git fetch --prune origin", "fetch --prune"),
            ("git fetch --prune origin main", "fetch --prune"),
            ("git pull -p", "pull --prune"),
            ("git remote prune origin", "remote prune"),
            ("git remote update --prune", "remote update --prune"),
        ] {
            for spec in [
                "refs/tags/*:refs/tags/*",
                "+refs/heads/*:refs/heads/*",
                "refs/heads/main:main",
            ] {
                let refused = fetch(cmd).configured(&set(&[("remote.up.fetch", spec)]));
                assert_eq!(
                    refused,
                    Err(GitRefusal::ConfigPrunes(
                        shown.into(),
                        format!("remote.up.fetch = {spec}")
                    )),
                    "{cmd} with {spec}"
                );
            }
        }
        // A destination besides ASCII may be another ref on a Mac's disk.
        for spec in [
            "+refs/heads/*:refs/tag\u{17F}/*",
            "refs/heads/main:\u{17F}tuff",
        ] {
            let refused = fetch("git fetch origin").configured(&set(&[("remote.up.fetch", spec)]));
            assert_eq!(
                refused,
                Err(GitRefusal::ConfigRefNotAscii(
                    "fetch".into(),
                    format!("remote.up.fetch = {spec}")
                )),
                "{spec}"
            );
        }
        // `refs/forge/` is Forge's, whatever the command.
        for spec in [
            "+refs/*:refs/*",
            "+refs/heads/*:refs/f*",
            "refs/heads/*:refs/Forge/snapshots/*",
            "+refs/heads/main:refs/forge/snapshots/x",
        ] {
            for cmd in [
                "git fetch origin",
                "git remote update",
                "git remote prune x",
            ] {
                let refused = fetch(cmd).configured(&set(&[("remote.my.fork.fetch", spec)]));
                assert!(
                    matches!(refused, Err(GitRefusal::ConfigForgeRefs(_, _))),
                    "{cmd} with {spec}: {refused:?}"
                );
            }
        }
        // A tag moved by force is saved; a remote-tracking ref keeps a reflog.
        for (cmd, entries, moved) in [
            ("git fetch --prune origin", vec![USUAL], vec![]),
            ("git remote prune origin", vec![USUAL], vec![]),
            ("git fetch -f origin", vec![USUAL], vec![]),
            (
                "git fetch origin",
                vec![("remote.origin.fetch", "+refs/tags/*:refs/tags/*")],
                vec![under("refs/tags/")],
            ),
            (
                "git fetch origin main",
                vec![("remote.origin.fetch", "+refs/heads/*:refs/tags/*")],
                vec![under("refs/tags/")],
            ),
            (
                "git pull",
                vec![("remote.origin.fetch", "+refs/heads/main:tags/v1")],
                vec![tag("v1")],
            ),
            (
                "git fetch -f origin",
                vec![("remote.origin.fetch", "refs/tags/*:refs/tags/*")],
                vec![under("refs/tags/")],
            ),
            (
                "git fetch origin",
                vec![("remote.origin.fetch", "refs/tags/*:refs/tags/*")],
                vec![],
            ),
            (
                "git fetch origin",
                vec![("remote.origin.fetch", "refs/heads/main:refs/TAGS/v1")],
                vec![RefAtRisk::Ref("refs/TAGS/v1".into())],
            ),
            (
                "git fetch -f origin",
                vec![("remote.origin.tagopt", "--tags")],
                vec![under("refs/tags/")],
            ),
            (
                "git fetch origin",
                vec![("remote.origin.tagopt", "--tags")],
                vec![],
            ),
            (
                "git fetch -f origin",
                vec![("remote.origin.tagopt", "--no-tags")],
                vec![],
            ),
            (
                "git fetch -f origin",
                vec![
                    ("remote.origin.url", "+refs/tags/*:refs/tags/*"),
                    ("core.fetch", "+refs/tags/*:refs/tags/*"),
                ],
                vec![],
            ),
        ] {
            assert_eq!(
                fetch(cmd).configured(&config(&entries)),
                Ok(moved),
                "{cmd} with {entries:?}"
            );
        }
    }
}
