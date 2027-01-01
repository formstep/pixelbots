use crate::Slug;
use crate::config::{guarded_files, is_guarded, load_factory, load_factory_with};
use crate::routine::Switch;
use forge_testkit::{temp_factory, write};
use std::collections::BTreeMap;
use std::path::Path;

const T: &str = "templates/retro";

/// The `retro` template, installed: a bot with its skill, and a routine.
fn install(root: &Path) {
    let files = [
        (
            "template.toml",
            "[template]\nname = \"retro\"\nauthor = \"Forge\"\nversion = \"1.0.0\"\n\
             description = \"Retros.\"\n",
        ),
        (
            "bots/retro-bot/bot.toml",
            "[bot]\nid = \"retro-bot\"\nname = \"Retro bot\"\n[context]\nskills = [\"retro\"]\n",
        ),
        ("bots/retro-bot/system.md", "Run retros."),
        (
            "skills/retro/SKILL.md",
            "---\nname: retro\ndescription: How a retro goes.\n---\n# Retro\n",
        ),
        (
            "routines/weekly.toml",
            "[routine]\nname = \"weekly\"\n[trigger]\non = \"schedule\"\ncron = \"0 9 * * 1\"\n\
             [action]\nbot = \"retro-bot\"\ninstruction = \"Run the week's retro.\"\n",
        ),
    ];
    for (rel, text) in files {
        write(root, &format!("{T}/{rel}"), text);
    }
}

fn issues(root: &Path) -> String {
    let found = load_factory(root).expect_err("it doesn't load");
    let said: Vec<String> = found
        .iter()
        .map(|i| format!("{}: {}", i.file, i.message))
        .collect();
    said.join("\n")
}

#[test]
fn a_templates_bots_skills_and_routines_load() {
    let dir = temp_factory();
    install(dir.path());
    let f = load_factory(dir.path()).expect("it loads");
    let bot = &f.bots["retro-bot"];
    assert_eq!(bot.template.as_ref().map(Slug::as_str), Some("retro"));
    assert_eq!(bot.dir(), "templates/retro/bots/retro-bot");
    assert_eq!(bot.toml_path(), "templates/retro/bots/retro-bot/bot.toml");
    assert_eq!(bot.system_prompt, "Run retros.");
    assert_eq!(bot.skills[0].dir(), "templates/retro/skills/retro");
    assert_eq!(f.bots["developer"].dir(), "bots/developer");
    let weekly = &f.routines["weekly"];
    assert_eq!(
        weekly.first_switch(),
        Switch::Off,
        "a template's starts off"
    );
    assert!(f.routines.values().all(|a| a.template.is_some()));
}

#[test]
fn a_templates_skill_is_its_own_never_the_factorys() {
    let dir = temp_factory();
    install(dir.path());
    std::fs::remove_dir_all(dir.path().join(T).join("skills")).unwrap();
    write(
        dir.path(),
        "skills/retro/SKILL.md",
        "---\nname: retro\ndescription: The factory's.\n---\n",
    );
    let said = issues(dir.path());
    assert!(
        said.contains("`retro` has no templates/retro/skills/retro/SKILL.md"),
        "{said}"
    );
}

#[test]
fn a_template_s_name_that_clashes_is_refused_with_a_rename() {
    let dir = temp_factory();
    install(dir.path());
    let root = dir.path();
    write(
        root,
        &format!("{T}/bots/developer/bot.toml"),
        "[bot]\nid = \"developer\"\nname = \"Developer\"\n",
    );
    write(root, &format!("{T}/bots/developer/system.md"), "Me too.");
    write(
        root,
        "skills/retro/SKILL.md",
        "---\nname: retro\ndescription: The factory's.\n---\n",
    );
    write(
        root,
        "routines/weekly.toml",
        "[routine]\nname = \"weekly\"\n[trigger]\non = \"schedule\"\ncron = \"0 9 * * 1\"\n\
         [action]\nbot = \"developer\"\ninstruction = \"Tidy up.\"\n",
    );
    write(
        root,
        &format!("{T}/bots/retro-bot/bot.toml"),
        "[bot]\nid = \"retro-bot\"\nname = \"Retro bot\"\n[context]\nskills = [\"retro\"]\n\
         [permissions]\nmcp = [{ server = \"tracker\", mode = \"always\" }]\n",
    );
    let said = issues(root);
    for refused in [
        "templates/retro/bots/retro-bot/bot.toml: permissions.mcp",
        "templates/retro/bots/developer/bot.toml: bot `developer` is also bots/developer: \
         rename this one (`retro-developer`)",
        "templates/retro/routines/weekly.toml: routine `weekly` is also \
         routines/weekly.toml: rename this one (`retro-weekly`)",
        "templates/retro/skills/retro: skill `retro` is also skills/retro: rename this one \
         (`retro-retro`)",
    ] {
        assert!(said.contains(refused), "{refused}\n{said}");
    }
}

#[test]
fn a_template_folder_must_be_a_template_this_forge_runs() {
    for (about, said) in [
        (None, "templates/retro/template.toml: is missing"),
        (
            Some(
                "[template]\nname = \"other\"\nauthor = \"a\"\nversion = \"1\"\ndescription = \"d\"\n",
            ),
            "template.name `other` must match its folder name `retro`",
        ),
        (
            Some(
                "[template]\nname = \"retro\"\nauthor = \"a\"\nversion = \"1\"\ndescription = \"d\"\n\
                 [requires]\nforge = \"999.0.0\"\n",
            ),
            "upgrade Forge first",
        ),
    ] {
        let dir = temp_factory();
        install(dir.path());
        let file = dir.path().join(T).join("template.toml");
        match about {
            Some(text) => std::fs::write(&file, text).unwrap(),
            None => std::fs::remove_file(&file).unwrap(),
        }
        let found = issues(dir.path());
        assert!(found.contains(said), "{said}\n{found}");
    }
}

#[test]
fn a_template_folder_that_points_outside_the_factory_is_refused() {
    let dir = temp_factory();
    let elsewhere = tempfile::tempdir().unwrap();
    install(elsewhere.path());
    std::fs::create_dir_all(dir.path().join("templates")).unwrap();
    std::os::unix::fs::symlink(elsewhere.path().join(T), dir.path().join(T)).unwrap();
    let said = issues(dir.path());
    assert!(
        said.contains("templates/retro: points outside the factory folder"),
        "{said}"
    );
}

#[test]
fn a_templates_files_that_decide_what_bots_may_do_are_guarded() {
    for rel in [
        "templates/retro/bots/retro-bot/bot.toml",
        "templates/retro/channels.toml",
        "templates/retro/routines/weekly.toml",
    ] {
        assert!(is_guarded(rel), "{rel}");
    }
    for rel in [
        "templates/retro/template.toml",
        "templates/retro/bots/retro-bot/system.md",
        "templates/retro/skills/retro/SKILL.md",
    ] {
        assert!(!is_guarded(rel), "{rel}");
    }
    let dir = temp_factory();
    install(dir.path());
    // One that's left from before projects stays yours to write.
    write(dir.path(), "templates/retro/channels.toml", "");
    let found = guarded_files(dir.path());
    for rel in [
        "templates/retro/bots/retro-bot/bot.toml",
        "templates/retro/channels.toml",
        "templates/retro/routines/weekly.toml",
    ] {
        assert!(found.contains_key(rel), "{rel}: {:?}", found.keys());
    }
}

#[test]
fn a_templates_bot_on_disk_but_untrusted_isnt_one() {
    let dir = temp_factory();
    install(dir.path());
    let mut verified: BTreeMap<String, Vec<u8>> = guarded_files(dir.path())
        .into_iter()
        .filter_map(|(rel, found)| match found {
            crate::config::Found::Bytes(b) => Some((rel, b)),
            crate::config::Found::TooBig(_) => None,
        })
        .collect();
    verified.retain(|rel, _| !rel.starts_with(T));
    let f = load_factory_with(dir.path(), &verified).expect("it loads without them");
    assert!(!f.bots.contains_key("retro-bot"));
    assert!(!f.routines.contains_key("weekly"));
}

#[test]
fn a_template_uses_its_own_builtin_fallback_despite_a_factory_override() {
    let dir = temp_factory();
    let root = dir.path();
    install(root);
    write(
        root,
        "skills/skill-creator/SKILL.md",
        "---\nname: skill-creator\ndescription: Factory override\n---\nLocal.",
    );
    write(
        root,
        &format!("{T}/bots/retro-bot/bot.toml"),
        "[bot]\nid = \"retro-bot\"\nname = \"Retro bot\"\n[context]\nskills = [\"skill-creator\"]\n",
    );
    let f = load_factory(root).unwrap();
    let skill = &f.bots["retro-bot"].skills[0];
    assert_eq!(skill.dir(), "templates/retro/skills/skill-creator");
    assert_ne!(skill.description, "Factory override");
}
