//! Capture and validate a rename in a disposable factory, never in the live
//! folder. Trust checks and recovery use these same captured before bytes.

use super::{Failure, Pending, Rewrite, config, moved, opened, read};
use forge_core::Slug;
use forge_core::config::Found;
use std::collections::BTreeSet;
use std::io::{Read as _, Write as _};
use std::path::Path;

/// The most one file may have to be copied into the disposable factory. Those a
/// rename reads or checks have their own, smaller limit; this one is for what a
/// skill keeps beside its text, which a rename carries along unread.
const MAX_COPIED: u64 = 32 * 1024 * 1024;

pub(super) fn plan(
    root: &Path,
    folder: &str,
    new_folder: &str,
    bot: Slug,
    to: Slug,
    instructions: Vec<String>,
    trusted: std::collections::BTreeMap<String, forge_core::trust::FactoryFile>,
) -> Result<Pending, Failure> {
    let (parent, new) = crate::inside::folder::parted(new_folder);
    if opened(root, parent, new_folder)?.has(new) {
        return Err(Failure::conflict(format!(
            "{new_folder} already exists; choose another name"
        )));
    }
    opened(root, folder, folder)?;
    let snapshot = tempfile::tempdir().map_err(unread)?;
    let staged = snapshot.path();
    for top in [
        "forge.toml",
        "boards.toml",
        "channels.toml",
        "bots",
        "templates",
        "skills",
        "knowledge",
        "policies",
        "routines",
        "workflows",
        "mcp",
    ] {
        capture(root, staged, top)?;
    }
    // A bot can use a non-Markdown prompt outside the usual folders.
    for path in &instructions {
        if !staged.join(path).exists() {
            capture(root, staged, path)?;
        }
    }
    let guarded = config::guarded_files(staged);
    // The trusted side of this union includes refused deletions: absence on
    // disk must never silently remove a definition still in force.
    for (path, file) in trusted {
        if config::is_guarded(&path)
            && let Some(version) = file.trusted
            && !matches!(guarded.get(&path), Some(Found::Bytes(bytes)) if bytes == version.content())
        {
            return Err(Failure::conflict(format!(
                "{path} is missing or differs from its trusted version; settle that file before renaming"
            )));
        }
    }
    let mut files = Vec::new();
    for (path, found) in guarded {
        let Found::Bytes(bytes) = found else {
            return Err(Failure::conflict(format!(
                "{path} is too big to rename safely"
            )));
        };
        let before = String::from_utf8(bytes).map_err(unread)?;
        let after = config::renamed_bot_file(&before, &bot, &to).map_err(Failure::conflict)?;
        // Unchanged guarded files are proof too, not a fresh read later.
        files.push(Rewrite {
            path: moved(&path, folder, new_folder),
            before,
            after,
        });
    }
    let mut markdown: BTreeSet<String> = instructions.into_iter().collect();
    for top in ["bots", "skills", "templates", "knowledge"] {
        markdown_under(staged, top, &mut markdown)?;
    }
    for path in markdown {
        let before = read(staged, &path)?;
        let after = config::renamed_mentions(&before, &bot, &to);
        files.push(Rewrite {
            path: moved(&path, folder, new_folder),
            before,
            after,
        });
    }
    let plan = Pending {
        bot,
        to,
        folder: folder.into(),
        new_folder: new_folder.into(),
        files,
        local: forge_store::renamed_bots::Identity::default(),
    };
    super::apply(staged, &plan)?;
    config::load_factory(staged).map_err(|issues| {
        Failure::conflict(format!(
            "the renamed factory wouldn't load; nothing was changed: {}",
            issues
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("; ")
        ))
    })?;
    Ok(plan)
}

fn unread(e: impl std::fmt::Display) -> Failure {
    Failure::conflict(format!("can't capture the factory for rename: {e}"))
}

fn capture(root: &Path, staged: &Path, rel: &str) -> Result<(), Failure> {
    let metadata = match std::fs::symlink_metadata(root.join(rel)) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(unread(e)),
    };
    let target = staged.join(rel);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(unread)?;
    }
    if metadata.is_symlink() {
        // Preserve links for the loader to check, never traverse them. Absolute
        // internal links must point inside the disposable factory as well.
        let link = std::fs::read_link(root.join(rel)).map_err(unread)?;
        let link = link
            .strip_prefix(root)
            .map_or_else(|_| link.clone(), |p| staged.join(p));
        std::os::unix::fs::symlink(link, target).map_err(unread)?;
    } else if metadata.is_dir() {
        opened(root, rel, rel)?;
        std::fs::create_dir_all(&target).map_err(unread)?;
        for entry in std::fs::read_dir(root.join(rel)).map_err(unread)? {
            let entry = entry.map_err(unread)?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') {
                capture(root, staged, &format!("{rel}/{name}"))?;
            }
        }
    } else {
        let file = crate::inside::open_unlinked(root, rel).map_err(unread)?;
        let mut bytes = Vec::new();
        file.take(MAX_COPIED + 1)
            .read_to_end(&mut bytes)
            .map_err(unread)?;
        if bytes.len() as u64 > MAX_COPIED {
            return Err(Failure::conflict(format!(
                "{rel} is too big to rename safely"
            )));
        }
        std::fs::File::create(target)
            .map_err(unread)?
            .write_all(&bytes)
            .map_err(unread)?;
    }
    Ok(())
}

fn markdown_under(root: &Path, rel: &str, found: &mut BTreeSet<String>) -> Result<(), Failure> {
    let metadata = match std::fs::symlink_metadata(root.join(rel)) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(unread(e)),
    };
    if metadata.is_symlink() {
        return Ok(());
    }
    if metadata.is_dir() {
        opened(root, rel, rel)?;
        for entry in std::fs::read_dir(root.join(rel)).map_err(unread)? {
            let name = entry
                .map_err(unread)?
                .file_name()
                .to_string_lossy()
                .into_owned();
            if !name.starts_with('.') {
                markdown_under(root, &format!("{rel}/{name}"), found)?;
            }
        }
    } else if Path::new(rel)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
    {
        found.insert(rel.into());
    }
    Ok(())
}
