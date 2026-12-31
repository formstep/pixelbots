use super::*;
use crate::command::parse;
use crate::config::schema::{BoardModes, FilePerms, GitPerms};

/// A template bot's `bot.toml` with `permissions` under its `[permissions]`.
fn bot(permissions: &str) -> String {
    format!(
        "[bot]\nid = \"retro-bot\"\nname = \"Retro\"\ndescription = \"Runs retros\"\n\n\
         [permissions]\n{permissions}"
    )
}

/// The template's own: a bit of everything, to narrow or widen.
const THEIRS: &str = r#"env = ["HOME", "LANG"]
sandbox = "automated"
commands = [
  { rule = "cargo …", mode = "always" },
  { rule = "rm -rf …", mode = "never" },
  { rule = "git push …", mode = "ask" },
]
mcp = [
  { server = "gh", tools = ["issues", "pulls"], mode = "always" },
  { server = "slack", mode = "never" },
]
secrets = [{ name = "NPM_TOKEN", commands = ["npm publish", "npm whoami"] }]
files = { read = "always", write = "ask", delete = "never" }
git = { read = "always", write = "ask", push = "never", hooks = "never" }
board = { comment = "always", create_card = "ask" }
"#;

/// `THEIRS` with `old` replaced by `new`, once.
fn changed(old: &str, new: &str) -> String {
    assert_eq!(THEIRS.matches(old).count(), 1, "{old}");
    THEIRS.replace(old, new)
}

/// Why changing `old` to `new` in the template's permissions is refused.
fn refused(old: &str, new: &str) -> Vec<String> {
    narrowed(&bot(THEIRS), &bot(&changed(old, new))).expect_err(new)
}

fn allowed(old: &str, new: &str) {
    let now = bot(&changed(old, new));
    assert_eq!(narrowed(&bot(THEIRS), &now), Ok(()), "{old} → {new}");
}

fn says(why: &[String], words: &str) {
    assert!(
        why.iter().any(|w| w.contains(words)),
        "{why:?} doesn't say {words}"
    );
}

#[test]
fn the_same_file_or_one_set_out_differently_narrows_nothing_and_is_taken() {
    assert_eq!(narrowed(&bot(THEIRS), &bot(THEIRS)), Ok(()));
    let reflowed = bot(&format!("# mine\n{}", THEIRS.replace("\n  {", "\n    {")));
    assert_eq!(narrowed(&bot(THEIRS), &reflowed), Ok(()));
}

#[test]
fn a_mode_only_moves_toward_never() {
    allowed(r#"write = "ask", delete"#, r#"write = "never", delete"#);
    allowed(
        r#"board = { comment = "always""#,
        r#"board = { comment = "ask""#,
    );
    allowed(r#"git = { read = "always""#, r#"git = { read = "never""#);
    says(
        &refused(r#"write = "ask", delete"#, r#"write = "always", delete"#),
        "files.write would be allowed",
    );
    says(
        &refused(r#"delete = "never""#, r#"delete = "ask""#),
        "files.delete would be asked about",
    );
    says(
        &refused(r#"create_card = "ask""#, r#"create_card = "always""#),
        "board.create_card would be allowed",
    );
    for (old, new, said) in [
        (
            r#"git = { read = "always", write = "ask""#,
            r#"git = { read = "always", write = "always""#,
            "git.write",
        ),
        (r#"push = "never""#, r#"push = "ask""#, "git.push"),
        (r#"hooks = "never""#, r#"hooks = "always""#, "git.hooks"),
    ] {
        says(&refused(old, new), said);
    }
    let read = r#"files = { read = "always", write = "ask", delete = "never" }"#;
    let less = r#"files = { read = "ask", write = "ask", delete = "never" }"#;
    let was = bot(&changed(read, less));
    let why = narrowed(&was, &bot(THEIRS)).unwrap_err();
    says(&why, "files.read would be allowed");
    let git = r#"git = { read = "always", write = "ask", push = "never", hooks = "never" }"#;
    let less = r#"git = { read = "ask", write = "ask", push = "never", hooks = "never" }"#;
    let why = narrowed(&bot(&changed(git, less)), &bot(THEIRS)).unwrap_err();
    says(&why, "git.read would be `always`, not `ask`");
}

#[test]
fn a_board_action_the_template_left_out_stays_out() {
    // Ready, briefs, terms and decisions are never with no rule of the
    // bot's (ADR 15, 19, 24): even an `ask` for them would open what was
    // shut.
    for action in [
        "ready_card",
        "propose_brief",
        "propose_glossary_term",
        "propose_adr",
    ] {
        let why = refused(
            r#"board = { comment = "always""#,
            &format!(r#"board = {{ {action} = "ask", comment = "always""#),
        );
        says(
            &why,
            &format!("board.{action} would be asked about, not denied"),
        );
    }
    allowed(
        r#"board = { comment = "always""#,
        r#"board = { ready_card = "never", comment = "always""#,
    );
    // An action asked about when left out may be said `ask`.
    allowed(
        r#"board = { comment = "always""#,
        r#"board = { comment = "always", ready_card = "never""#,
    );
    for action in ["move_card", "edit_card"] {
        allowed(
            r#"board = { comment = "always""#,
            &format!(r#"board = {{ {action} = "ask", comment = "always""#),
        );
        let why = refused(
            r#"board = { comment = "always""#,
            &format!(r#"board = {{ {action} = "always", comment = "always""#),
        );
        says(
            &why,
            &format!("board.{action} would be allowed, not asked about"),
        );
    }
}

#[test]
fn proposing_projects_or_bots_may_only_be_taken_away() {
    let board = r#"board = { comment = "always", create_card = "ask" }"#;
    for what in ["projects", "bots"] {
        let with = |rule: &str| format!("{what} = \"{rule}\"\n{board}");
        says(
            &refused(board, &with("ask")),
            &format!("{what} would be `ask`, not `never`"),
        );
        allowed(board, &with("never"));
        let proposes = bot(&changed(board, &with("ask")));
        assert_eq!(narrowed(&proposes, &bot(THEIRS)), Ok(()));
    }
}

#[test]
fn the_sandbox_only_holds_more() {
    allowed(r#"sandbox = "automated""#, r#"sandbox = "always""#);
    says(
        &refused(r#"sandbox = "automated""#, r#"sandbox = "never""#),
        "sandbox `never` holds fewer",
    );
    let always = bot(&changed(
        r#"sandbox = "automated""#,
        r#"sandbox = "always""#,
    ));
    let why = narrowed(&always, &bot(THEIRS)).unwrap_err();
    says(
        &why,
        "sandbox `automated` holds fewer of its commands than `always`",
    );
}

#[test]
fn env_names_only_go() {
    allowed(r#"env = ["HOME", "LANG"]"#, r#"env = ["HOME"]"#);
    allowed(r#"env = ["HOME", "LANG"]"#, "env = []");
    says(
        &refused(
            r#"env = ["HOME", "LANG"]"#,
            r#"env = ["HOME", "LANG", "AWS_PROFILE"]"#,
        ),
        "env `AWS_PROFILE`",
    );
}

#[test]
fn a_never_rule_stays_or_covers_more() {
    says(
        &refused(
            r#"  { rule = "rm -rf …", mode = "never" },
"#,
            "",
        ),
        "command `rm -rf …` would no longer be never",
    );
    says(
        &refused(
            r#"rule = "rm -rf …", mode = "never""#,
            r#"rule = "rm -rf …", mode = "ask""#,
        ),
        "no longer be never",
    );
    says(
        &refused(
            r#"rule = "rm -rf …", mode = "never""#,
            r#"rule = "rm -rf /", mode = "never""#,
        ),
        "`rm -rf …` would no longer be never",
    );
    allowed(
        r#"rule = "rm -rf …", mode = "never""#,
        r#"rule = "rm …", mode = "never""#,
    );
    allowed(
        r#"rule = "git push …", mode = "ask""#,
        r#"rule = "git push …", mode = "never""#,
    );
    allowed(
        r#"rule = "git push …", mode = "ask""#,
        r#"rule = "curl …", mode = "never""#,
    );
}

#[test]
fn an_always_rule_stays_goes_or_covers_less() {
    allowed(
        r#"  { rule = "cargo …", mode = "always" },
"#,
        "",
    );
    allowed(
        r#"rule = "cargo …", mode = "always""#,
        r#"rule = "cargo test …", mode = "always""#,
    );
    allowed(
        r#"rule = "cargo …", mode = "always""#,
        r#"rule = "cargo test", mode = "always""#,
    );
    allowed(
        r#"rule = "cargo …", mode = "always""#,
        r#"rule = "cargo …", mode = "ask""#,
    );
    says(
        &refused(
            r#"rule = "git push …", mode = "ask""#,
            r#"rule = "git push …", mode = "always""#,
        ),
        "command `git push …` would be always",
    );
    says(
        &refused(
            r#"rule = "git push …", mode = "ask""#,
            r#"rule = "curl …", mode = "always""#,
        ),
        "command `curl …` would be always",
    );
    let narrow = bot(&changed(r#"rule = "cargo …""#, r#"rule = "cargo test""#));
    let why = narrowed(&narrow, &bot(THEIRS)).unwrap_err();
    says(&why, "command `cargo …` would be always");
    let exact = bot(&changed(r#"rule = "cargo …""#, r#"rule = "cargo""#));
    let why = narrowed(&exact, &bot(THEIRS)).unwrap_err();
    says(&why, "command `cargo …` would be always");
}

#[test]
fn an_ask_rule_decides_nothing_an_always_does_not_so_it_comes_and_goes() {
    allowed(
        r#"  { rule = "git push …", mode = "ask" },
"#,
        "",
    );
    allowed(
        r#"rule = "git push …", mode = "ask""#,
        r#"rule = "curl …", mode = "ask""#,
    );
}

#[test]
fn a_rule_that_does_not_read_is_refused_never_left_out() {
    says(
        &refused(
            r#"rule = "rm -rf …", mode = "never""#,
            r#"rule = "env A=1 rm …", mode = "never""#,
        ),
        "sets a variable",
    );
    says(
        &refused(
            r#"rule = "git push …", mode = "ask""#,
            r#"rule = "a | b", mode = "ask""#,
        ),
        "one command",
    );
}

#[test]
fn mcp_rules_narrow_as_command_rules_do() {
    // An `always` for fewer tools narrows; for every tool, widens.
    allowed(
        r#"tools = ["issues", "pulls"], mode = "always""#,
        r#"tools = ["issues"], mode = "always""#,
    );
    says(
        &refused(
            r#"tools = ["issues", "pulls"], mode = "always""#,
            r#"tools = [], mode = "always""#,
        ),
        "mcp `gh` (every tool) would be always",
    );
    says(
        &refused(
            r#"tools = ["issues", "pulls"], mode = "always""#,
            r#"tools = ["issues", "pulls", "merge"], mode = "always""#,
        ),
        "mcp `gh` (issues, pulls, merge)",
    );
    says(
        &refused(r#"server = "gh""#, r#"server = "github""#),
        "mcp `github`",
    );
    // A `never` for every tool may not be cut down to some.
    says(
        &refused(
            r#"{ server = "slack", mode = "never" }"#,
            r#"{ server = "slack", tools = ["post"], mode = "never" }"#,
        ),
        "mcp `slack` (every tool) would no longer be never",
    );
    says(
        &refused(
            r#"  { server = "slack", mode = "never" },
"#,
            "",
        ),
        "mcp `slack` (every tool) would no longer be never",
    );
    allowed(
        r#"{ server = "gh", tools = ["issues", "pulls"], mode = "always" }"#,
        r#"{ server = "gh", mode = "never" }"#,
    );
}

#[test]
fn secrets_only_go() {
    allowed(
        r#"commands = ["npm publish", "npm whoami"]"#,
        r#"commands = ["npm whoami"]"#,
    );
    allowed(
        r#"secrets = [{ name = "NPM_TOKEN", commands = ["npm publish", "npm whoami"] }]"#,
        "secrets = []",
    );
    says(
        &refused(
            r#"commands = ["npm publish", "npm whoami"]"#,
            r#"commands = ["npm publish", "npm whoami", "npm …"]"#,
        ),
        "secret `NPM_TOKEN` would be given to `npm …`",
    );
    says(
        &refused(r#"name = "NPM_TOKEN""#, r#"name = "GH_TOKEN""#),
        "secret `GH_TOKEN` would be given to it",
    );
}

#[test]
fn nothing_but_its_permissions_may_change() {
    let was = bot(THEIRS);
    for now in [
        was.replace("name = \"Retro\"", "name = \"Retro2\""),
        was.replace(
            "[permissions]",
            "[model]\nmodel = \"opus\"\n\n[permissions]",
        ),
        was.replace("[permissions]", "[budgets]\ntokens = 1000\n\n[permissions]"),
    ] {
        assert_ne!(now, was);
        let why = narrowed(&was, &now).unwrap_err();
        says(&why, "only its [permissions] may change here");
    }
    says(&narrowed(&was, "[bot\n").unwrap_err(), "bot.toml:");
    says(
        &narrowed(
            &was,
            &was.replace("[permissions]", "[permissions]\nsudo = true"),
        )
        .unwrap_err(),
        "bot.toml:",
    );
    says(
        &narrowed("nope", &was).unwrap_err(),
        "the template's bot.toml doesn't read",
    );
}

#[test]
fn every_widening_is_said_not_only_the_first() {
    let now = changed(
        r#"env = ["HOME", "LANG"]"#,
        r#"env = ["HOME", "LANG", "A"]"#,
    )
    .replace(r#"sandbox = "automated""#, r#"sandbox = "never""#)
    .replace(r#"push = "never""#, r#"push = "always""#);
    let why = narrowed(&bot(THEIRS), &bot(&now)).unwrap_err();
    assert_eq!(why.len(), 3, "{why:?}");
}

/// What the rules decide for each probe, as ranks: 0 denied, 2 allowed.
fn decisions(p: &PermissionsSection) -> Vec<(String, u8)> {
    let rules = bot_rules(p).unwrap();
    let commands = [
        "cargo",
        "cargo test",
        "cargo test x",
        "cargo build",
        "rm x",
        "rm -rf x",
        "rm -rf /",
        "git push origin",
        "git status",
        "curl x",
        "ls",
    ];
    let mut out: Vec<(String, u8)> = commands
        .iter()
        .map(|c| {
            (
                c.to_string(),
                verdict_rank(rules.decide_command(&parse(c).unwrap()).verdict),
            )
        })
        .collect();
    for (server, tool) in [
        ("gh", "issues"),
        ("gh", "pulls"),
        ("gh", "merge"),
        ("slack", "post"),
        ("x", "y"),
    ] {
        let verdict = rules.decide_tool(server, tool).verdict;
        out.push((format!("{server}/{tool}"), verdict_rank(verdict)));
    }
    for op in FileOp::ALL {
        out.push((
            format!("files.{op}"),
            verdict_rank(rules.decide(Action::File(*op)).verdict),
        ));
    }
    for a in BoardAction::ALL {
        out.push((
            format!("board.{a}"),
            verdict_rank(rules.decide(Action::Board(*a)).verdict),
        ));
    }
    out.push((
        "hooks".into(),
        u8::from(rules.hooks() == crate::permissions::Hooks::Run) * 2,
    ));
    out
}

/// Every set of up to three rules from a pool, each in every mode, in
/// place of `was`'s rules: how many the check took, of how many, having
/// found that none it took decides a probe more loosely than `was`.
fn sweep(was: &PermissionsSection) -> (usize, usize) {
    let before = decisions(was);
    let rules = [
        "cargo",
        "cargo …",
        "cargo test",
        "cargo test …",
        "rm",
        "rm …",
        "rm -rf …",
        "git push …",
        "curl …",
    ];
    let mcp: [(&str, &[&str]); 4] = [
        ("gh", &[]),
        ("gh", &["issues"]),
        ("gh", &["issues", "pulls"]),
        ("slack", &[]),
    ];
    let modes = [Mode::Always, Mode::Ask, Mode::Never];
    let command = |r: &&str| {
        modes.map(|mode| {
            (
                Some(CommandRuleToml {
                    rule: (*r).into(),
                    mode,
                }),
                None,
            )
        })
    };
    let tool = |(server, tools): &(&str, &[&str])| {
        modes.map(|mode| {
            let rule = McpRuleToml {
                server: crate::ids::Slug::new(*server).unwrap(),
                tools: tools.iter().map(ToString::to_string).collect(),
                mode,
            };
            (None, Some(rule))
        })
    };
    let pool: Vec<(Option<CommandRuleToml>, Option<McpRuleToml>)> = rules
        .iter()
        .flat_map(command)
        .chain(mcp.iter().flat_map(tool))
        .collect();
    let (mut taken, mut tried) = (0, 0);
    let n = pool.len();
    for a in 0..=n {
        for b in a..=n {
            for c in b..=n {
                // `n` is no rule: sets of fewer than three.
                let mut now = PermissionsSection {
                    commands: Vec::new(),
                    mcp: Vec::new(),
                    ..was.clone()
                };
                for i in [a, b, c].into_iter().filter(|&i| i < n) {
                    let (cmd, tool) = pool[i].clone();
                    now.commands.extend(cmd);
                    now.mcp.extend(tool);
                }
                tried += 1;
                if !widenings(was, &now).is_empty() {
                    continue;
                }
                taken += 1;
                for ((probe, b), (_, a)) in before.iter().zip(decisions(&now)) {
                    assert!(a <= *b, "{probe} is looser under {now:?} than {was:?}");
                }
            }
        }
    }
    (taken, tried)
}

#[test]
fn whatever_it_takes_the_rules_decide_nothing_looser() {
    let read = |perms: &str| toml::from_str::<BotToml>(&bot(perms)).unwrap().permissions;
    // The template's, with two nevers any set must cover; one with none;
    // and one whose never is a whole command, not a prefix.
    let theirs = read(THEIRS);
    let no_nevers = read(
        r#"commands = [{ rule = "cargo …", mode = "always" }, { rule = "rm …", mode = "ask" }]
mcp = [{ server = "gh", tools = ["issues", "pulls"], mode = "always" }]
"#,
    );
    let exact_never = read(
        r#"commands = [{ rule = "cargo test …", mode = "always" }, { rule = "rm", mode = "never" }]
mcp = [{ server = "gh", mode = "always" }]
"#,
    );
    for (was, least) in [(&theirs, 60), (&no_nevers, 6000), (&exact_never, 1000)] {
        let (taken, tried) = sweep(was);
        assert!(
            taken >= least && taken < tried,
            "{taken} of {tried} for {was:?}"
        );
    }
    let was = theirs;
    let before = decisions(&was);
    // And each mode and section on its own.
    let files = [Mode::Always, Mode::Ask, Mode::Never];
    for read in files {
        for write in files {
            for delete in files {
                for push in files {
                    let now = PermissionsSection {
                        files: FilePerms {
                            read,
                            write,
                            delete,
                        },
                        git: GitPerms { push, ..was.git },
                        board: BoardModes {
                            ready_card: Some(write),
                            ..was.board
                        },
                        ..was.clone()
                    };
                    if widenings(&was, &now).is_empty() {
                        for ((probe, b), (_, a)) in before.iter().zip(decisions(&now)) {
                            assert!(a <= *b, "{probe} is looser under {now:?}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_rule_of_the_templates_that_does_not_read_is_no_never_to_drop() {
    let unread = r#"commands = [{ rule = "env A=1 rm …", mode = "never" }]
"#;
    let why = narrowed(&bot(unread), &bot("commands = []\n")).unwrap_err();
    says(&why, "the template's own rules don't read");
}
