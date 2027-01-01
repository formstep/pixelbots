use super::*;
use crate::config::{BotToml, LEAD, load_factory};
use crate::template::{check_text, check_toml};

/// A factory holding the starter bots `ids`, as a factory's own.
fn factory(ids: &[&str]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let write = |rel: &str, text: &str| {
        let path = dir.path().join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "forge.toml",
        "[factory]\nid = \"acme\"\nname = \"ACME\"\nschema_version = 3\n",
    );
    for id in ids {
        let (toml, system) = bot(id).expect("a starter bot");
        write(&format!("bots/{id}/bot.toml"), toml);
        write(&format!("bots/{id}/system.md"), system);
    }
    dir
}

#[test]
fn every_starter_bot_loads_alone_and_all_load_together() {
    for id in BOTS {
        // With the lead, which every factory has.
        let ids = if *id == LEAD {
            vec![LEAD]
        } else {
            vec![LEAD, id]
        };
        let dir = factory(&ids);
        let f = load_factory(dir.path()).unwrap_or_else(|e| panic!("{id}: {e:?}"));
        assert_eq!(f.bots.len(), ids.len(), "{id}");
    }
    let dir = factory(BOTS);
    let f = load_factory(dir.path()).expect("all of them");
    assert_eq!(f.bots.len(), BOTS.len());
}

/// It's called by its id, as every bot is (ADR 58), and by nothing else.
#[test]
fn the_starters_lead_is_called_lead_and_is_in_every_project() {
    let dir = factory(BOTS);
    let f = load_factory(dir.path()).expect("all of them");
    let team = f.team();
    assert_eq!(team.lead.as_str(), "lead");
    assert_eq!(f.bots["lead"].config.bot.name, "Lead");
    assert_eq!(team.called("Lead", |m| m == "you"), Some(team.lead));
    assert_eq!(team.called("travis", |m| m == "you"), None);
    let one_that_lists_nobody = crate::chat::Chat::Project(&[]);
    assert!(team.is_in(one_that_lists_nobody, "lead"));
}

#[test]
fn each_bot_has_both_files_and_nothing_else_is_in_it() {
    let mut paths: Vec<String> = vec!["template.toml".into()];
    for id in BOTS {
        paths.push(format!("bots/{id}/bot.toml"));
        paths.push(format!("bots/{id}/system.md"));
    }
    let mut files: Vec<&str> = FILES.iter().map(|(p, _)| *p).collect();
    paths.sort();
    files.sort_unstable();
    assert_eq!(files, paths);
    for (path, text) in FILES {
        assert_eq!(check_text(path, text), None);
        assert_eq!(check_toml(path, text), None);
    }
}

/// Its tools say what they do; when to use which is the lead's to know. The
/// words are what `/new-project` and `/new-bot` begin a message with
/// (`tui/wanted.rs`).
#[test]
fn the_lead_is_told_when_to_propose_a_project_or_a_bot_and_to_write_on_the_cards_there_are() {
    let (_, told) = bot("lead").unwrap();
    for says in [
        "`propose_bot`",
        "\"New bot:\"",
        "Before you propose one, know what it should do, for whom, and how someone sees",
        "What a bot may do isn't yours to change",
        "at most two questions",
        "One card is enough",
        "`propose_project`",
        "\"New project:\"",
        "change the same files wait for each other",
        "Write it on each card it concerns, and say in your reply which",
    ] {
        assert!(told.contains(says), "{says}");
    }
}

/// A new factory's first conversation (spec §13.1). What the lead's first run
/// is told besides is forged's (`first_run.rs`).
#[test]
fn the_lead_is_told_how_a_new_factorys_first_conversation_goes() {
    let (_, told) = bot("lead").unwrap();
    for says in [
        "A new factory has you and no other bot.",
        "in two or three sentences what it is, then ask what the person wants help with first",
        "If you haven't read any code, say so",
        "Ask one thing at a time",
        "propose the first bots, only those that have work now",
        "read it: the person is asked then",
    ] {
        assert!(told.contains(says), "{says}");
    }
}

/// Only lead changes cards that are there, and starts work on one, for
/// which it asks you each time unless you keep your answer (ADR 15, ADR
/// 38). No starter bot writes in the factory's folder by a brief (ADR 19),
/// carries an MCP rule (a server the factory lacks refuses the bot) or a
/// secret. Only glossary-keeper proposes glossary terms and decisions, as
/// spec §5 gives it "propose to `knowledge/`" (ADR 24), and each proposal
/// waits for you.
#[test]
fn only_lead_changes_and_readies_cards_and_no_starter_bot_holds_a_secret() {
    use crate::permissions::{BotsRule, Mode, ProjectsRule};
    for id in BOTS {
        let (toml, _) = bot(id).unwrap();
        let read: BotToml = toml::from_str(toml).unwrap();
        let p = &read.permissions;
        assert_eq!(read.bot.id.as_str(), *id);
        let lead = *id == "lead";
        assert_eq!(
            (p.board.ready_card, p.board.move_card, p.board.edit_card),
            (
                lead.then_some(Mode::Ask),
                lead.then_some(Mode::Always),
                lead.then_some(Mode::Always)
            ),
            "{id}"
        );
        // Only lead proposes projects and bots, each of which you say yes to.
        let proposes = if lead {
            (ProjectsRule::Ask, BotsRule::Ask)
        } else {
            (ProjectsRule::Never, BotsRule::Never)
        };
        assert_eq!((p.projects, p.bots), proposes, "{id}");
        assert_eq!(p.board.propose_brief, None, "{id}");
        let knowledge = (*id == "glossary-keeper").then_some(Mode::Ask);
        assert_eq!(
            (p.board.propose_glossary_term, p.board.propose_adr),
            (knowledge, knowledge),
            "{id}"
        );
        assert!(
            p.mcp.is_empty() && p.secrets.is_empty() && p.env.is_empty(),
            "{id}"
        );
        assert!(p.commands.is_empty(), "{id} asks before each command");
        assert_eq!(p.git.hooks, Mode::Never, "{id}");
    }
}
