//! A bot's skills (spec §5.2): its instructions name each skill it uses
//! with its description, and `read_skill` reads one when it's relevant: its
//! `SKILL.md`, or a file in its folder that `SKILL.md` points to. Only the
//! skills the bot lists, only plain files inside the skill's folder, and
//! only as forged reads them now: a change you accepted is read by the
//! next call.
//!
//! `propose_skill_change` proposes a new text for one of them: skills are
//! shared with the team through Git, so the change waits for you as a
//! proposal, shown as a diff, and nothing changes until you accept it (the
//! accept is `rpc/approvals/skill.rs`). The run goes on meanwhile. Neither
//! tool needs a permission: reading is the bot's own instructions, and a
//! proposal is itself the ask.

use super::{Outcome, Write};
use crate::host::post_approval_notice;
use crate::inside::{self, ReadError};
use forge_core::approval::{Ask, Notice, SkillChangeAsk};
use forge_core::config::{MAX_SKILL, Skill, read_skill};
use forge_core::redact::Redactor;
use forge_core::text::{Lines, unseen};
use forge_store::approvals::{self, NewApproval};
use forge_store::proposals::{self, NewProposal};
use forge_store::{StoreError, Tx, runs};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::{Component, Path};

/// A call of a skill tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillCall {
    Read(ReadSkillArgs),
    Propose(ProposeSkillArgs),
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
            Self::Propose(a) => format!("{}/{SKILL_MD}", a.skill),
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

/// A skill change, checked and ready to put in Waiting with the call's
/// result, in one transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkillProposal {
    pub ask: SkillChangeAsk,
    pub content: String,
    /// The SHA-256 of the file it was made to, in hex.
    pub base_sha256: String,
    pub run_id: String,
    pub channel: String,
    pub notice_id: String,
}

/// The run that proposes, as a proposal records it.
#[derive(Debug, Clone)]
pub struct Proposer {
    pub bot: String,
    pub run_id: String,
    pub channel: String,
    pub notice_id: String,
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
    let rel = format!("skills/{}/{SKILL_MD}", skill.id);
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
    let proposal = SkillProposal {
        // Marked when it's put in Waiting, as the run is then.
        ask: SkillChangeAsk::new(&by.bot, skill.id.as_str(), reason, true),
        content: args.content.clone(),
        base_sha256: sha256(&now),
        run_id: by.run_id,
        channel: by.channel,
        notice_id: by.notice_id,
    };
    Outcome::writing(Write::SkillChange(proposal))
}

/// Why a skill's new text can't be proposed (or kept by your edit), if it
/// can't: empty, too big, characters a diff wouldn't show you (control
/// characters but tabs and line ends, zero-width and direction ones),
/// front matter that doesn't name the skill, or what looks like a secret,
/// which Git would share.
pub fn check_text(skill: &forge_core::Slug, text: &str, secrets: &Redactor) -> Result<(), String> {
    let max = usize::try_from(MAX_SKILL).unwrap_or(usize::MAX);
    plain_text(text, max, "skills are shared through Git", secrets)?;
    read_skill(skill, text)
        .map(drop)
        .map_err(|e| format!("the SKILL.md {e}"))
}

/// Why a text proposed for a factory file can't be kept, if it can't:
/// empty, more than `max` bytes, characters a diff wouldn't show you
/// (control characters but tabs and line ends, zero-width and direction
/// ones), or what looks like a secret, which `shared` says goes where.
pub fn plain_text(text: &str, max: usize, shared: &str, secrets: &Redactor) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("the text is empty".into());
    }
    if text.len() > max {
        return Err(format!("the text is larger than {} KB", max / 1024));
    }
    // A line end is `\n` or `\r\n`: a `\r` alone sends the cursor back
    // over what the line said ([`Lines::Many`]).
    if let Some(c) = unseen(text, Lines::Many) {
        return Err(format!(
            "the text holds a character a diff wouldn't show (U+{:04X})",
            u32::from(c)
        ));
    }
    if secrets.holds_secret(text) {
        return Err(format!("the text holds what looks like a secret; {shared}"));
    }
    Ok(())
}

/// The SHA-256 of a text, in hex.
pub fn sha256(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

/// Put a checked skill change in Waiting, in the caller's transaction,
/// with a notice in the run's channel: what the model is told, and whether
/// it was proposed. A run proposes one change per skill at a time, marked
/// tainted if the run has read content from outside by now (spec §16.1).
pub fn put(tx: &mut Tx<'_>, p: &SkillProposal) -> Result<(String, bool), StoreError> {
    let mut p = p.clone();
    p.ask.tainted = runs::tainted(tx.conn(), &p.run_id)?;
    let file = p.ask.file();
    if proposals::waiting_from(tx.conn(), &p.run_id, &file)? {
        return Ok((
            format!(
                "Nothing was proposed: your change to `{}` still waits for the person; it \
                 can be proposed again once they answer it.",
                p.ask.skill
            ),
            false,
        ));
    }
    let ask = Ask::SkillChange(p.ask.clone());
    let approval = approvals::ask(
        tx,
        NewApproval {
            ask: &ask,
            run_id: Some(&p.run_id),
            call_key: None,
            requested_by: &p.ask.bot,
            channel: Some(&p.channel),
        },
    )?;
    let id = approval.id;
    proposals::add(
        tx,
        NewProposal {
            approval_id: id,
            kind: "skill",
            target_path: &file,
            origin_run_id: Some(&p.run_id),
            tainted: p.ask.tainted,
            base_sha256: &p.base_sha256,
            content: &p.content,
        },
    )?;
    let what = format!(
        "{} proposes a change to the skill {}",
        p.ask.bot, p.ask.skill
    );
    let text = format!(
        "{what}; it's in Waiting (approval {id}). Skills are shared with the team: nothing \
         changes until you accept it."
    );
    let about = Notice::Asks { id, what };
    post_approval_notice(
        tx,
        &p.notice_id,
        &p.channel,
        &text,
        Some(&p.run_id),
        "factory",
        &about,
    )?;
    Ok((
        format!(
            "Proposed the change to `{}` (approval {id}). Nothing changes until the person \
             accepts it; go on with your work.",
            p.ask.skill
        ),
        true,
    ))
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
    let folder = root.join(format!("skills/{}", skill.id));
    if let (true, Some(text)) = (
        is_builtin(root, skill),
        forge_core::browser::builtin_skill(skill.id.as_str()),
    ) {
        return if file == SKILL_MD {
            Outcome::done(format!("{SKILL_MD} (built into Forge):\n{text}"), None)
        } else {
            Outcome::refused(format!(
                "Forge's `{}` skill has only its {SKILL_MD}.",
                skill.id
            ))
        };
    }
    if !is_plain_relative(file) {
        return Outcome::refused(format!(
            "`{file}` must be a path inside the skill's folder, like `references/a.md`."
        ));
    }
    let rel = format!("skills/{}/{file}", skill.id);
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

/// Whether `skill` is Forge's own: one built in, which the factory at
/// `root` has no folder for.
fn is_builtin(root: &Path, skill: &Skill) -> bool {
    forge_core::browser::builtin_skill(skill.id.as_str()).is_some()
        && !root.join(format!("skills/{}", skill.id)).exists()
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

    #[test]
    fn the_browser_skill_is_forges_own_unless_the_factory_has_one() {
        let root = tempfile::tempdir().unwrap();
        let skills = [skill("browser")];
        let read = |a: ReadSkillArgs| read(root.path(), &skills, &a, &Redactor::default());
        let own = read(args("browser", None));
        assert!(
            own.ok && own.text.contains("forge browser goto <url>"),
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
        let skills =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../forge-dev/skills");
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
