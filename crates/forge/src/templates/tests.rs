use super::*;
use forge_proto::{TemplateBot, TemplateFile, TemplateMcp};

fn preview() -> TemplatePreview {
    TemplatePreview {
        name: "retro".into(),
        author: "Forge".into(),
        version: "1.0.0".into(),
        description: "Retros.".into(),
        url: "https://example.com/t.git".into(),
        folder: "retro".into(),
        commit: "a".repeat(40),
        digest: "b".repeat(64),
        bots: vec![TemplateBot {
            id: "retro-bot".into(),
            name: "Retro bot".into(),
            description: String::new(),
            permissions: "[files]\nread = \"always\"\n".into(),
            narrowed_from: None,
            grants: vec!["kind = \"command\", rule = \"git push\", mode = \"always\"".into()],
            memories: 3,
        }],
        skills: vec!["retro".into()],
        routines: vec!["look-back".into()],
        mcp: vec![TemplateMcp {
            server: "tracker".into(),
            in_factory: false,
        }],
        files: vec![TemplateFile {
            path: "bots/retro-bot/system.md".into(),
            text: "Run retros.\n\u{1b}]0;pwned\u{7}Then push.".into(),
        }],
        refused: Vec::new(),
    }
}

fn text(lines: &[Line]) -> String {
    lines
        .iter()
        .map(|l| format!("{}{}", " ".repeat(usize::from(l.indent)), l.text))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_preview_says_everything_installing_writes() {
    let all = text(&shown(&preview(), Shown::InFull));
    for said in [
        "Template retro 1.0.0, by Forge",
        "from https://example.com/t.git, folder retro, commit aaaa",
        "retro-bot (Retro bot)",
        "    read = \"always\"",
        "your grants on this Mac for a bot named retro-bot",
        "rule = \"git push\"",
        "Skills: retro",
        "Routines: look-back (installed switched off",
        "MCP server tracker: not in this factory",
        "── bots/retro-bot/system.md",
        "  Run retros.",
        "  Then push.",
    ] {
        assert!(all.contains(said), "{said:?} in:\n{all}");
    }
    assert!(!all.contains("pwned") && !all.contains('\u{1b}'), "{all}");
    assert!(!all.contains("can't be installed"), "{all}");
}

#[test]
fn an_earlier_bots_memories_are_said_to_go_after_all_else_of_the_bot() {
    let mut p = preview();
    let last = |p: &TemplatePreview| {
        let mut lines = bots(p);
        let last = lines.pop().expect("a line");
        (last.indent, last.tone, last.text)
    };
    let warned = |text: &str| (4, Tone::Warn, text.to_string());
    let several = "3 memories of an earlier bot named retro-bot go when you install: the new one \
                   starts with none";
    assert_eq!(last(&p), warned(several));
    p.bots[0].memories = 1;
    let one = "1 memory of an earlier bot named retro-bot goes when you install: the new one \
               starts with none";
    assert_eq!(last(&p), warned(one));
    p.bots[0].memories = 0;
    let all = text(&bots(&p));
    assert!(!all.contains("earlier bot"), "{all}");
}

#[test]
fn why_it_cant_be_installed_comes_last() {
    let mut p = preview();
    p.refused = vec!["bot `developer` is also bots/developer: rename this one".into()];
    let lines = shown(&p, Shown::Paths);
    let last = lines.last().expect("a line");
    assert_eq!(last.tone, Tone::Warn);
    assert!(last.text.contains("bot `developer`"), "{last:?}");
}

#[test]
fn a_path_on_this_mac_is_made_whole() {
    let here = Path::new("/Users/you/src");
    assert_eq!(
        source("templates/retro", here),
        "/Users/you/src/templates/retro"
    );
    assert_eq!(source(".", here), "/Users/you/src/.");
    for kept in [
        "/abs/path",
        "https://example.com/t.git",
        "file:///abs",
        "git@github.com:acme/t.git",
    ] {
        assert_eq!(source(kept, here), kept);
    }
}

#[test]
fn what_installing_wrote_is_named() {
    let done = TemplateInstalled {
        name: "retro".into(),
        commit: "c".repeat(40),
        files: vec!["templates/retro/template.toml".into(), "forge.lock".into()],
        switched_off: vec!["look-back".into()],
    };
    assert_eq!(
        installed(&done),
        "Installed template retro at cccccccccccc, writing templates/retro/template.toml, \
         forge.lock. Its routines are off on this Mac until you switch them on: look-back."
    );
}

#[test]
fn forges_lines_hold_the_templates_words_one_space_apart() {
    let mut p = preview();
    p.description = format!("a{}b\u{3000}\u{3000}c\u{2800}\u{2800}d", " ".repeat(50));
    p.bots[0].name = "Retro    bot".into();
    for l in shown(&p, Shown::Paths) {
        if l.tone != Tone::File {
            assert!(!l.text.contains("  "), "{l:?}");
            assert!(!l.text.contains(['\u{3000}', '\u{2800}']), "{l:?}");
        }
    }
}

#[test]
fn a_bot_you_narrowed_shows_what_you_took_and_what_stays() {
    let mut p = preview();
    p.bots[0].narrowed_from =
        Some("env = [\"HOME\"]\n\n[files]\nread = \"always\"\nwrite = \"ask\"\n".into());
    p.bots[0].permissions = "env = []\n\n[files]\nread = \"always\"\nwrite = \"never\"\n".into();
    let lines = shown(&p, Shown::Paths);
    let said: Vec<(Tone, &str)> = lines.iter().map(|l| (l.tone, l.text.as_str())).collect();
    let at = said
        .iter()
        .position(|l| {
            l.1.contains("as you narrowed them (− the template's, + yours)")
        })
        .expect("said");
    let want = [
        "− env = [\"HOME\"]",
        "+ env = []",
        "  ",
        "  [files]",
        "  read = \"always\"",
        "− write = \"ask\"",
        "+ write = \"never\"",
    ];
    let got: Vec<(Tone, &str)> = said[at + 1..at + 8].to_vec();
    let want: Vec<(Tone, &str)> = want.iter().map(|w| (Tone::File, *w)).collect();
    assert_eq!(got, want, "{said:?}");
}

#[test]
fn permissions_too_long_to_set_side_by_side_are_both_shown_in_full() {
    let mut p = preview();
    let rules = |mode: &str| -> String {
        let one = |i| format!("rule = \"r{i}\", mode = \"{mode}\"");
        (0..1100).map(one).collect::<Vec<_>>().join("\n")
    };
    p.bots[0].grants.clear();
    p.bots[0].narrowed_from = Some(rules("always"));
    p.bots[0].permissions = rules("ask");
    let text = text(&shown(&p, Shown::Paths));
    let yours = text
        .find("its permissions, as you narrowed them:")
        .expect("yours");
    let theirs = text
        .find("the template's own, which you narrowed:")
        .expect("theirs");
    assert!(yours < theirs, "{text}");
    assert_eq!(text.matches("\", mode = \"ask\"").count(), 1100);
    assert_eq!(text.matches("\", mode = \"always\"").count(), 1100);
}

#[test]
fn several_bots_are_numbered_and_one_is_not() {
    let mut p = preview();
    let one = text(&shown(&p, Shown::Paths));
    assert!(
        one.contains("  retro-bot (Retro bot)") && !one.contains("1. "),
        "{one}"
    );
    let mut other = p.bots[0].clone();
    other.id = "other".into();
    p.bots.push(other);
    let text = text(&shown(&p, Shown::Paths));
    assert!(
        text.contains("1. retro-bot (Retro bot)") && text.contains("2. other"),
        "{text}"
    );
}

fn update() -> TemplateUpdate {
    TemplateUpdate {
        name: "retro".into(),
        url: "https://example.com/t.git".into(),
        folder: "retro".into(),
        from: "a".repeat(40),
        to: "c".repeat(40),
        digest: "d".repeat(64),
        files: vec![
            TemplateChange {
                path: "bots/retro-bot/system.md".into(),
                by: ChangedBy::Both,
                taken: false,
                base: Some("Run retros.\n".into()),
                yours: Some("Run retros.\nMine.\n".into()),
                theirs: Some("Run retros.\n\u{1b}]0;pwned\u{7}Theirs.\n".into()),
            },
            TemplateChange {
                path: "skills/retro/old.md".into(),
                by: ChangedBy::Theirs,
                taken: true,
                base: None,
                yours: Some("Old.\n".into()),
                theirs: None,
            },
        ],
        bots: vec![forge_proto::TemplateBotChange {
            id: "retro-bot".into(),
            before: String::new(),
            after: "commands = [\"cargo test\"]\n".into(),
        }],
        new_bots: vec![forge_proto::TemplateNewBot {
            id: "notes".into(),
            grants: vec!["kind = \"command\", rule = \"git push\"".into()],
            memories: 2,
        }],
        switched_off: vec!["look-back".into()],
        base_unread: None,
        refused: Vec::new(),
        applied: false,
        written: Vec::new(),
        removed: Vec::new(),
    }
}

#[test]
fn an_update_says_what_it_does_with_each_file_and_each_bot() {
    let lines = updated(&update());
    let all = text(&lines);
    for said in [
        "Update template retro from aaaaaaaaaaaa to cccccccccccc",
        "retro-bot's permissions change (− now, + after):",
        "+ commands = [\"cargo test\"]",
        "notes is new:",
        "your grants on this Mac for a bot named notes, which it would have too:",
        "rule = \"git push\"",
        "2 memories of an earlier bot named notes go when you update: the new one starts with none",
        "Routines it adds or changes, switched off on this Mac: look-back",
        "── bots/retro-bot/system.md: you both changed it: yours stays",
        "+ Mine.",
        "+ Theirs.",
        "── skills/retro/old.md: the template removed it: yours is removed",
        "− Old.",
    ] {
        assert!(all.contains(said), "{said}: {all}");
    }
    // The template's words are its own: after the gutter, escapes gone.
    assert!(!all.contains('\u{1b}'), "{all}");
    let theirs = lines
        .iter()
        .find(|l| l.text.contains("Theirs."))
        .expect("shown");
    assert_eq!(theirs.tone, Tone::File);
}

#[test]
fn an_update_with_no_file_to_write_says_whether_it_only_pins() {
    let nothing = TemplateUpdate {
        files: Vec::new(),
        bots: Vec::new(),
        new_bots: Vec::new(),
        switched_off: Vec::new(),
        ..update()
    };
    assert!(text(&updated(&nothing)).contains("applying only pins forge.lock to cccccccccccc"));
    let same = TemplateUpdate {
        to: nothing.from.clone(),
        ..nothing
    };
    assert!(text(&updated(&same)).contains("Nothing to update"));
}
