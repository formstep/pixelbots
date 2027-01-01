//! Skills (spec §3, §5.2): `skills/<id>/SKILL.md` in the Agent Skills
//! format, front matter with `name` and `description`, then the
//! instructions. A bot lists the skills it uses; its runs are told each
//! one's name and description, and read the rest when it's relevant.
//!
//! Only the two keys Forge needs are read from the front matter: a plain,
//! quoted or block (`>`, `|`) scalar each. Other keys, nested ones too, are
//! left as they are.

use crate::ids::Slug;
use crate::redact::Redactor;
use crate::text::hides;

/// These texts ship with Pixelbots. A named factory skill takes precedence
/// on assignment. Knowledge can also read the shipped original explicitly.
pub const CORE_SKILLS: &[(&str, &str)] = &[
    ("browser", crate::browser::SKILL),
    (
        "skill-creator",
        include_str!("../../skills/skill-creator/SKILL.md"),
    ),
    (
        "skill-evaluator",
        include_str!("../../skills/skill-evaluator/SKILL.md"),
    ),
    (
        "factory-auditor",
        include_str!("../../skills/factory-auditor/SKILL.md"),
    ),
    (
        "knowledge-maintainer",
        include_str!("../../skills/knowledge-maintainer/SKILL.md"),
    ),
    (
        "retrospective",
        include_str!("../../skills/retrospective/SKILL.md"),
    ),
    (
        "automation-advisor",
        include_str!("../../skills/automation-advisor/SKILL.md"),
    ),
];

pub fn builtin_skill(id: &str) -> Option<&'static str> {
    CORE_SKILLS
        .iter()
        .find_map(|&(name, text)| (name == id).then_some(text))
}

/// The largest `SKILL.md` Forge reads, in bytes.
pub const MAX_SKILL: u64 = 64 * 1024;

/// The longest a skill's description gets in a run's instructions, in
/// characters; a longer one is cut.
pub const MAX_DESCRIPTION: usize = 300;

/// A skill a bot uses, as its runs are told about it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Skill {
    pub id: Slug,
    /// One line, cleaned: no control characters, at most
    /// [`MAX_DESCRIPTION`] characters.
    pub description: String,
    /// The installed template whose `skills/` it's in; the factory's own
    /// if none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<Slug>,
}

impl Skill {
    /// Its folder in the factory: `skills/<id>`, or
    /// `templates/<template>/skills/<id>`.
    pub fn dir(&self) -> String {
        let top = crate::template::top(self.template.as_ref());
        format!("{top}skills/{}", self.id)
    }
}

/// Why a `SKILL.md` can't be used.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SkillError {
    #[error(
        "has no front matter: start it with `---`, then `name:` and `description:`, then `---`"
    )]
    NoFrontMatter,
    #[error("its front matter has no `{0}`")]
    Missing(&'static str),
    #[error("its front matter's name `{name}` isn't the skill's folder `{id}`")]
    Name { name: String, id: String },
}

/// The skill `id` as its `SKILL.md` text describes it.
pub fn read_skill(id: &Slug, text: &str) -> Result<Skill, SkillError> {
    let description = description(id, text)?;
    Ok(described(id, &description))
}

/// [`read_skill`], its description without `secrets`: they're looked for
/// before it's cut, so that no part of one is left at its end.
pub fn read_skill_without(id: &Slug, text: &str, secrets: &Redactor) -> Result<Skill, SkillError> {
    let description = description(id, text)?;
    Ok(described(id, &secrets.redact(&description)))
}

/// What the `SKILL.md` of `id` says it's for, on one line, uncut.
fn description(id: &Slug, text: &str) -> Result<String, SkillError> {
    let (name, description) = front_matter(text)?;
    if name != id.as_str() {
        return Err(SkillError::Name {
            name: cut(&one_line(&name), MAX_DESCRIPTION),
            id: id.to_string(),
        });
    }
    Ok(one_line(&description))
}

fn described(id: &Slug, description: &str) -> Skill {
    Skill {
        id: id.clone(),
        description: cut(description, MAX_DESCRIPTION),
        template: None,
    }
}

/// The `name` and `description` of a `SKILL.md`'s front matter, as written.
pub fn front_matter(text: &str) -> Result<(String, String), SkillError> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return Err(SkillError::NoFrontMatter);
    }
    let block: Vec<&str> = lines
        .by_ref()
        .take_while(|l| l.trim_end() != "---")
        .collect();
    let (mut name, mut description) = (None, None);
    let mut i = 0;
    while i < block.len() {
        let line = block[i];
        i += 1;
        // Only top-level keys; indented lines belong to the key above.
        if line.starts_with([' ', '\t']) {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let slot = match key.trim() {
            "name" => &mut name,
            "description" => &mut description,
            _ => continue,
        };
        let value = value.trim();
        let read = if let Some(style) = value.strip_prefix(['>', '|']).map(|_| value) {
            let body: Vec<&str> = block[i..]
                .iter()
                .take_while(|l| l.trim().is_empty() || l.starts_with([' ', '\t']))
                .copied()
                .collect();
            i += body.len();
            let joiner = if style.starts_with('>') { " " } else { "\n" };
            body.iter()
                .map(|l| l.trim())
                .collect::<Vec<_>>()
                .join(joiner)
                .trim()
                .to_string()
        } else {
            unquoted(value)
        };
        *slot = Some(read);
    }
    let name = name
        .filter(|n| !n.is_empty())
        .ok_or(SkillError::Missing("name"))?;
    let description = description
        .filter(|d| !d.is_empty())
        .ok_or(SkillError::Missing("description"))?;
    Ok((name, description))
}

/// What a `SKILL.md` says after its front matter; all of it if it has none.
pub fn after_front_matter(text: &str) -> &str {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let mut lines = text.split_inclusive('\n');
    let Some(first) = lines.next().filter(|l| l.trim_end() == "---") else {
        return text;
    };
    let mut end = first.len();
    for line in lines {
        end += line.len();
        if line.trim_end() == "---" {
            return text[end..].trim_start_matches(['\r', '\n']);
        }
    }
    text
}

/// A plain or quoted scalar's text.
fn unquoted(value: &str) -> String {
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|v| v.strip_suffix(quote))
        {
            return inner.to_string();
        }
    }
    // A comment after a plain scalar isn't part of it.
    value.split(" #").next().unwrap_or(value).trim().to_string()
}

/// `text` as one line: whitespace runs become one space, and characters
/// that move the cursor, hide or reorder text are dropped.
fn one_line(text: &str) -> String {
    let hidden = |c: char| c.is_control() && !c.is_whitespace() || hides(c);
    let shown: String = text.chars().filter(|c| !hidden(*c)).collect();
    let words: Vec<&str> = shown.split_whitespace().collect();
    words.join(" ")
}

/// At most `max` characters of `line`, with a `…` if that's not all.
fn cut(line: &str, max: usize) -> String {
    if line.chars().count() <= max {
        return line.to_string();
    }
    let cut: String = line.chars().take(max.saturating_sub(1)).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> Slug {
        Slug::new(s).unwrap()
    }

    #[test]
    fn plain_quoted_and_block_scalars_are_read_and_other_keys_left_alone() {
        let plain = "---\nname: test-design\ndescription: How to design tests. Use when testing.\nlicense: MIT\nmetadata:\n  name: not-this\n  description: nor this\n---\n# Test design\n";
        assert_eq!(
            read_skill(&id("test-design"), plain).unwrap().description,
            "How to design tests. Use when testing."
        );
        let quoted = "---\nname: \"qa\"\ndescription: 'Check: it works'\n---\n";
        assert_eq!(
            front_matter(quoted).unwrap(),
            ("qa".into(), "Check: it works".into())
        );
        let folded = "---\nname: rust\ndescription: >\n  Guide for Rust. Use when:\n  (1) writing code,\n\n  (2) reviewing it.\nlicense: MIT\n---\nbody\n";
        assert_eq!(
            read_skill(&id("rust"), folded).unwrap().description,
            "Guide for Rust. Use when: (1) writing code, (2) reviewing it."
        );
        let literal = "---\ndescription: |-\n  one\n  two\nname: x\n---\n";
        assert_eq!(front_matter(literal).unwrap().1, "one\ntwo");
    }

    #[test]
    fn a_description_is_one_clean_line_and_cut_when_long() {
        let text = "---\nname: s\ndescription: \"Run \u{1b}[2J it\u{202E} now\"\n---\n";
        assert_eq!(
            read_skill(&id("s"), text).unwrap().description,
            "Run [2J it now"
        );
        let long = format!("---\nname: s\ndescription: {}\n---\n", "word ".repeat(100));
        let cut = read_skill(&id("s"), &long).unwrap().description;
        assert_eq!(cut.chars().count(), MAX_DESCRIPTION);
        assert!(cut.ends_with('…'), "{cut}");
    }

    /// Also one that the front matter has on two lines.
    #[test]
    fn a_secret_across_the_cut_leaves_nothing_of_it() {
        let secrets = Redactor::new(["correct horse battery".to_string()]);
        let before = "x".repeat(MAX_DESCRIPTION - 15);
        for value in ["correct horse battery", "correct\n  horse battery"] {
            let text = format!("---\nname: s\ndescription: >\n  {before} {value} staple\n---\n");
            let read = |text| read_skill_without(&id("s"), text, &secrets);
            let description = read(&text).unwrap().description;
            assert_eq!(description, format!("{before} [redacted] st…"), "{value}");
        }
    }

    #[test]
    fn a_skill_without_its_front_matter_or_under_another_name_is_refused() {
        for (text, why) in [
            ("# No front matter\n", SkillError::NoFrontMatter),
            ("---\ndescription: d\n---\n", SkillError::Missing("name")),
            ("---\nname: s\n---\n", SkillError::Missing("description")),
            (
                "---\nname: s\ndescription:\n---\n",
                SkillError::Missing("description"),
            ),
            (
                "---\nname: other\ndescription: d\n---\n",
                SkillError::Name {
                    name: "other".into(),
                    id: "s".into(),
                },
            ),
        ] {
            assert_eq!(read_skill(&id("s"), text), Err(why), "{text}");
        }
    }

    #[test]
    fn what_a_skill_says_begins_after_its_front_matter() {
        for (text, said) in [
            ("---\nname: a\n---\n\n# How\n", "# How\n"),
            (
                "\u{FEFF}---\r\nname: a\r\n---\r\nHow\r\n---\r\n",
                "How\r\n---\r\n",
            ),
            ("---\nname: a\n---", ""),
            // None, or one that doesn't end: nothing is left out.
            ("How\n---\n", "How\n---\n"),
            ("---\nname: a\n", "---\nname: a\n"),
            ("", ""),
        ] {
            assert_eq!(after_front_matter(text), said, "{text:?}");
        }
    }
}
