use super::*;
use crate::config::{BotToml, load_factory};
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
        "[factory]\nid = \"acme\"\nname = \"ACME\"\nschema_version = 2\n",
    );
    let mut channels = "[[channel]]\nname = \"all\"\n".to_string();
    if ids.contains(&RETRO_BOT) {
        channels.push('\n');
        channels.push_str(file("channels.toml").unwrap());
    }
    write("channels.toml", &channels);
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
        let dir = factory(&[id]);
        let f = load_factory(dir.path()).unwrap_or_else(|e| panic!("{id}: {e:?}"));
        assert_eq!(f.bots.len(), 1, "{id}");
    }
    let dir = factory(BOTS);
    let f = load_factory(dir.path()).expect("all of them");
    assert_eq!(f.bots.len(), BOTS.len());
    assert!(f.is_member(RETRO_BOT, "retro"));
}

#[test]
fn each_bot_has_both_files_and_nothing_else_is_in_it() {
    let mut paths: Vec<String> = vec!["template.toml".into(), "channels.toml".into()];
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

/// A starter bot never starts work by moving a card to Ready, nor writes
/// in the factory's folder by a brief (ADR 15, ADR 19), carries no MCP
/// rule (a server the factory lacks refuses the bot) and no secret. Only
/// domain-expert proposes glossary terms and decisions, as spec §5 gives
/// it "propose to `knowledge/`" (ADR 24), and each proposal waits for you.
#[test]
fn no_starter_bot_readies_cards_proposes_briefs_or_holds_a_secret() {
    for id in BOTS {
        let (toml, _) = bot(id).unwrap();
        let read: BotToml = toml::from_str(toml).unwrap();
        let p = &read.permissions;
        assert_eq!(read.bot.id.as_str(), *id);
        assert_eq!(
            (p.board.ready_card, p.board.propose_brief),
            (None, None),
            "{id}"
        );
        let knowledge = (*id == "domain-expert").then_some(crate::permissions::Mode::Ask);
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
        assert_eq!(p.git.hooks, crate::permissions::Mode::Never, "{id}");
    }
}
