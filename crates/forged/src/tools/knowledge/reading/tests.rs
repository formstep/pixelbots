use super::*;
use forge_core::config::load_factory;
use forge_core::project_files::PART_BYTES;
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
         Built into Pixelbots:\n- core/browser/SKILL.md\n- core/skill-creator/SKILL.md\n- core/skill-evaluator/SKILL.md\n- core/factory-auditor/SKILL.md\n- core/knowledge-maintainer/SKILL.md\n- core/retrospective/SKILL.md\n- core/automation-advisor/SKILL.md\n\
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

/// Wherever it stands: in what's listed, a document, what a bot is told, a
/// term, and where a long text is cut in parts.
#[test]
fn no_secret_is_shown() {
    let (dir, _) = factory();
    let root = dir.path();
    let skill = format!("---\nname: draw\ndescription: Draw {VALUE}.\n---\n");
    write(root, "skills/draw/SKILL.md", &skill);
    write(root, "knowledge/adr/0001-a.md", &format!("# Use {VALUE}\n"));
    let glossary = format!("| Term | Meaning |\n|---|---|\n| Order | Has {VALUE}. |\n");
    write(root, GLOSSARY, &glossary);
    write(root, "bots/lead/system.md", &format!("Use {VALUE}."));
    let bot =
        format!("[bot]\nid = \"developer\"\nname = \"Developer\"\ndescription = \"Has {VALUE}\"\n");
    write(root, "bots/developer/bot.toml", &bot);
    let before = "x".repeat(PART_BYTES - 5);
    let long = format!("{before}{VALUE}{before}");
    write(root, "knowledge/briefs/export.md", &long);
    let factory = load_factory(root).expect("it loads");

    let listed = ask(&factory, "").text;
    for line in [
        "- knowledge/adr/0001-a.md: Use [redacted]\n",
        "- skills/draw/SKILL.md: Draw [redacted].\n",
        "- bots/developer/system.md: Has [redacted]\n",
    ] {
        assert!(listed.contains(line), "{line}: {listed}");
    }
    assert!(!listed.contains(VALUE), "{listed}");
    for (name, end) in [
        ("knowledge/adr/0001-a.md", ":\n# Use [redacted]\n"),
        ("bots/lead/system.md", ":\nUse [redacted]."),
        ("Order", ":\nMeaning: Has [redacted]."),
    ] {
        let told = ask(&factory, name).text;
        assert!(told.ends_with(end), "{name}: {told}");
    }
    let parts = [1, 2].map(|part| {
        let args = ReadKnowledgeArgs {
            name: Some("knowledge/briefs/export.md".into()),
            part: Some(part),
        };
        let told = read(&factory, &args, &Redactor::new([VALUE.to_string()])).text;
        let (_, text) = told.split_once(":\n").expect("a head");
        text.to_string()
    });
    assert_eq!(parts.concat(), format!("{before}[redacted]{before}"));
}

/// Whatever a `bot.toml` calls its bot's instructions, no settings are read.
#[test]
fn a_bots_settings_are_never_its_instructions() {
    for file in ["bot.toml", "BOT.TOML", "told.TOML", "link.md"] {
        let (dir, _) = factory();
        let root = dir.path();
        let settings = format!(
            "[bot]\nid = \"developer\"\nname = \"Developer\"\n[context]\nsystem_prompt = \"{file}\"\n"
        );
        write(root, "bots/developer/bot.toml", &settings);
        if file == "link.md" {
            symlink("bot.toml", root.join("bots/developer/link.md")).unwrap();
        } else {
            // The same text: `BOT.TOML` is that `bot.toml` on a Mac.
            write(root, &format!("bots/developer/{file}"), &settings);
        }
        let factory = load_factory(root).expect("it loads");
        assert_eq!(factory.bots["developer"].system_prompt, settings);
        if file == "link.md" {
            // What was loaded is still the settings.
            std::fs::remove_file(root.join("bots/developer/link.md")).unwrap();
            write(root, "bots/developer/link.md", "Build it.");
        }
        let listed = ask(&factory, "").text;
        assert!(listed.contains("bots/lead/system.md"), "{listed}");
        assert!(!listed.contains("bots/developer"), "{file}: {listed}");
        for name in [file, "bot.toml"] {
            let refused = ask(&factory, &format!("bots/developer/{name}"));
            assert!(!refused.ok, "{name}: {}", refused.text);
            assert!(!refused.text.contains("[bot]"), "{name}: {}", refused.text);
        }
    }
}

/// The start of one would be left, where a title or a description is cut.
#[test]
fn no_part_of_a_secret_is_listed() {
    let (dir, factory) = factory();
    let root = dir.path();
    let title = "x".repeat(110);
    let decision = format!("# {title}{VALUE}\n");
    write(root, "knowledge/adr/0001-a.md", &decision);
    let about = "x".repeat(290);
    let skill = format!("---\nname: draw\ndescription: {about}{VALUE}\n---\n");
    write(root, "skills/draw/SKILL.md", &skill);
    // The file is cut in its heading.
    let before = "x".repeat(4096 - "\n# Use tok-".len());
    let spec = format!("{before}\n# Use {VALUE}\n");
    write(root, "knowledge/briefs/export.md", &spec);

    let listed = ask(&factory, "").text;
    for line in [
        format!("- knowledge/adr/0001-a.md: {title}[redacted]\n"),
        format!("- skills/draw/SKILL.md: {about}[redacted]\n"),
        "- knowledge/briefs/export.md: export\n".into(),
    ] {
        assert!(listed.contains(&line), "{line}: {listed}");
    }
    assert!(!listed.contains(&VALUE[..4]), "{listed}");
}

/// A folder that's a link inside the factory shows files under names that
/// aren't theirs: settings as a spec, a hidden file as a skill's.
#[test]
fn nothing_is_read_through_a_linked_folder_inside_the_factory() {
    let (dir, _) = factory();
    let root = dir.path();
    for folder in ["briefs", "adr"] {
        std::fs::remove_dir_all(root.join("knowledge").join(folder)).unwrap();
    }
    symlink("../bots/developer", root.join("knowledge/briefs")).unwrap();
    symlink("../bots/lead", root.join("knowledge/adr")).unwrap();
    write(root, "skills/draw/.git/config", "PASSWORD=hunter2");
    symlink(".git", root.join("skills/draw/shown")).unwrap();
    symlink("draw", root.join("skills/drawn")).unwrap();
    // A bot in a folder that is one.
    write(
        root,
        "kept/qa/bot.toml",
        "[bot]\nid = \"qa\"\nname = \"QA\"\n",
    );
    write(root, "kept/qa/system.md", "Test it.");
    symlink("../kept/qa", root.join("bots/qa")).unwrap();
    let factory = load_factory(root).expect("it loads");
    assert_eq!(factory.bots["qa"].system_prompt, "Test it.");

    let listed = ask(&factory, "").text;
    for left_out in ["knowledge/briefs", "knowledge/adr", "drawn", "bots/qa"] {
        assert!(!listed.contains(left_out), "{left_out}: {listed}");
    }
    assert!(listed.contains("skills/draw/SKILL.md"), "{listed}");
    for name in [
        "knowledge/briefs/bot.toml",
        "knowledge/briefs/system.md",
        "knowledge/adr/system.md",
        "skills/draw/shown/config",
        "skills/drawn/SKILL.md",
        "bots/qa/system.md",
    ] {
        let refused = ask(&factory, name);
        assert!(!refused.ok, "{name}: {}", refused.text);
        for held in ["[bot]", "hunter2", "Do it", "Test it", "Turn requests"] {
            assert!(!refused.text.contains(held), "{name}: {}", refused.text);
        }
    }

    // The glossary's terms neither.
    std::fs::rename(root.join("knowledge"), root.join("words")).unwrap();
    symlink("words", root.join("knowledge")).unwrap();
    for name in [GLOSSARY, "Order"] {
        assert!(!ask(&factory, name).ok, "{name}");
    }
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
    let new = "---\nname: x\ndescription: d\n---\nNot installed.";
    write(root, "templates/new/skills/x/SKILL.md", new);
    for hidden in [".env", ".git/config", "references/.env"] {
        write(root, &format!("skills/draw/{hidden}"), "PASSWORD=hunter2");
    }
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
        "skills/draw/.env",
        "skills/draw/.git/config",
        "skills/draw/references/.env",
        "templates/new/skills/x/SKILL.md",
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
        for held in [
            "outside",
            "schema_version",
            "Not a bot yet",
            "Not installed",
            "hunter2",
            "Use A",
        ] {
            assert!(!refused.text.contains(held), "{name}: {}", refused.text);
        }
    }
    let listed = read(
        &factory,
        &ReadKnowledgeArgs::default(),
        &Redactor::default(),
    );
    for left_out in ["0002", "0003", "far", "bots/new", "templates/new"] {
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
