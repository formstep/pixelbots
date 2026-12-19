//! The templates installed in a factory (spec §13.2, ADR 21): each folder
//! under `templates/`, named by its `template.toml`. Their bots, channels
//! and automations load beside the factory's own (`bots.rs`, `load.rs`,
//! `automations.rs`); a skill of theirs is a folder in their own
//! `skills/`, whose name no other may have ([`check_skills`]).

use super::{Files, Issues};
use crate::ids::Slug;
use crate::template::{FOLDER, TEMPLATE_TOML, TemplateToml};
use std::collections::BTreeMap;
use std::path::Path;

/// The Forge this is, for a template's `requires.forge`.
const OURS: &str = env!("CARGO_PKG_VERSION");

/// The installed templates, by name, sorted; one with any issue isn't one
/// (its issues are recorded).
pub(super) fn load(root: &Path, files: Files<'_>, issues: &mut Issues) -> Vec<Slug> {
    super::folders(&root.join(FOLDER))
        .into_iter()
        .filter_map(|folder| one(root, files, &folder, issues))
        .collect()
}

/// A skill of an installed template whose name the factory's `skills/`
/// or an earlier template's has too is refused there, as a bot's is: a
/// skill is named alone wherever it's listed (ADR 21).
pub(super) fn check_skills(root: &Path, templates: &[Slug], issues: &mut Issues) {
    let mut first = BTreeMap::<String, String>::new();
    for template in std::iter::once(None).chain(templates.iter().map(Some)) {
        let dir = format!("{}skills", crate::template::top(template));
        for skill in super::folders(&root.join(&dir)) {
            let here = format!("{dir}/{skill}");
            match (first.get(&skill), template) {
                (Some(other), Some(t)) => issues.push(
                    &here,
                    format!("skill `{skill}` is also {other}: rename this one (`{t}-{skill}`)"),
                ),
                _ => {
                    first.insert(skill, here);
                }
            }
        }
    }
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
