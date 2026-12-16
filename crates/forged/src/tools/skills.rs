//! A bot's skills (spec §5.2): its instructions name each skill it uses
//! with its description, and `read_skill` reads one when it's relevant: its
//! `SKILL.md`, or a file in its folder that `SKILL.md` points to. Only the
//! skills the bot lists, only plain files inside the skill's folder, and
//! only as forged reads them now: a change you accepted is read by the
//! next call. Reading its own skills needs no permission.

use super::Outcome;
use crate::inside::{self, ReadError};
use forge_core::config::{MAX_SKILL, Skill};
use forge_core::redact::Redactor;
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::{Component, Path};

/// A call of a skill tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillCall {
    Read(ReadSkillArgs),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReadSkillArgs {
    pub skill: String,
    /// A file in the skill's folder; `SKILL.md` if none.
    #[serde(default)]
    pub file: Option<String>,
}

impl SkillCall {
    /// What the call reads, for the run's journal: `test-design/SKILL.md`.
    pub fn target(&self) -> String {
        match self {
            Self::Read(a) => format!("{}/{}", a.skill, a.file.as_deref().unwrap_or(SKILL_MD)),
        }
    }
}

const SKILL_MD: &str = "SKILL.md";

/// What the model is told about `read_skill`.
pub fn spec() -> (&'static str, Value) {
    (
        "Read one of your skills (listed in your instructions) when its description fits the \
         work: its SKILL.md, or a file in its folder that SKILL.md points to.",
        json!({
            "type": "object",
            "properties": {
                "skill": { "type": "string", "description": "The skill's name, e.g. `test-design`" },
                "file": { "type": "string", "description": "A file in the skill's folder, e.g. `references/fixtures.md`; default `SKILL.md`" }
            },
            "required": ["skill"],
            "additionalProperties": false
        }),
    )
}

/// Read a file of one of `skills` from the factory at `root`. Blocking:
/// file system work.
pub fn read(root: &Path, skills: &[Skill], args: &ReadSkillArgs, secrets: &Redactor) -> Outcome {
    let Some(skill) = skills.iter().find(|s| s.id.as_str() == args.skill) else {
        let yours: Vec<&str> = skills.iter().map(|s| s.id.as_str()).collect();
        return Outcome::refused(format!(
            "`{}` isn't one of your skills; they are: {}.",
            args.skill,
            yours.join(", ")
        ));
    };
    let file = args.file.as_deref().unwrap_or(SKILL_MD);
    if !is_plain_relative(file) {
        return Outcome::refused(format!(
            "`{file}` must be a path inside the skill's folder, like `references/a.md`."
        ));
    }
    let rel = format!("skills/{}/{file}", skill.id);
    let folder = root.join(format!("skills/{}", skill.id));
    let text = match inside::holds(root, &folder) {
        Ok(true) => inside::read(&folder, file, MAX_SKILL),
        Ok(false) => Err(ReadError::NotPlain),
        Err(e) => Err(e.into()),
    };
    match text {
        Ok(text) => Outcome::done(format!("{rel}:\n{}", secrets.redact(&text)), None),
        Err(e) => Outcome::refused(format!("{rel} can't be read: {e}.")),
    }
}

/// A relative path that stays where it starts: no `..`, no root.
fn is_plain_relative(path: &str) -> bool {
    !path.is_empty()
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::Slug;
    use std::os::unix::fs::symlink;

    fn skill(id: &str) -> Skill {
        Skill {
            id: Slug::new(id).unwrap(),
            description: "d".into(),
        }
    }

    fn args(skill: &str, file: Option<&str>) -> ReadSkillArgs {
        ReadSkillArgs {
            skill: skill.into(),
            file: file.map(String::from),
        }
    }

    #[test]
    fn a_bot_reads_its_own_skills_files_and_nothing_else() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let write = |rel: &str, text: &str| {
            let p = root.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write(
            "skills/tests/SKILL.md",
            "---\nname: tests\n---\nUse token sk-live-1.\n",
        );
        write("skills/tests/references/a.md", "More.");
        write("skills/other/SKILL.md", "Not yours.");
        write("forge.toml", "[factory]");
        std::fs::write(outside.path().join("SKILL.md"), "outside").unwrap();
        symlink(
            outside.path().join("SKILL.md"),
            root.path().join("skills/tests/away.md"),
        )
        .unwrap();
        symlink(outside.path(), root.path().join("skills/far")).unwrap();
        let skills = [skill("tests"), skill("far")];
        let secrets = Redactor::new(["sk-live-1".to_string()]);
        let read = |a: ReadSkillArgs| read(root.path(), &skills, &a, &secrets);

        let done = read(args("tests", None));
        assert!(done.ok);
        assert_eq!(
            done.text,
            "skills/tests/SKILL.md:\n---\nname: tests\n---\nUse token [redacted].\n"
        );
        assert_eq!(
            read(args("tests", Some("references/a.md"))).text,
            "skills/tests/references/a.md:\nMore."
        );

        for (a, why) in [
            (
                args("other", None),
                "`other` isn't one of your skills; they are: tests, far.",
            ),
            (
                args("tests", Some("../other/SKILL.md")),
                "`../other/SKILL.md` must be a path inside the skill's folder",
            ),
            (
                args("tests", Some("/etc/passwd")),
                "`/etc/passwd` must be a path inside the skill's folder",
            ),
            (
                args("tests", Some("away.md")),
                "it isn't a plain file in the folder",
            ),
            (
                args("tests", Some("references")),
                "it isn't a plain file in the folder",
            ),
            (args("tests", Some("none.md")), "there's no such file"),
            (args("far", None), "it isn't a plain file in the folder"),
        ] {
            let refused = read(a.clone());
            assert!(!refused.ok, "{a:?}");
            assert!(refused.text.contains(why), "{a:?}: {}", refused.text);
        }
    }
}
