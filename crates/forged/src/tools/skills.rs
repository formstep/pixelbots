//! A bot's skills (spec §5.2): its instructions name each skill it uses
//! with its description, and `read_skill` reads one when it's relevant: its
//! `SKILL.md`, or a file in its folder that `SKILL.md` points to. Only the
//! skills the bot lists, only plain files inside the skill's folder, and
//! only as forged reads them now: a change you accepted is read by the
//! next call. The others it looks up with `read_knowledge`
//! ([`super::knowledge::reading`]).
//!
//! `propose_skill_change` proposes a new text for one of them: skills are
//! shared with the team through Git, so the change waits for you as a
//! proposal ([`super::proposals`]), shown as a diff, and nothing changes
//! until you accept it (the accept is `rpc/approvals/proposed.rs`). The run
//! goes on meanwhile. Neither
//! tool needs a permission: reading is the bot's own instructions, and a
//! proposal is itself the ask.

pub mod creation;

use super::proposals::{Proposed, Proposer, Proposing, plain_text};
use super::{Outcome, Write};
use crate::inside;
use forge_core::Slug;
use forge_core::approval::SkillChangeAsk;
use forge_core::config::{Factory, MAX_SKILL, Skill, read_skill, read_skill_without};
use forge_core::redact::Redactor;
use forge_core::template;
use forge_core::text::{Lines, unseen};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Component, Path};

/// A call of a skill tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillCall {
    Read(ReadSkillArgs),
    Propose(ProposeSkillArgs),
    Create(ProposeSkillArgs),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposeSkillArgs {
    pub skill: String,
    /// The whole new text of its SKILL.md.
    pub content: String,
    pub reason: String,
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
            Self::Propose(a) | Self::Create(a) => format!("{}/{SKILL_MD}", a.skill),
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

/// What the model is told about `propose_skill_change`.
pub fn propose_spec() -> (&'static str, Value) {
    (
        "Propose a change to one of your skills, when you found it wrong or missing a step: \
         the whole new text of its SKILL.md, front matter included, with why. Skills are \
         shared with the team, so the person sees the change as a diff and nothing changes \
         until they accept it; go on with your work meanwhile. One proposal per skill waits \
         at a time.",
        json!({
            "type": "object",
            "properties": {
                "skill": { "type": "string", "description": "The skill's name, e.g. `test-design`" },
                "content": { "type": "string", "description": "The complete new SKILL.md" },
                "reason": { "type": "string", "description": "Why, in a sentence or two, shown with the change" }
            },
            "required": ["skill", "content", "reason"],
            "additionalProperties": false
        }),
    )
}

/// Check a proposed skill change against `skills` in the factory at
/// `root`. Refused: a skill the bot doesn't list, a text that's empty, too
/// big, the same as the file's, or whose front matter doesn't name the
/// skill, a text that holds a secret, and a file Forge won't read. Blocking:
/// file system work.
pub fn propose(
    root: &Path,
    skills: &[Skill],
    args: &ProposeSkillArgs,
    by: Proposer,
    secrets: &Redactor,
) -> Outcome {
    let Some(skill) = skills.iter().find(|s| s.id.as_str() == args.skill) else {
        let yours: Vec<&str> = skills.iter().map(|s| s.id.as_str()).collect();
        return Outcome::refused(format!(
            "`{}` isn't one of your skills; you may propose changes to: {}.",
            args.skill,
            yours.join(", ")
        ));
    };
    let rel = format!("{}/{SKILL_MD}", skill.dir());
    if is_builtin(root, skill) {
        return Outcome::refused(format!(
            "Nothing was proposed: `{0}` is Forge's own skill, which can't be changed here. \
             Say in the chat what it should say instead: a factory with a skills/{0}/{SKILL_MD} \
             of its own uses that one.",
            skill.id
        ));
    }
    if let Err(why) = check_text(&skill.id, &args.content, secrets) {
        return Outcome::refused(format!("Nothing was proposed: {why}."));
    }
    let reason = args.reason.trim();
    if reason.is_empty() {
        return Outcome::refused("Nothing was proposed: say why, in `reason`.");
    }
    if unseen(reason, Lines::One).is_some() {
        return Outcome::refused(
            "Nothing was proposed: say why in plain words, on one line, with nothing hidden.",
        );
    }
    if secrets.holds_secret(reason) {
        return Outcome::refused(
            "Nothing was proposed: the reason holds what looks like a secret; say it without.",
        );
    }
    let now = match inside::read(root, &rel, MAX_SKILL) {
        Ok(text) => text,
        Err(e) => {
            return Outcome::refused(format!("Nothing was proposed: {rel} can't be read: {e}."));
        }
    };
    if now == args.content {
        return Outcome::refused("Nothing was proposed: that's the skill's text as it is.");
    }
    // Marked when it's put in Waiting, as the run is then.
    let ask = SkillChangeAsk {
        template: skill.template.as_ref().map(ToString::to_string),
        ..SkillChangeAsk::new(&by.bot, skill.id.as_str(), reason, true)
    };
    let proposed = Proposed::new(
        Proposing::Skill(ask),
        args.content.clone(),
        sha256(&now),
        by,
    );
    Outcome::writing(Write::Proposal(proposed))
}

/// Why a skill's new text can't be proposed (or kept by your edit), if it
/// can't: empty, too big, characters a diff wouldn't show you (control
/// characters but tabs and line ends, zero-width and direction ones),
/// front matter that doesn't name the skill, or what looks like a secret,
/// which Git would share.
pub fn check_text(skill: &Slug, text: &str, secrets: &Redactor) -> Result<(), String> {
    let max = usize::try_from(MAX_SKILL).unwrap_or(usize::MAX);
    plain_text(text, max, "skills are shared through Git", secrets)?;
    read_skill(skill, text)
        .map(drop)
        .map_err(|e| format!("the SKILL.md {e}"))
}

/// The SHA-256 of a text, in hex.
pub fn sha256(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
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
    if let (true, Some(text)) = (
        is_builtin(root, skill),
        forge_core::config::builtin_skill(skill.id.as_str()),
    ) {
        return if file == SKILL_MD {
            Outcome::done(format!("{SKILL_MD} (built into Pixelbots):\n{text}"), None)
        } else {
            Outcome::refused(format!(
                "Forge's `{}` skill has only its {SKILL_MD}.",
                skill.id
            ))
        };
    }
    match text_of(root, skill, file) {
        Ok(text) => {
            let text = secrets.redact(&text);
            Outcome::done(format!("{}/{file}:\n{text}", skill.dir()), None)
        }
        Err(why) => Outcome::refused(why),
    }
}

/// The text of `file` in the folder of `skill`, in the factory at `root`: a
/// plain file reached through no link, and not a hidden one: `.env` and
/// `.git` are no part of a skill. The error is what the model is told.
/// Blocking: file system work.
pub fn text_of(root: &Path, skill: &Skill, file: &str) -> Result<String, String> {
    if !is_plain_relative(file) {
        return Err(format!(
            "`{file}` must be a path inside the skill's folder, like `references/a.md`, with \
             nothing hidden in it."
        ));
    }
    let rel = format!("{}/{file}", skill.dir());
    inside::read_unlinked(root, &rel, MAX_SKILL).map_err(|e| format!("{rel} can't be read: {e}."))
}

/// The `SKILL.md` of `skill`, Forge's own included; none if it can't be read.
/// Blocking: file system work.
pub fn whole(root: &Path, skill: &Skill) -> Option<String> {
    if is_builtin(root, skill) {
        return forge_core::config::builtin_skill(skill.id.as_str()).map(ToString::to_string);
    }
    text_of(root, skill, SKILL_MD).ok()
}

/// Every skill in `factory`, whichever bot lists it: its own, then each
/// installed template's, by name, described without `secrets`. One that
/// couldn't be used is left out. Blocking: file system work.
pub fn all(factory: &Factory, secrets: &Redactor) -> Vec<Skill> {
    let root = factory.root.as_path();
    let mut found = Vec::new();
    for template in std::iter::once(None).chain(factory.templates.iter().map(Some)) {
        let top = template::top(template);
        for id in folders(&root.join(format!("{top}skills"))) {
            let named = Skill {
                id,
                description: String::new(),
                template: template.cloned(),
            };
            let Ok(text) = text_of(root, &named, SKILL_MD) else {
                continue;
            };
            let read = read_skill_without(&named.id, &text, secrets);
            if let Ok(Skill { description, .. }) = read {
                found.push(Skill {
                    description,
                    ..named
                });
            }
        }
    }
    found
}

/// The names in `dir` that a skill's folder can have, sorted.
fn folders(dir: &Path) -> Vec<Slug> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let names = entries.filter_map(|entry| entry.file_name().into_string().ok());
    let mut names: Vec<Slug> = names.filter_map(|name| Slug::new(name).ok()).collect();
    names.sort();
    names
}

/// Whether `skill` is Forge's own: one built in, which the factory at
/// `root` has no folder for.
fn is_builtin(root: &Path, skill: &Skill) -> bool {
    forge_core::config::builtin_skill(skill.id.as_str()).is_some()
        && !root.join(skill.dir()).exists()
}

/// A relative path that stays where it starts and has no hidden part: no
/// `..`, no root, nothing that starts with a `.`.
fn is_plain_relative(path: &str) -> bool {
    let plain = |part: Component<'_>| match part {
        Component::Normal(name) => !name.as_encoded_bytes().starts_with(b"."),
        _ => false,
    };
    !path.is_empty() && Path::new(path).components().all(plain)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn skill(id: &str) -> Skill {
        Skill {
            id: Slug::new(id).unwrap(),
            description: "d".into(),
            template: None,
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
        for hidden in [".env", ".git/config", "references/.env"] {
            write(&format!("skills/tests/{hidden}"), "PASSWORD=hunter2");
        }
        write("skills/other/SKILL.md", "Not yours.");
        write("forge.toml", "[factory]");
        std::fs::write(outside.path().join("SKILL.md"), "outside").unwrap();
        symlink(
            outside.path().join("SKILL.md"),
            root.path().join("skills/tests/away.md"),
        )
        .unwrap();
        symlink(outside.path(), root.path().join("skills/far")).unwrap();
        symlink(".git", root.path().join("skills/tests/shown")).unwrap();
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
            (args("tests", Some(".env")), "with nothing hidden in it"),
            (
                args("tests", Some(".git/config")),
                "with nothing hidden in it",
            ),
            (
                args("tests", Some("references/.env")),
                "with nothing hidden in it",
            ),
            (
                args("tests", Some("shown/config")),
                "it isn't a plain file in the folder",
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

    #[test]
    fn the_browser_skill_is_forges_own_unless_the_factory_has_one() {
        let root = tempfile::tempdir().unwrap();
        let skills = [skill("browser")];
        let read = |a: ReadSkillArgs| read(root.path(), &skills, &a, &Redactor::default());
        let own = read(args("browser", None));
        assert!(
            own.ok && own.text.contains("pixelbots browser goto <url>"),
            "{}",
            own.text
        );
        assert!(!read(args("browser", Some("references/a.md"))).ok);
        let by = Proposer {
            bot: "qa".into(),
            run_id: "r".into(),
            channel: "all".into(),
            notice_id: "n".into(),
        };
        let proposed = ProposeSkillArgs {
            skill: "browser".into(),
            content: "---\nname: browser\n---\nBetter.\n".into(),
            reason: "clearer".into(),
        };
        let refused = propose(root.path(), &skills, &proposed, by, &Redactor::default());
        assert!(
            !refused.ok && refused.text.contains("`browser` is Forge's own skill"),
            "{}",
            refused.text
        );
        let folder = root.path().join("skills/browser");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("SKILL.md"), "---\nname: browser\n---\nOurs.\n").unwrap();
        assert_eq!(
            read(args("browser", None)).text,
            "skills/browser/SKILL.md:\n---\nname: browser\n---\nOurs.\n"
        );
    }

    /// Forge's own skills pass the checks a factory's do.
    #[test]
    fn forges_built_in_skills_pass_the_checks_a_proposal_gets() {
        let id = Slug::new("browser").unwrap();
        check_text(&id, forge_core::browser::SKILL, &Redactor::default()).unwrap();
    }

    /// A character a diff wouldn't show could hide what a skill tells a
    /// model from the person who accepts it.
    #[test]
    fn a_skill_text_a_diff_would_hide_part_of_is_refused() {
        let id = Slug::new("tests").unwrap();
        let none = Redactor::new(Vec::<String>::new());
        let base = "---\nname: tests\ndescription: d\n---\nRun them.\n";
        let fine = [
            base.to_string(),
            base.replace('\n', "\r\n"),
            base.replace("Run", "\tRun"),
            format!("{base}Ünïcödé, emoji 🧪, CJK 测试.\n"),
        ];
        for text in &fine {
            assert_eq!(check_text(&id, text, &none), Ok(()), "{text:?}");
        }
        for (hidden, code) in [
            ('\u{E0041}', "U+E0041"),
            ('\u{2060}', "U+2060"),
            ('\u{2064}', "U+2064"),
            ('\u{00AD}', "U+00AD"),
            ('\u{061C}', "U+061C"),
            ('\u{200D}', "U+200D"),
            ('\u{202E}', "U+202E"),
            ('\u{FEFF}', "U+FEFF"),
            ('\u{1b}', "U+001B"),
            ('\u{7f}', "U+007F"),
            ('\r', "U+000D"),
        ] {
            let text = base.replace("Run them", &format!("Run{hidden} them"));
            let why = check_text(&id, &text, &none).unwrap_err();
            assert!(why.contains(code), "{code}: {why}");
        }
    }

    /// Forge's own skills can each be changed by a proposal: none holds
    /// what a proposed text may not.
    #[test]
    fn the_forge_dev_skills_pass_the_checks_a_proposal_gets() {
        let skills = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../forge/skills");
        let none = Redactor::new(Vec::<String>::new());
        let mut seen = 0;
        for entry in std::fs::read_dir(&skills).unwrap() {
            let folder = entry.unwrap().path();
            let Ok(text) = std::fs::read_to_string(folder.join(SKILL_MD)) else {
                continue;
            };
            let name = folder.file_name().unwrap().to_string_lossy().into_owned();
            let id = Slug::new(&name).unwrap();
            assert_eq!(check_text(&id, &text, &none), Ok(()), "{name}");
            seen += 1;
        }
        assert!(seen >= 4, "{seen}");
    }
}
