//! The factory files that decide what bots may do (spec §8.6): forge.toml,
//! each bot's bot.toml, policies, routines, workflows and MCP servers; and in
//! each installed template (ADR 21), its bots' bot.toml and its routines.
//! Two that decide nothing any more are among them: boards.toml, which said
//! which column of a board starts a card's bot, and channels.toml, which said
//! which bots read a channel. One that's left stops the factory
//! ([`super::left_boards`], [`super::left_channels`]), so it stays yours to
//! write.
//! A change to one applies only once it's trusted: forged reads them here,
//! decides which version is in force and hands those bytes to
//! [`super::load_factory_with`], which reads no guarded file from disk.

use super::read::{Unread, read_bytes};
use std::collections::BTreeMap;
use std::path::Path;

/// The most a guarded file may hold. A bigger one is never read, so it can
/// never match a trusted version.
pub const MAX_GUARDED: u64 = 1024 * 1024;

/// A guarded file as found on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Bytes(Vec<u8>),
    /// Larger than [`MAX_GUARDED`]: its size.
    TooBig(u64),
}

/// Is this factory path one of the guarded files?
pub fn is_guarded(rel: &str) -> bool {
    let parts: Vec<&str> = rel.split('/').collect();
    match parts.as_slice() {
        ["forge.toml" | "channels.toml" | "boards.toml"]
        | ["mcp", "servers.toml"]
        | ["bots", _, "bot.toml"]
        | ["routines" | "workflows", _, ..]
        | ["templates", _, "bots", _, "bot.toml"]
        | ["templates", _, "channels.toml"]
        | ["templates", _, "routines", _, ..] => true,
        ["policies", name] => is_toml(name),
        _ => false,
    }
}

/// Every guarded file in the factory at `root`, by the path the loader
/// reads it at. Files that resolve outside the factory are left out (the
/// loader refuses them).
pub fn guarded_files(root: &Path) -> BTreeMap<String, Found> {
    let mut paths = vec![
        "forge.toml".to_string(),
        "channels.toml".to_string(),
        "boards.toml".to_string(),
        "mcp/servers.toml".to_string(),
    ];
    paths.extend(names(&root.join("bots")).map(|b| format!("bots/{b}/bot.toml")));
    paths.extend(
        names(&root.join("policies"))
            .filter(|n| is_toml(n))
            .map(|n| format!("policies/{n}")),
    );
    for top in ["routines", "workflows"] {
        paths.extend(files_under(root, top));
    }
    for template in names(&root.join("templates")) {
        let top = format!("templates/{template}");
        paths.push(format!("{top}/channels.toml"));
        let bots: Vec<String> = names(&root.join(&top).join("bots")).collect();
        paths.extend(bots.iter().map(|b| format!("{top}/bots/{b}/bot.toml")));
        paths.extend(files_under(root, &format!("{top}/routines")));
    }
    paths
        .into_iter()
        .filter_map(|rel| read_guarded(root, &rel).map(|found| (rel, found)))
        .collect()
}

/// One guarded file, if it's a file that stays inside `root`.
pub fn read_guarded(root: &Path, rel: &str) -> Option<Found> {
    let (Ok(base), Ok(resolved)) = (root.canonicalize(), root.join(rel).canonicalize()) else {
        return None;
    };
    if !resolved.starts_with(&base) {
        return None;
    }
    match read_bytes(&resolved, MAX_GUARDED) {
        Ok(bytes) => Some(Found::Bytes(bytes)),
        Err(Unread::TooBig(_)) => {
            let len = resolved.metadata().map_or(MAX_GUARDED + 1, |m| m.len());
            Some(Found::TooBig(len.max(MAX_GUARDED + 1)))
        }
        Err(Unread::NotAFile | Unread::NotText | Unread::Io(_)) => None,
    }
}

/// A `.toml` file name in any case (macOS file systems ignore case).
fn is_toml(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
}

/// The names in a folder, without hidden ones, sorted.
fn names(dir: &Path) -> impl Iterator<Item = String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names.into_iter()
}

/// Every file under `top`, at any depth, as factory paths.
fn files_under(root: &Path, top: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut folders = vec![top.to_string()];
    while let Some(rel) = folders.pop() {
        for name in names(&root.join(&rel)) {
            let child = format!("{rel}/{name}");
            match std::fs::symlink_metadata(root.join(&child)) {
                Ok(m) if m.is_dir() => folders.push(child),
                Ok(_) => out.push(child),
                Err(_) => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn the_files_that_decide_what_bots_may_do() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for rel in [
            "forge.toml",
            "channels.toml",
            "boards.toml",
            "bots/developer/bot.toml",
            "bots/developer/system.md",
            "bots/.hidden/bot.toml",
            "policies/caps.toml",
            "policies/Upper.TOML",
            "policies/README.md",
            "routines/review.toml",
            "workflows/heal/workflow.toml",
            "mcp/servers.toml",
            "skills/grill-me/SKILL.md",
        ] {
            write(root, rel, rel);
        }
        let found = guarded_files(root);
        let paths: Vec<&str> = found.keys().map(String::as_str).collect();
        assert_eq!(
            paths,
            [
                "boards.toml",
                "bots/developer/bot.toml",
                "channels.toml",
                "forge.toml",
                "mcp/servers.toml",
                "policies/Upper.TOML",
                "policies/caps.toml",
                "routines/review.toml",
                "workflows/heal/workflow.toml",
            ]
        );
        assert!(paths.iter().all(|p| is_guarded(p)), "found means guarded");
        assert_eq!(found["forge.toml"], Found::Bytes(b"forge.toml".to_vec()));
        for unguarded in [
            "bots/developer/system.md",
            "policies/README.md",
            "skills/grill-me/SKILL.md",
            "mcp",
            "routines",
            "bots/developer/nested/bot.toml",
        ] {
            assert!(!is_guarded(unguarded), "{unguarded}");
        }
    }

    #[test]
    fn a_file_too_big_to_read_is_never_its_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let big = "x".repeat(usize::try_from(MAX_GUARDED).unwrap() + 1);
        write(dir.path(), "policies/big.toml", &big);
        assert_eq!(
            guarded_files(dir.path())["policies/big.toml"],
            Found::TooBig(MAX_GUARDED + 1)
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_file_pointing_outside_is_left_to_the_loader() {
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("bot.toml"), "x").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let bot = dir.path().join("bots/developer");
        std::fs::create_dir_all(&bot).unwrap();
        std::os::unix::fs::symlink(outside.path().join("bot.toml"), bot.join("bot.toml")).unwrap();
        assert!(guarded_files(dir.path()).is_empty());
    }
}
