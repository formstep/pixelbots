use super::*;

fn slug(s: &str) -> Slug {
    Slug::new(s).expect("a slug")
}

#[test]
fn each_file_of_the_layout_is_its_part() {
    let parts = [
        ("template.toml", Part::About),
        ("bots/retro-bot/bot.toml", Part::Bot(slug("retro-bot"))),
        (
            "bots/retro-bot/system.md",
            Part::Instructions(slug("retro-bot")),
        ),
        ("skills/retro/SKILL.md", Part::Skill(slug("retro"))),
        ("skills/retro/references/how.md", Part::Skill(slug("retro"))),
        (
            "routines/after-done.toml",
            Part::Routine(slug("after-done")),
        ),
    ];
    for (path, part) in parts {
        assert_eq!(Part::of(path), Ok(part), "{path}");
    }
}

#[test]
fn a_file_the_layout_has_no_place_for_is_refused() {
    for path in [
        "README.md",
        "forge.toml",
        "channels.toml",
        "workflows/heal.toml",
        "policies/caps.toml",
        "bots/retro-bot/notes.md",
        "bots/retro-bot",
        "skills/retro",
        "automations/after-done.toml",
        "routines/after-done.json",
        "routines/deeper/after-done.toml",
        "templates/other/template.toml",
    ] {
        assert!(Part::of(path).is_err(), "{path}");
    }
}

#[test]
fn a_name_git_or_a_terminal_would_read_is_refused() {
    for path in [
        "skills/retro/.git/config",
        "skills/retro/.GIT/config",
        "skills/retro/../../forge.toml",
        "skills/retro/./SKILL.md",
        "skills//SKILL.md",
        "skills/retro/a\\b.md",
        "skills/retro/a:b.md",
        "skills/retro/a\u{1b}[2Jb.md",
        "bots/Retro_Bot/bot.toml",
        "routines/After Done.toml",
    ] {
        assert!(Part::of(path).is_err(), "{path:?}");
    }
}

fn listed(paths: &[&str]) -> Vec<Listed> {
    paths
        .iter()
        .map(|p| Listed {
            path: (*p).to_string(),
            size: 10,
        })
        .collect()
}

const FITS: &[&str] = &[
    "template.toml",
    "bots/retro-bot/bot.toml",
    "bots/retro-bot/system.md",
    "skills/retro/SKILL.md",
    "routines/after-done.toml",
];

#[test]
fn a_template_that_fits_has_no_problem() {
    assert_eq!(check_listing(&listed(FITS)), Vec::<String>::new());
}

#[test]
fn a_listing_says_every_problem() {
    let mut files = listed(&["bots/a/bot.toml", "bots/b/system.md", "README.md"]);
    files.push(Listed {
        path: "skills/big/SKILL.md".into(),
        size: MAX_FILE + 1,
    });
    let problems = check_listing(&files);
    let all = problems.join("\n");
    for said in [
        "`skills/big/SKILL.md` is over 1 MB",
        "`README.md` isn't part of a template",
        "it has no template.toml",
        "bots/a has a bot.toml and no system.md",
        "bots/b has a system.md and no bot.toml",
    ] {
        assert!(all.contains(said), "{said}: {all}");
    }
    assert_eq!(problems.len(), 5, "{all}");
}

#[test]
fn names_a_mac_would_take_as_one_are_refused() {
    let mut files = listed(FITS);
    files.extend(listed(&["skills/retro/Notes.md", "skills/retro/notes.md"]));
    let said = check_listing(&files).join("\n");
    assert!(
        said.contains("`skills/retro/notes.md` and `skills/retro/Notes.md` differ only in case"),
        "{said}"
    );
    for path in ["skills/retro/caf\u{e9}.md", "skills/retro/cafe\u{301}.md"] {
        let err = Part::of(path).unwrap_err();
        assert!(err.contains("can't be a name in a template"), "{err}");
    }
}

#[test]
fn too_many_files_or_bytes_are_refused() {
    let mut many = listed(FITS);
    many.extend((0..MAX_FILES).map(|i| Listed {
        path: format!("skills/retro/n{i}.md"),
        size: 1,
    }));
    let said = check_listing(&many).join("\n");
    assert!(said.contains("a template holds at most 500"), "{said}");

    let mut heavy = listed(FITS);
    heavy.extend((0..17).map(|i| Listed {
        path: format!("skills/retro/n{i}.md"),
        size: MAX_FILE,
    }));
    let said = check_listing(&heavy).join("\n");
    assert!(said.contains("at most 16 MB"), "{said}");
}

const ABOUT: &str = r#"[template]
name = "retro"
author = "Forge"
version = "1.0.0"
description = "A retro after each card."

[requires]
forge = "0.2.0"
mcp = ["github"]
"#;

#[test]
fn template_toml_is_read() {
    let read = TemplateToml::parse(ABOUT, "0.2.0").expect("it's read");
    assert_eq!(read.template.name, slug("retro"));
    assert_eq!(read.requires.mcp, [slug("github")]);
    let bare = "[template]\nname = \"r\"\nauthor = \"a\"\nversion = \"1\"\ndescription = \"d\"\n";
    let read = TemplateToml::parse(bare, "0.1.0").expect("requires is optional");
    assert_eq!(read.requires, Requires::default());
}

#[test]
fn a_template_for_a_newer_forge_is_refused() {
    let err = TemplateToml::parse(ABOUT, "0.1.9").unwrap_err();
    assert!(
        err.contains("this Forge is 0.1.9; upgrade Forge first"),
        "{err}"
    );
    // Numbers, not text; a pre-release is its version.
    TemplateToml::parse(ABOUT, "0.10.0").expect("0.10 is newer than 0.2");
    TemplateToml::parse(ABOUT, "0.2.0-dev").expect("0.2.0-dev is 0.2.0");
    let odd = ABOUT.replace("forge = \"0.2.0\"", "forge = \"two\"");
    let err = TemplateToml::parse(&odd, "0.2.0").unwrap_err();
    assert!(err.contains("isn't MAJOR.MINOR.PATCH"), "{err}");
}

#[test]
fn template_toml_refuses_what_it_can_t_show() {
    for (from, to, said) in [
        ("name = \"retro\"", "name = \"Retro Bot\"", ""),
        (
            "author = \"Forge\"",
            "author = \"\"",
            "template.author must be one line",
        ),
        (
            "description = \"A retro after each card.\"",
            "description = \"A\\nB\"",
            "template.description must be one line",
        ),
        (
            "version = \"1.0.0\"",
            &format!("version = \"{}\"", "9".repeat(301)),
            "longer than 300",
        ),
        ("mcp = [\"github\"]", "mcp = [\"git hub\"]", ""),
        ("[requires]", "[requires]\nbots = 3", "unknown field"),
    ] {
        let text = ABOUT.replace(from, to);
        let err = TemplateToml::parse(&text, "0.2.0").unwrap_err();
        assert!(err.contains(said), "{to}: {err}");
    }
}

fn lock() -> ForgeLock {
    ForgeLock {
        templates: vec![Locked {
            name: slug("retro"),
            url: "https://example.com/templates.git".into(),
            folder: "retro".into(),
            commit: "a".repeat(40),
            files: BTreeMap::from([("template.toml".to_string(), "b".repeat(64))]),
        }],
    }
}

#[test]
fn forge_lock_reads_what_it_writes() {
    let text = lock().to_toml();
    assert_eq!(ForgeLock::parse(&text), Ok(lock()));
    assert!(lock().get("retro").is_some());
    assert_eq!(ForgeLock::parse(""), Ok(ForgeLock::default()));
}

/// A lock from before automations were called routines says what to change.
#[test]
fn forge_lock_names_the_new_path_of_a_file_in_the_old_folder() {
    let mut old = lock();
    let files = &mut old.templates[0].files;
    files.insert("automations/weekly.toml".into(), "b".repeat(64));
    assert_eq!(
        ForgeLock::parse(&old.to_toml()).unwrap_err(),
        "template `retro`: `automations/weekly.toml` is `routines/weekly.toml` since \
         schema_version 3; rename it in forge.lock"
    );
}

/// One from before channels were projects says what to delete.
#[test]
fn forge_lock_says_that_a_template_has_no_channels() {
    let mut old = lock();
    let files = &mut old.templates[0].files;
    files.insert("channels.toml".into(), "b".repeat(64));
    assert_eq!(
        ForgeLock::parse(&old.to_toml()).unwrap_err(),
        "template `retro`: a template has no `channels.toml` any more; delete its line in \
         forge.lock"
    );
}

#[test]
fn forge_lock_refuses_what_isn_t_a_pin() {
    let mut twice = lock();
    twice.templates.push(twice.templates[0].clone());
    let mut short = lock();
    short.templates[0].commit = "abc".into();
    let mut upper = lock();
    upper.templates[0].commit = "A".repeat(40);
    let mut hash = lock();
    hash.templates[0].files = BTreeMap::from([("template.toml".into(), "z".repeat(64))]);
    let mut path = lock();
    path.templates[0].files = BTreeMap::from([("../forge.toml".into(), "b".repeat(64))]);
    for (bad, said) in [
        (twice, "listed twice"),
        (short, "isn't a commit"),
        (upper, "isn't a commit"),
        (hash, "isn't a SHA-256"),
        (path, "can't be a name in a template"),
    ] {
        let err = ForgeLock::parse(&bad.to_toml()).unwrap_err();
        assert!(err.contains(said), "{said}: {err}");
    }
    let err = ForgeLock::parse("[[template]]\nname = \"r\"\nextra = 1\n").unwrap_err();
    assert!(err.contains("unknown field"), "{err}");
}

/// The digest changes with any file's path or text, and not with the
/// order they're given in.
#[test]
fn the_digest_is_of_every_path_and_text() {
    let files = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(p, t)| ((*p).to_string(), (*t).to_string()))
            .collect()
    };
    let one = files(&[("template.toml", "a"), ("bots/x/system.md", "b")]);
    let same = digest(&hashes(&files(&[
        ("bots/x/system.md", "b"),
        ("template.toml", "a"),
    ])));
    assert_eq!(digest(&hashes(&one)), same);
    for other in [
        files(&[("template.toml", "a"), ("bots/x/system.md", "c")]),
        files(&[("template.toml", "a"), ("bots/y/system.md", "b")]),
        files(&[("template.toml", "a")]),
    ] {
        assert_ne!(digest(&hashes(&other)), same);
    }
    assert_eq!(
        hashes(&one)["template.toml"],
        crate::digest::sha256_hex(b"a")
    );
}

/// Text a screen shows otherwise, or not at all, can't be shown as it is.
#[test]
fn text_a_screen_wouldnt_show_is_refused() {
    let fine = "Plain text, é, 日本, 👩\u{200d}💻, می\u{200c}خواهم, ❤\u{fe0f}.\r\n\tdone\n";
    assert_eq!(check_text("a.md", fine), None);
    let reorders = [
        '\u{061c}', '\u{200e}', '\u{200f}', '\u{202a}', '\u{202e}', '\u{2066}', '\u{2069}',
    ];
    let controls = ['\u{1b}', '\u{7}', '\u{0}', '\r', '\u{85}', '\u{9b}'];
    let unseen = [
        '\u{200b}',
        '\u{2060}',
        '\u{feff}',
        '\u{00ad}',
        '\u{e0001}',
        '\u{e0041}',
        '\u{e007f}',
        '\u{e0100}',
        '\u{3164}',
        '\u{115f}',
        '\u{034f}',
    ];
    for (all, why) in [
        (&reorders[..], "reorders text"),
        (&controls[..], "a control character"),
        (&unseen[..], "draws as nothing"),
    ] {
        for c in all {
            let said = check_text("a.md", &format!("allow{c} rm")).expect("refused");
            let code = format!("U+{:04X}", u32::from(*c));
            assert!(said.contains(&code) && said.contains(why), "{said}");
        }
    }
}

/// A TOML string spells any character in ASCII: what it says once read is
/// checked, keys too, and a rule under `[permissions]` holds no line break.
#[test]
fn what_a_toml_file_says_once_read_is_checked_too() {
    let fine = "[template]\nname = \"retro\"\ndescription = \"two\\nlines, é\\r\\n\"\n\
                [permissions]\nenv = [\"HOME\"]\n";
    assert_eq!(check_toml("template.toml", fine), None);
    assert_eq!(
        check_toml("a.toml", "not = toml = at all"),
        None,
        "the loader's to say"
    );
    for (text, at, code) in [
        (
            "[template]\ndescription = \"a\\u202eb\"\n",
            "template.description",
            "U+202E",
        ),
        ("[bot]\nname = \"Retro\\u200b\"\n", "bot.name", "U+200B"),
        ("[bot]\nname = \"a\\u001b[2Jb\"\n", "bot.name", "U+001B"),
        ("[bot]\nname = \"a\\rb\"\n", "bot.name", "U+000D"),
        ("\"\\u202e\" = 1\n", "\\u{202e}", "U+202E"),
        ("[a]\n\"k\\u2066\" = { x = 1 }\n", "a.k\\u{2066}", "U+2066"),
        (
            "[permissions]\nmcp = [{ server = \"gh\", tools = [\"x\\ndelete = \\\"never\\\"\"] }]\n",
            "permissions.mcp[0].tools[0]",
            "U+000A",
        ),
        (
            "[permissions]\ncommands = [{ rule = \"cargo\\ttest\", mode = \"always\" }]\n",
            "permissions.commands[0].rule",
            "U+0009",
        ),
        (
            "[[step]]\nrun = [\"a\\u0007\"]\n",
            "step[0].run[0]",
            "U+0007",
        ),
    ] {
        let said = check_toml("x.toml", text).unwrap_or_else(|| panic!("{text}"));
        assert!(
            said.contains(&format!("`{at}`")) && said.contains(code),
            "{said}"
        );
        assert!(!said.chars().any(|c| unfit(c).is_some()), "{said:?}");
    }
    // Only under `[permissions]` is a line break a rule's.
    let elsewhere = "[routine]\ninstruction = \"one\\ntwo\\tthree\"\n";
    assert_eq!(check_toml("routines/a.toml", elsewhere), None);
}
