//! The templates installed in a factory (spec §13.2, ADR 21): each folder
//! under `templates/`, named by its `template.toml`. Their bots, channels
//! and automations load beside the factory's own (`bots.rs`, `load.rs`,
//! `automations.rs`).

use super::{Files, Issues};
use crate::ids::Slug;
use crate::template::{FOLDER, TEMPLATE_TOML, TemplateToml};
use std::path::Path;

/// The Forge this is, for a template's `requires.forge`.
const OURS: &str = env!("CARGO_PKG_VERSION");

/// The installed templates, by name, sorted; one with any issue isn't one
/// (its issues are recorded).
pub(super) fn load(root: &Path, files: Files<'_>, issues: &mut Issues) -> Vec<Slug> {
    let Ok(entries) = std::fs::read_dir(root.join(FOLDER)) else {
        return Vec::new();
    };
    let mut folders: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() || t.is_symlink()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    folders.sort();
    folders
        .into_iter()
        .filter_map(|folder| one(root, files, &folder, issues))
        .collect()
}

fn one(root: &Path, files: Files<'_>, folder: &str, issues: &mut Issues) -> Option<Slug> {
    let rel_dir = format!("{FOLDER}/{folder}");
    if !super::resolves_inside(root, &root.join(&rel_dir)) {
        issues.push(&rel_dir, "points outside the factory folder");
        return None;
    }
    let rel = format!("{rel_dir}/{TEMPLATE_TOML}");
    let Some(text) = files.text(root, &rel, issues) else {
        issues.push(&rel, "is missing: an installed template has one");
        return None;
    };
    let about = match TemplateToml::parse(&text, OURS) {
        Ok(about) => about,
        Err(why) => {
            issues.push(&rel, why);
            return None;
        }
    };
    let name = about.template.name;
    if name.as_str() != folder {
        issues.push(
            &rel,
            format!("template.name `{name}` must match its folder name `{folder}`"),
        );
        return None;
    }
    Some(name)
}

#[cfg(test)]
mod tests;
