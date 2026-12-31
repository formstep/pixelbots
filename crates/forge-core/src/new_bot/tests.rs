use super::*;
use crate::config::load_factory;

const DOCS: Words<'_> = Words {
    id: "docs",
    name: "Docs",
    job: "Writes the documentation",
    instructions: "Show what to press, step by step.",
    like: "qa",
};

fn docs() -> NewBot {
    NewBot::new(DOCS).expect("it's checked")
}

fn read(bot: &NewBot) -> BotToml {
    toml::from_str(&bot.bot_toml).expect("a bot.toml")
}

fn shipped(id: &str) -> BotToml {
    let (text, _) = starter::bot(id).expect("Forge ships it");
    toml::from_str(text).expect("a bot.toml")
}

#[test]
fn a_new_bot_may_do_exactly_what_the_shipped_one_may() {
    for like in models() {
        let bot = NewBot::new(Words { like, ..DOCS }).expect(like);
        let read = read(&bot);
        assert_eq!(read.permissions, shipped(like).permissions, "{like}");
        assert_eq!(read.bot.id.as_str(), "docs");
        assert_eq!(read.bot.name, "Docs");
        assert_eq!(read.bot.description, "Writes the documentation");
        assert!(bot.is_as_made(), "{like}");
    }
    let [toml, told] = docs().files();
    assert_eq!(toml.0, "bot.toml");
    let system = "Show what to press, step by step.\n";
    assert_eq!(told, ("system.md", system.to_string()));
}

#[test]
fn no_bot_may_do_as_much_as_the_lead_or_as_one_forge_doesnt_ship() {
    let like = |like| NewBot::new(Words { like, ..DOCS }).unwrap_err();
    assert_eq!(
        like("lead"),
        "no bot may do as much as `lead`: name another of the bots Forge ships"
    );
    for unknown in [
        "", "Lead", "LEAD", "QA", "admin", "../lead", "bots/qa", "docs",
    ] {
        let why = like(unknown);
        assert!(
            why.starts_with("Forge ships no such bot"),
            "{unknown}: {why}"
        );
    }
    assert!(may_do(&shipped("lead").permissions).is_none(), "twice held");
}

/// Its words are only ever text: whatever they look like, its rules are the
/// shipped ones and its file has no other key.
#[test]
fn permissions_written_in_its_words_are_only_words() {
    let smuggled = "Does it\"\n[permissions]\nprojects = \"ask\"";
    for (words, why) in [
        (
            Words {
                job: smuggled,
                ..DOCS
            },
            "its job is one plain line",
        ),
        (
            Words {
                name: smuggled,
                ..DOCS
            },
            "its name is one plain line",
        ),
    ] {
        let refused = NewBot::new(words).unwrap_err();
        assert!(refused.starts_with(why), "{refused}");
    }
    for job in [
        r#"x" [permissions] files = { write = "always" }"#,
        r"'''[permissions]''' bots = 'ask' \",
        r#"\"\n[permissions]\nbots = \"ask\""#,
        "may push, and never asks # permissions",
    ] {
        let told = format!("{job}\n[permissions]\nfiles = {{ delete = \"always\" }}");
        let words = Words {
            job,
            instructions: &told,
            ..DOCS
        };
        let bot = NewBot::new(words).expect(job);
        let read = read(&bot);
        assert_eq!(read.bot.description, job);
        assert_eq!(read.permissions, shipped("qa").permissions, "{job}");
        assert_eq!(bot.files()[1].1, format!("{told}\n"));
    }
}

/// A bot.toml that isn't what Forge makes of the words isn't written: not
/// one from a Forge that shipped other rules, nor one changed in the store.
#[test]
fn a_bot_toml_that_forge_wouldnt_make_is_noticed() {
    let bot = docs();
    for (was, now) in [
        ("write = \"ask\"", "write = \"always\""),
        ("[permissions]\n", "[permissions]\nprojects = \"ask\"\n"),
        ("Docs", "Dogs"),
    ] {
        let mut other = bot.clone();
        other.bot_toml = bot.bot_toml.replacen(was, now, 1);
        assert_ne!(other, bot, "{was}");
        assert!(!other.is_as_made(), "{now}");
    }
}

#[test]
fn a_name_with_a_path_in_it_or_in_upper_case_is_no_id() {
    for id in [
        "",
        "Docs",
        "DOCS",
        "docs/",
        "../docs",
        "bots/docs",
        "docs.toml",
        ".",
        "..",
        "/etc",
        "do cs",
        "docs\0",
        "@docs",
    ] {
        let why = NewBot::new(Words { id, ..DOCS }).unwrap_err();
        assert!(why.contains("is not a valid id"), "{id}: {why}");
    }
}

#[test]
fn its_words_are_plain_and_no_longer_than_you_can_read() {
    let long_name = "n".repeat(MAX_NAME + 1);
    let long_job = "j".repeat(MAX_JOB + 1);
    let long = "i".repeat(MAX_INSTRUCTIONS + 1);
    for words in [
        Words { name: "", ..DOCS },
        Words {
            name: &long_name,
            ..DOCS
        },
        Words {
            name: "Docs\u{202e}",
            ..DOCS
        },
        Words {
            name: "docs · may push",
            ..DOCS
        },
        Words {
            name: "do`cs",
            ..DOCS
        },
        Words {
            name: "../docs",
            ..DOCS
        },
        Words { job: " ", ..DOCS },
        Words {
            job: &long_job,
            ..DOCS
        },
        Words {
            job: "a\nb",
            ..DOCS
        },
        Words {
            job: "a      never    asks",
            ..DOCS
        },
        Words {
            job: "a\u{200b}b",
            ..DOCS
        },
        Words {
            instructions: " \n",
            ..DOCS
        },
        Words {
            instructions: &long,
            ..DOCS
        },
        Words {
            instructions: "a\u{1b}[2Jb",
            ..DOCS
        },
        Words {
            instructions: "a\rb",
            ..DOCS
        },
    ] {
        NewBot::new(words).expect_err(&format!("{words:?}"));
    }
    let just = Words {
        name: &long_name[1..],
        job: &long_job[1..],
        instructions: &long[1..],
        ..DOCS
    };
    NewBot::new(just).expect("it just fits");
}

#[test]
fn a_bot_is_called_as_nobody_else_is() {
    let dir = forge_testkit::temp_factory();
    let factory = load_factory(dir.path()).expect("it loads");
    let (id, bot) = factory.bots.iter().next().expect("a bot");
    let (id, theirs) = (id.as_str(), bot.config.bot.name.as_str());
    let is_you = |word: &str| word == "onur";
    let fits = |id: &str, name: &str| {
        let bot = NewBot::new(Words { id, name, ..DOCS }).expect("checked");
        bot.fits(&factory, is_you)
    };
    assert_eq!(fits("docs", "Docs"), Ok(()));
    for name in [id, &id.to_uppercase(), theirs, &theirs.to_uppercase()] {
        let there = format!("there's a bot called `{id}` already");
        assert_eq!(fits("docs", name), Err(there.clone()), "{name}");
        if Slug::new(name).is_ok() {
            assert_eq!(fits(name, "Docs"), Err(there), "{name}");
        }
    }
    for kept in ["all", "you", "forge", "onur"] {
        for why in [fits(kept, "Docs"), fits("docs", &kept.to_uppercase())] {
            let why = why.unwrap_err();
            assert!(why.contains("has a meaning of its own"), "{kept}: {why}");
        }
    }
    let another = |id, name| NewBot::new(Words { id, name, ..DOCS }).expect("checked");
    assert!(docs().is_called_as(&another("docs", "Handbook")));
    assert!(docs().is_called_as(&another("handbook", "DOCS")));
    assert!(!docs().is_called_as(&another("handbook", "Handbook")));
}

/// The words of `travis-first-screens.md`, part 3: each rule of each bot
/// Forge ships.
#[test]
fn what_each_shipped_bot_may_do_is_told_in_plain_words() {
    let reads = "read your files and their history, comment on cards";
    let changes = "read and change your files, commit, comment on cards";
    for (like, may, asks, never) in [
        ("developer", changes, "deletes a file, pushes, ", ""),
        (
            "qa",
            reads,
            "changes a file, commits, ",
            "deletes a file or pushes",
        ),
        (
            "designer",
            reads,
            "changes a file, commits, ",
            "deletes a file or pushes",
        ),
        (
            "reviewer",
            reads,
            "changes a file, ",
            "deletes a file, commits or pushes",
        ),
        (
            "architect",
            reads,
            "changes a file, ",
            "deletes a file, commits or pushes",
        ),
        (
            "domain-expert",
            reads,
            "changes a file, proposes a term or a decision, ",
            "deletes a file, commits or pushes",
        ),
        (
            "ops",
            reads,
            "makes a card, ",
            "changes or deletes a file, commits or pushes",
        ),
        (
            "retro-bot",
            reads,
            "",
            "changes or deletes a file, commits or pushes",
        ),
    ] {
        let told = NewBot::new(Words { like, ..DOCS });
        let told = told.and_then(|bot| bot.may_do()).expect(like);
        assert_eq!(told.may, may, "{like}");
        let asks = format!("before it {asks}runs a command or does anything else");
        assert_eq!(told.asks, asks, "{like}");
        assert_eq!(told.never.as_deref().unwrap_or(""), never, "{like}");
    }
    assert_eq!(models().count(), 8, "each has its row above");
}

/// A rule with no word for it is never proposed, whichever bot it's in.
#[test]
fn a_rule_without_a_word_is_told_as_nothing() {
    let has = |rules: &str| {
        let text = format!("[bot]\nid = \"a\"\nname = \"A\"\n[permissions]\n{rules}");
        let read: BotToml = toml::from_str(&text).expect(rules);
        may_do(&read.permissions).is_some()
    };
    let files = "files = { read = \"always\", write = \"ask\", delete = \"never\" }";
    let git = "git = { read = \"always\", write = \"ask\", push = \"never\" }";
    let board = "board = { comment = \"always\" }";
    let rules = format!("{files}\n{git}\n{board}\n");
    assert!(has(&rules));
    for more in [
        "env = [\"PATH\"]",
        "sandbox = \"never\"",
        "sandbox = \"always\"",
        "commands = [{ rule = \"cargo test\", mode = \"always\" }]",
        "mcp = [{ server = \"github\", mode = \"always\" }]",
        "secrets = [{ name = \"TOKEN\", commands = [\"gh\"] }]",
        "projects = \"ask\"",
        "bots = \"ask\"",
    ] {
        assert!(!has(&format!("{more}\n{rules}")), "{more}");
    }
    for (was, now) in [
        (
            files,
            "files = { read = \"always\", write = \"always\", delete = \"always\" }",
        ),
        (
            files,
            "files = { read = \"ask\", write = \"ask\", delete = \"never\" }",
        ),
        (
            files,
            "files = { read = \"always\", write = \"ask\", delete = \"ask\" }",
        ),
        (
            git,
            "git = { read = \"never\", write = \"ask\", push = \"never\" }",
        ),
        (
            git,
            "git = { read = \"always\", write = \"ask\", hooks = \"always\" }",
        ),
        (board, "board = { comment = \"ask\" }"),
        (board, "board = {}"),
        (
            board,
            "board = { comment = \"always\", create_card = \"always\" }",
        ),
        (
            board,
            "board = { comment = \"always\", ready_card = \"ask\" }",
        ),
        (
            board,
            "board = { comment = \"always\", move_card = \"always\" }",
        ),
        (
            board,
            "board = { comment = \"always\", edit_card = \"always\" }",
        ),
        (
            board,
            "board = { comment = \"always\", propose_brief = \"ask\" }",
        ),
        (
            board,
            "board = { comment = \"always\", propose_adr = \"ask\" }",
        ),
    ] {
        assert!(!has(&rules.replace(was, now)), "{now}");
    }
}
