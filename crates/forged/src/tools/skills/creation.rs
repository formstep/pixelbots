//! A new skill proposal creates only a factory entry point. Assignment,
//! permissions and changes to existing skills have separate paths.
use super::{Outcome, ProposeSkillArgs, Proposed, Proposer, Proposing, Write};
use crate::tools::proposals::reason;
use forge_core::Slug;
use forge_core::approval::SkillChangeAsk;
use forge_core::config::{after_front_matter, builtin_skill};
use forge_core::redact::Redactor;
use serde_json::Value;
use std::io::ErrorKind;
use std::path::Path;

pub fn spec() -> (&'static str, Value) {
    (
        "Propose a new reusable factory skill after checking existing skills with read_knowledge. Provide a fresh id, the complete SKILL.md with matching name, description and instructions, and a reason with evidence. The person reviews it before creation. It assigns no pixelbot and grants no permissions.",
        super::propose_spec().1,
    )
}

pub fn propose(root: &Path, args: ProposeSkillArgs, by: Proposer, secrets: &Redactor) -> Outcome {
    let Ok(id) = Slug::new(args.skill) else {
        return Outcome::refused("Nothing was proposed. Use a skill id like release-notes.");
    };
    if let Err(why) = check(&id, &args.content, secrets).and_then(|()| free(root, &id)) {
        return Outcome::refused(format!("Nothing was proposed. {why}."));
    }
    let reason = match reason(&args.reason, secrets) {
        Ok(reason) => reason,
        Err(why) => return Outcome::refused(why),
    };
    let ask = SkillChangeAsk {
        create: true,
        ..SkillChangeAsk::new(&by.bot, id.as_str(), &reason, true)
    };
    Outcome::writing(Write::Proposal(Proposed::new(
        Proposing::Skill(ask),
        args.content,
        String::new(),
        by,
    )))
}

pub fn check(id: &Slug, text: &str, secrets: &Redactor) -> Result<(), String> {
    super::check_text(id, text, secrets)?;
    let body = after_front_matter(text);
    if body == text || body.trim().is_empty() {
        return Err("the new skill needs instructions after its front matter".into());
    }
    Ok(())
}

/// Called on proposal, preview and acceptance. No existing folder can
/// supply files to a new skill, even if its entry point is missing.
fn free(root: &Path, id: &Slug) -> Result<(), String> {
    reserved(root, id)?;
    available(root, id)
}

/// The file is published before its approval is answered. On retry only
/// an exact, single-file folder counts as our unfinished publication.
pub enum Publication {
    Pending,
    Written,
}

pub fn publication(root: &Path, id: &Slug, text: &str) -> Result<Publication, String> {
    reserved(root, id)?;
    if let Err(why) = available(root, id) {
        let rel = format!("skills/{id}/SKILL.md");
        let current = crate::inside::read_unlinked(root, &rel, forge_core::config::MAX_SKILL);
        if current.is_ok_and(|s| s == text)
            && root
                .join(format!("skills/{id}"))
                .read_dir()
                .is_ok_and(|mut entries| {
                    entries
                        .next()
                        .is_some_and(|entry| entry.is_ok_and(|e| e.file_name() == "SKILL.md"))
                        && entries.next().is_none()
                })
        {
            return Ok(Publication::Written);
        }
        return Err(why);
    }
    Ok(Publication::Pending)
}

fn reserved(root: &Path, id: &Slug) -> Result<(), String> {
    if builtin_skill(id.as_str()).is_some() {
        return Err(format!("Pixelbots already provides {id}"));
    }

    let templates = root.join(forge_core::template::FOLDER);
    if directory(&templates)? {
        let entries = templates
            .read_dir()
            .map_err(|e| format!("cannot inspect templates ({e})"))?;
        for entry in entries {
            let entry = entry.map_err(|e| format!("cannot inspect a template ({e})"))?;
            if Slug::new(entry.file_name().to_string_lossy()).is_ok()
                && !entry
                    .file_type()
                    .map_err(|e| format!("cannot inspect a template ({e})"))?
                    .is_file()
                && directory(&entry.path())?
            {
                available(&entry.path(), id)?;
            }
        }
    }
    Ok(())
}

fn available(root: &Path, id: &Slug) -> Result<(), String> {
    let skills = root.join("skills");
    if directory(&skills)? && directory(&skills.join(id.as_str()))? {
        return Err(format!("a skill folder named {id} already exists"));
    }
    Ok(())
}

/// Missing is fine. A link, an unreadable path or another kind of
/// entry cannot establish that a name is available.
fn directory(path: &Path) -> Result<bool, String> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        _ => Err("cannot verify a plain folder for this skill".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    #[test]
    fn checks_the_name_body_and_reason_before_asking() {
        let root = tempfile::tempdir().unwrap();
        let secret = "local-private-token";
        let secrets = Redactor::new([secret.to_string()]);
        let body = "---\nname: demo\ndescription: demo\n---\n";
        for (id, instructions, why, rejection) in [
            ("../demo", "Read", "Why", "skill id"),
            ("demo", "", "Why", "needs instructions"),
            ("wrong", "Read", "Why", "name"),
            ("demo", secret, "Why", "secret"),
            ("demo", "Read", "", "say why"),
            ("demo", "Read", secret, "secret"),
        ] {
            let args = ProposeSkillArgs {
                skill: id.into(),
                content: format!("{body}{instructions}"),
                reason: why.into(),
            };
            let by = Proposer {
                bot: "tester".into(),
                run_id: "run".into(),
                channel: "all".into(),
                notice_id: "notice".into(),
            };
            let result = propose(root.path(), args, by, &secrets);
            assert!(
                !result.ok && result.text.contains(rejection),
                "{}",
                result.text
            );
        }
    }

    #[test]
    fn reserves_the_factory_template_and_builtin_names_even_without_entry_points() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path();
        let available = |id| free(path, &Slug::new(id).unwrap());
        fs::create_dir_all(path.join("templates/user/skills/tester")).unwrap();
        fs::create_dir_all(path.join("skills/release")).unwrap();
        available("new").unwrap();
        available("tester").unwrap_err();
        available("release").unwrap_err();
        available("retrospective").unwrap_err();
        symlink("release", path.join("skills/other")).unwrap();
        available("other").unwrap_err();
    }
}
