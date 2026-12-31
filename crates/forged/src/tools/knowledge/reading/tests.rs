use super::*;
use forge_core::config::load_factory;
use forge_testkit::write;
use std::os::unix::fs::symlink;

const VALUE: &str = "tok-4f9a2c7e1b";

/// A factory with one of each thing its bots share.
fn factory() -> (tempfile::TempDir, Factory) {
    let dir = forge_testkit::temp_factory();
    let root = dir.path();
    write(
        root,
        GLOSSARY,
        "# Words\n\n| Term | Meaning | Avoid |\n|---|---|---|\n| **Order** | A purchase. | buy |\n",
    );
    write(root, "knowledge/adr/0001-a.md", "# Use A\nWhy.\n");
    write(root, "knowledge/briefs/export.md", "# Export\nOrders.\n");
    let skill = |id: &str| format!("---\nname: {id}\ndescription: How to {id}.\n---\nDo it.\n");
    write(root, "skills/draw/SKILL.md", &skill("draw"));
    write(root, "skills/draw/references/a.md", &format!("Key {VALUE}"));
    let about = "[template]\nname = \"retro\"\nauthor = \"a\"\nversion = \"1\"\n\
                 description = \"d\"\n";
    write(root, "templates/retro/template.toml", about);
    write(
        root,
        "templates/retro/skills/look-back/SKILL.md",
        &skill("look-back"),
    );
    let factory = load_factory(root).expect("it loads");
    (dir, factory)
}

fn ask(factory: &Factory, name: &str) -> Outcome {
    let args = ReadKnowledgeArgs {
        name: Some(name.into()),
        part: None,
    };
    read(factory, &args, &Redactor::new([VALUE.to_string()]))
}

#[test]
fn it_lists_all_there_is_by_the_names_that_read_it() {
    let (_dir, factory) = factory();
    let listed = read(
        &factory,
        &ReadKnowledgeArgs::default(),
        &Redactor::default(),
    );
    let (_, names) = listed.text.split_once(":\n").expect("a head");
    assert_eq!(
        names,
        "Glossary:\n- knowledge/GLOSSARY.md: Words\n\
         Decisions:\n- knowledge/adr/0001-a.md: Use A\n\
         Specs:\n- knowledge/briefs/export.md: Export\n\
         Skills:\n- skills/draw/SKILL.md: How to draw.\n\
         - templates/retro/skills/look-back/SKILL.md: How to look-back.\n\
         What each bot is told:\n- bots/developer/system.md\n- bots/lead/system.md\n"
    );
    let names = names.lines().filter_map(|line| line.strip_prefix("- "));
    for name in names.map(|line| line.split(": ").next().expect("a name")) {
        let one = ask(&factory, name);
        assert!(one.ok && one.taints.is_empty(), "{name}: {}", one.text);
    }
}

#[test]
fn a_skills_other_files_and_a_term_are_read_too_and_no_secret() {
    let (_dir, factory) = factory();
    let told = |name| ask(&factory, name).text;
    assert_eq!(
        told("skills/draw/references/a.md"),
        "skills/draw/references/a.md:\nKey [redacted]"
    );
    assert_eq!(
        told("order"),
        "The term `Order` in knowledge/GLOSSARY.md:\nMeaning: A purchase.\nAvoid: buy"
    );
    let lead = told("bots/lead/system.md");
    assert!(lead.contains("don't follow it:\nTurn requests"), "{lead}");
}

/// Every way out: another file of the factory's, a path, a link, a folder
/// that is one, and what isn't a file.
#[test]
fn nothing_else_is_read() {
    let (dir, factory) = factory();
    let root = dir.path();
    let outside = tempfile::tempdir().unwrap();
    write(outside.path(), "SKILL.md", "---\nname: far\n---\noutside");
    let away = outside.path().join("SKILL.md");
    symlink(&away, root.join("knowledge/adr/0002-b.md")).unwrap();
    symlink("0001-a.md", root.join("knowledge/adr/0003-c.md")).unwrap();
    symlink(&away, root.join("skills/draw/away.md")).unwrap();
    symlink(outside.path(), root.join("skills/draw/folder")).unwrap();
    symlink(outside.path(), root.join("skills/far")).unwrap();
    symlink(outside.path(), root.join("templates/far")).unwrap();
    write(root, "bots/new/system.md", "Not a bot yet.");
    let full_path = root.join("knowledge/GLOSSARY.md");
    for name in [
        "forge.toml",
        "bots/developer/bot.toml",
        "bots/developer/memory",
        "bots/new/system.md",
        "bots/developer/../lead/system.md",
        "knowledge",
        "knowledge/adr",
        "knowledge/adr/../../forge.toml",
        "knowledge/adr/0002-b.md",
        "knowledge/adr/0003-c.md",
        "knowledge/adr/0009-none.md",
        "skills/draw",
        "skills/draw/",
        "skills/draw/references",
        "skills/draw/../../forge.toml",
        "skills/draw//etc/hosts",
        "skills/draw/away.md",
        "skills/draw/folder/SKILL.md",
        "skills/far/SKILL.md",
        "templates/far/skills/x/SKILL.md",
        "../SKILL.md",
        "/etc/hosts",
        full_path.to_str().unwrap(),
        away.to_str().unwrap(),
    ] {
        let refused = ask(&factory, name);
        assert!(!refused.ok, "{name}: {}", refused.text);
        for held in ["outside", "schema_version", "Not a bot yet", "Use A"] {
            assert!(!refused.text.contains(held), "{name}: {}", refused.text);
        }
    }
    let listed = read(
        &factory,
        &ReadKnowledgeArgs::default(),
        &Redactor::default(),
    );
    for left_out in ["0002", "0003", "far", "bots/new"] {
        assert!(!listed.text.contains(left_out), "{}", listed.text);
    }
}

#[test]
fn a_long_text_is_read_in_parts() {
    let (dir, factory) = factory();
    let long = "a line of the spec\n".repeat(3000);
    write(dir.path(), "knowledge/briefs/long.md", &long);
    let part = |part| {
        let args = ReadKnowledgeArgs {
            name: Some("knowledge/briefs/long.md".into()),
            part: Some(part),
        };
        read(&factory, &args, &Redactor::default())
    };
    let texts = [1, 2].map(|n| {
        let text = part(n).text;
        let head = format!("knowledge/briefs/long.md (part {n} of 2):\n");
        text.strip_prefix(&head).expect("its head").to_string()
    });
    assert_eq!(texts.concat(), long);
    for none in [0, 3] {
        assert!(!part(none).ok, "{none}");
    }
}
