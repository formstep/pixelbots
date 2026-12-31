use super::*;
use crate::command::parse;

#[test]
fn a_team_rule_isnt_kept_under_a_policy_that_asks_or_a_never() {
    let always = |rule: &str| Grant::Command {
        rule: rule.into(),
        mode: Mode::Always,
    };
    let mut rules = RuleSet::from_grants(
        &[
            Grant::Command {
                rule: "git push …".into(),
                mode: Mode::Ask,
            },
            Grant::Files {
                op: FileOp::Delete,
                mode: Mode::Ask,
            },
            Grant::Board {
                action: BoardAction::Comment,
                mode: Mode::Ask,
            },
        ],
        RuleSource::FactoryPolicy,
    )
    .unwrap();
    rules.extend(
        RuleSet::from_grants(
            &[
                Grant::Command {
                    rule: "rm …".into(),
                    mode: Mode::Never,
                },
                Grant::Files {
                    op: FileOp::Write,
                    mode: Mode::Never,
                },
            ],
            RuleSource::Bot,
        )
        .unwrap(),
    );
    for (grant, why) in [
        (
            always("git push origin main"),
            "a factory policy asks each time for `git push origin main`",
        ),
        (always("rm -rf x"), "a rule says never for `rm -rf x`"),
        (
            Grant::Files {
                op: FileOp::Delete,
                mode: Mode::Always,
            },
            "a factory policy asks each time for files.delete",
        ),
        (
            Grant::Files {
                op: FileOp::Write,
                mode: Mode::Always,
            },
            "a rule says never for files.write",
        ),
        (
            Grant::Board {
                action: BoardAction::Comment,
                mode: Mode::Always,
            },
            "a factory policy asks each time for board.comment",
        ),
        (always("ls; rm x"), "`ls; rm x` isn't a rule"),
    ] {
        assert_eq!(rules.cant_keep(&grant).as_deref(), Some(why));
    }
    for fine in [
        always("ls"),
        always("git status"),
        Grant::Files {
            op: FileOp::Read,
            mode: Mode::Always,
        },
        Grant::Board {
            action: BoardAction::CreateCard,
            mode: Mode::Always,
        },
    ] {
        assert_eq!(rules.cant_keep(&fine), None, "{fine:?}");
    }
}

#[test]
fn an_mcp_tool_is_asked_about_unless_a_rule_covers_it_and_never_wins() {
    let rule = |server: &str, tools: &[&str], mode, source| McpRule {
        server: server.into(),
        tools: tools.iter().map(|t| (*t).to_string()).collect(),
        mode,
        source,
    };
    let rules = RuleSet {
        mcp: vec![
            rule(
                "github",
                &["get_pull_request", "list_issues"],
                Mode::Always,
                RuleSource::Bot,
            ),
            rule(
                "github",
                &["merge_pull_request"],
                Mode::Never,
                RuleSource::Bot,
            ),
            rule("sentry", &[], Mode::Never, RuleSource::Bot),
            rule("linear", &[], Mode::Always, RuleSource::Bot),
            rule(
                "linear",
                &["delete_issue"],
                Mode::Ask,
                RuleSource::FactoryPolicy,
            ),
        ],
        ..RuleSet::default()
    };
    let verdict = |server, tool| rules.decide_tool(server, tool).verdict;
    assert_eq!(verdict("github", "get_pull_request"), Verdict::Allow);
    assert_eq!(
        verdict("github", "create_issue"),
        Verdict::Ask,
        "not covered"
    );
    assert_eq!(verdict("github", "merge_pull_request"), Verdict::Deny);
    assert_eq!(verdict("sentry", "get_issue"), Verdict::Deny, "every tool");
    assert_eq!(
        verdict("linear", "list_issues"),
        Verdict::Allow,
        "every tool"
    );
    assert_eq!(
        verdict("linear", "delete_issue"),
        Verdict::Ask,
        "a policy caps it"
    );
    assert_eq!(verdict("jira", "get_issue"), Verdict::Ask, "another server");
    assert!(rules.never_tool("sentry", "anything"));
    assert!(!rules.never_tool("github", "create_issue"));
    let keep = |server: &str, tool: &str| {
        rules.cant_keep(&Grant::Mcp {
            server: server.into(),
            tool: tool.into(),
            mode: Mode::Always,
        })
    };
    assert_eq!(
        keep("github", "merge_pull_request").as_deref(),
        Some("a rule says never for github.merge_pull_request")
    );
    assert_eq!(
        keep("linear", "delete_issue").as_deref(),
        Some("a factory policy asks each time for linear.delete_issue")
    );
    assert_eq!(keep("github", "create_issue"), None);
}

#[test]
fn capabilities_and_deciders_read_back_as_written_and_nothing_else_reads() {
    let alone = [
        Capability::Command,
        Capability::Mcp,
        Capability::Projects,
        Capability::Bots,
    ];
    let capabilities = alone
        .into_iter()
        .chain(FileOp::ALL.iter().map(|op| Capability::Files(*op)))
        .chain(BoardAction::ALL.iter().map(|a| Capability::Board(*a)));
    for c in capabilities {
        assert_eq!(Capability::parse(c.as_str()), Some(c));
    }
    let deciders = [DecidedBy::You]
        .into_iter()
        .chain(RuleSource::ALL.iter().map(|s| DecidedBy::Rule(*s)));
    for d in deciders {
        assert_eq!(DecidedBy::parse(d.as_str()), Some(d));
    }
    for not in [
        "",
        "files",
        "files.",
        "files.run",
        "Command",
        "commands",
        "board",
        "board.",
        "board.move",
        "board.edit",
        "board.Comment",
        "files.comment",
        "board.read",
    ] {
        assert_eq!(Capability::parse(not), None, "{not}");
    }
    for not in ["", "You", "me", "policy"] {
        assert_eq!(DecidedBy::parse(not), None, "{not}");
    }
    serde_json::from_str::<Capability>(r#""files.chmod""#).expect_err("refused");
    serde_json::from_str::<DecidedBy>(r#""someone""#).expect_err("refused");
}

pub(super) fn rule(text: &str, mode: Mode) -> CommandRule {
    CommandRule::parse(text, mode, RuleSource::Bot).unwrap()
}

/// Decide through the path forged uses: a rule set with only these
/// command rules.
pub(super) fn decide_line(cmd: &str, rules: &[CommandRule]) -> CommandDecision {
    let set = RuleSet {
        commands: rules.to_vec(),
        ..RuleSet::default()
    };
    set.decide_command(&parse(cmd).unwrap())
}

pub(super) fn decide(cmd: &str, rules: &[CommandRule]) -> Verdict {
    decide_line(cmd, rules).verdict
}

#[test]
fn never_always_wins() {
    let rules = [
        rule("git …", Mode::Always),
        CommandRule::parse("git push --force …", Mode::Never, RuleSource::FactoryPolicy).unwrap(),
        CommandRule::parse(
            "git push --force …",
            Mode::Always,
            RuleSource::PersonalGrant,
        )
        .unwrap(),
    ];
    assert_eq!(decide("git status", &rules), Verdict::Allow);
    let d = decide_line("git push --force origin main", &rules);
    assert_eq!(d.verdict, Verdict::Deny);
    assert_eq!(d.segments[0].rule.as_deref(), Some("git push --force …"));
    assert_eq!(d.segments[0].source, Some(RuleSource::FactoryPolicy));
}

#[test]
fn grants_add_up() {
    let rules = [
        rule("cargo test …", Mode::Ask),
        CommandRule::parse("cargo test …", Mode::Always, RuleSource::RunGrant).unwrap(),
    ];
    assert_eq!(decide("cargo test --test orders", &rules), Verdict::Allow);
}

pub(super) fn sourced(text: &str, mode: Mode, source: RuleSource) -> CommandRule {
    CommandRule::parse(text, mode, source).unwrap()
}

/// The team's rules add to it, but change nothing in a snapshot, and
/// move no ref on a workflow's branch.
#[test]
fn an_automated_run_reads_and_comments() {
    let decide = |workspace, line: &str| {
        let mut rules = RuleSet {
            commands: vec![
                sourced("git commit …", Mode::Always, RuleSource::Bot),
                sourced("cargo test …", Mode::Always, RuleSource::Bot),
            ],
            files: vec![FileRule {
                op: FileOp::Write,
                mode: Mode::Always,
                source: RuleSource::Bot,
            }],
            ..RuleSet::default()
        };
        rules.extend(RuleSet::automated(workspace));
        let line = parse(line).expect(line);
        rules.decide_command(&line).verdict
    };
    let (snapshot, branch) = (WorkspaceKind::Snapshot, WorkspaceKind::Branch);
    for (line, in_snapshot, on_branch) in [
        ("git log --oneline", Verdict::Allow, Verdict::Allow),
        ("cargo test --workspace", Verdict::Allow, Verdict::Allow),
        ("curl https://example.com", Verdict::Ask, Verdict::Ask),
        ("git commit -m x", Verdict::Deny, Verdict::Deny),
        ("git push origin main", Verdict::Deny, Verdict::Deny),
        ("git branch -D main", Verdict::Deny, Verdict::Deny),
        ("git status", Verdict::Allow, Verdict::Allow),
    ] {
        assert_eq!(decide(snapshot, line), in_snapshot, "{line} in a snapshot");
        assert_eq!(decide(branch, line), on_branch, "{line} on a branch");
    }
    let rules = RuleSet::automated(snapshot);
    for (action, verdict) in [
        (Action::File(FileOp::Read), Verdict::Allow),
        (Action::File(FileOp::Write), Verdict::Deny),
        (Action::File(FileOp::Delete), Verdict::Deny),
        (Action::Board(BoardAction::Comment), Verdict::Allow),
        (Action::Board(BoardAction::CreateCard), Verdict::Ask),
    ] {
        assert_eq!(rules.decide(action).verdict, verdict, "{action}");
    }
    assert_eq!(rules.hooks(), Hooks::Off);
    assert_eq!(rules.decide_tool("docs", "search").verdict, Verdict::Ask);
    let on_branch = RuleSet::automated(branch).decide(Action::File(FileOp::Write));
    assert_eq!(on_branch.verdict, Verdict::Ask);
    // On a workflow's branch forged commits, and says so (ADR 14).
    let commit = parse("git commit -m x").unwrap();
    let mut rules = RuleSet::automated(branch);
    rules.extend(RuleSet {
        commands: vec![sourced("git commit …", Mode::Always, RuleSource::Bot)],
        ..RuleSet::default()
    });
    let refused = rules.decide_command(&commit);
    assert_eq!(refused.verdict, Verdict::Deny);
    let by = refused.segments[0].source;
    assert_eq!(by, Some(RuleSource::WorkflowBranch));
}

#[test]
fn combine_modes() {
    use RuleSource::{Bot, FactoryPolicy, PersonalGrant, RunGrant};
    assert_eq!(combine(&[]), (Verdict::Ask, None));
    assert_eq!(
        combine(&[(Mode::Ask, Bot), (Mode::Always, RunGrant)]),
        (Verdict::Allow, Some(1))
    );
    assert_eq!(
        combine(&[(Mode::Always, PersonalGrant), (Mode::Never, Bot)]),
        (Verdict::Deny, Some(1))
    );
    // A policy's `always` allows nothing: policies only cap.
    assert_eq!(
        combine(&[(Mode::Always, FactoryPolicy)]),
        (Verdict::Ask, Some(0))
    );
}

#[test]
fn a_policy_ask_caps_every_allow() {
    for allow in [
        RuleSource::Bot,
        RuleSource::PersonalGrant,
        RuleSource::RunGrant,
    ] {
        let rules = [
            sourced("curl …", Mode::Always, allow),
            sourced("curl …", Mode::Ask, RuleSource::FactoryPolicy),
        ];
        let d = decide_line("curl https://example.com", &rules);
        assert_eq!(d.verdict, Verdict::Ask, "{allow:?}");
        assert_eq!(d.segments[0].rule.as_deref(), Some("curl …"));
    }
}

#[test]
fn hooks_run_only_when_always() {
    for (mode, hooks) in [
        (Mode::Always, Hooks::Run),
        (Mode::Ask, Hooks::Off),
        (Mode::Never, Hooks::Off),
    ] {
        let rules = RuleSet {
            hooks: vec![(mode, RuleSource::Bot)],
            ..RuleSet::default()
        };
        assert_eq!(rules.hooks(), hooks, "{mode:?}");
    }
    assert_eq!(RuleSet::default().hooks(), Hooks::Off, "off when not set");
}

#[test]
fn a_policy_ask_is_a_cap_no_grant_lifts() {
    let rules = RuleSet {
        commands: vec![
            sourced("curl …", Mode::Ask, RuleSource::FactoryPolicy),
            sourced("wget …", Mode::Ask, RuleSource::Bot),
        ],
        files: vec![FileRule {
            op: FileOp::Delete,
            mode: Mode::Ask,
            source: RuleSource::FactoryPolicy,
        }],
        ..RuleSet::default()
    };
    assert!(rules.capped_command(&argv("curl https://x")));
    assert!(
        !rules.capped_command(&argv("wget https://x")),
        "a team ask isn't a cap"
    );
    assert!(rules.capped(Action::File(FileOp::Delete)));
    assert!(!rules.capped(Action::File(FileOp::Write)));
}

#[test]
fn a_never_from_any_source_beats_every_allow() {
    let sources = [
        RuleSource::FactoryPolicy,
        RuleSource::Bot,
        RuleSource::PersonalGrant,
        RuleSource::RunGrant,
    ];
    for never in sources {
        for allow in [
            RuleSource::Bot,
            RuleSource::PersonalGrant,
            RuleSource::RunGrant,
        ] {
            let rules = [
                sourced("rm …", Mode::Always, allow),
                sourced("rm -rf …", Mode::Never, never),
            ];
            assert_eq!(
                decide("rm -rf target", &rules),
                Verdict::Deny,
                "{never:?} {allow:?}"
            );
            assert_eq!(decide("rm target", &rules), Verdict::Allow);
        }
    }
}

pub(super) fn argv(line: &str) -> Vec<String> {
    parse(line).unwrap().segments.remove(0).words
}

#[test]
fn file_rules_combine_the_same_way() {
    let rules = RuleSet {
        commands: Vec::new(),
        files: vec![
            FileRule {
                op: FileOp::Write,
                mode: Mode::Ask,
                source: RuleSource::Bot,
            },
            FileRule {
                op: FileOp::Write,
                mode: Mode::Always,
                source: RuleSource::PersonalGrant,
            },
            FileRule {
                op: FileOp::Delete,
                mode: Mode::Always,
                source: RuleSource::Bot,
            },
            FileRule {
                op: FileOp::Delete,
                mode: Mode::Ask,
                source: RuleSource::FactoryPolicy,
            },
            FileRule {
                op: FileOp::Read,
                mode: Mode::Always,
                source: RuleSource::Bot,
            },
            FileRule {
                op: FileOp::Read,
                mode: Mode::Never,
                source: RuleSource::RunGrant,
            },
        ],
        ..RuleSet::default()
    };
    assert_eq!(
        rules.decide(Action::File(FileOp::Write)),
        ActionDecision {
            verdict: Verdict::Allow,
            source: Some(RuleSource::PersonalGrant)
        }
    );
    assert_eq!(
        rules.decide(Action::File(FileOp::Delete)).verdict,
        Verdict::Ask
    );
    assert_eq!(
        rules.decide(Action::File(FileOp::Read)).verdict,
        Verdict::Deny
    );
    assert!(rules.never(Action::File(FileOp::Read)) && !rules.never(Action::File(FileOp::Write)));
    assert_eq!(
        RuleSet::default()
            .decide(Action::File(FileOp::Read))
            .verdict,
        Verdict::Ask
    );
}

fn board(rules: &[(BoardAction, Mode, RuleSource)]) -> RuleSet {
    RuleSet {
        board: rules
            .iter()
            .map(|&(action, mode, source)| BoardRule {
                action,
                mode,
                source,
            })
            .collect(),
        ..RuleSet::default()
    }
}

/// A brief, a glossary term or a decision is proposed only by a rule of
/// its own (ADR 19, ADR 24): no rule, a policy's `ask` alone, or a rule
/// for another board action, is never; its own `ask` or `always` offers
/// the tool (the proposal is itself the ask); a `never` from anywhere
/// beats it.
#[test]
fn knowledge_needs_a_rule_of_its_own() {
    use BoardAction::{
        CreateCard, EditCard, MoveCard, ProposeAdr, ProposeBrief, ProposeGlossaryTerm, ReadyCard,
    };
    let knowledge = [ProposeBrief, ProposeGlossaryTerm, ProposeAdr];
    for kind in knowledge {
        let proposed = Action::Board(kind);
        assert_eq!(RuleSet::default().decide(proposed).verdict, Verdict::Deny);
        let others = [
            CreateCard,
            ReadyCard,
            MoveCard,
            EditCard,
            BoardAction::Comment,
        ]
        .into_iter()
        .chain(knowledge.into_iter().filter(|&k| k != kind));
        for other in others {
            let rules = board(&[(other, Mode::Always, RuleSource::Bot)]);
            let verdict = rules.decide(proposed).verdict;
            assert_eq!(verdict, Verdict::Deny, "{kind:?} by {other:?}");
        }
        let capped = board(&[(kind, Mode::Ask, RuleSource::FactoryPolicy)]);
        assert_eq!(capped.decide(proposed).verdict, Verdict::Deny, "{kind:?}");
        let asks = board(&[(kind, Mode::Ask, RuleSource::Bot)]);
        assert_eq!(asks.decide(proposed).verdict, Verdict::Ask, "{kind:?}");
        let always = board(&[(kind, Mode::Always, RuleSource::Bot)]);
        assert_eq!(always.decide(proposed).verdict, Verdict::Allow, "{kind:?}");
        for &never in RuleSource::ALL {
            let rules = board(&[
                (kind, Mode::Always, RuleSource::Bot),
                (kind, Mode::Never, never),
            ]);
            let verdict = rules.decide(proposed).verdict;
            assert_eq!(verdict, Verdict::Deny, "{kind:?} {never:?}");
        }
    }
}

/// Only a bot's own `bot.toml` lets it propose projects (ADR 50) and bots
/// (ADR 51): no rule is never, every rule there is for the board doesn't
/// reach it, and no grant or policy can be written that does.
#[test]
fn projects_and_bots_are_proposed_only_by_the_bots_own_rule() {
    let proposes = |rules: &RuleSet| (rules.projects, rules.bots);
    let neither = (ProjectsRule::Never, BotsRule::Never);
    assert_eq!(proposes(&RuleSet::default()), neither);
    for &action in BoardAction::ALL {
        let rules = board(&[(action, Mode::Always, RuleSource::Bot)]);
        assert_eq!(proposes(&rules), neither, "{action}");
        let grant = Grant::Board {
            action,
            mode: Mode::Always,
        };
        for source in [RuleSource::PersonalGrant, RuleSource::RunGrant] {
            let granted = grant.to_rules(source).expect("a grant");
            assert_eq!(proposes(&granted), neither, "{action}");
        }
    }
    for kept in [
        r#"{"kind":"bots","mode":"ask"}"#,
        r#"{"kind":"bots","mode":"always"}"#,
        r#"{"kind":"board","action":"bots","mode":"always"}"#,
        r#"{"kind":"projects","mode":"ask"}"#,
        r#"{"kind":"projects","mode":"always"}"#,
        r#"{"kind":"board","action":"projects","mode":"always"}"#,
    ] {
        serde_json::from_str::<Grant>(kept).expect_err(kept);
    }
    for policy in [
        "projects = \"ask\"",
        "board = { projects = \"ask\" }",
        "board = { bots = \"ask\" }",
        // A policy's `bots` is the bots it's for.
        "bots = \"ask\"",
    ] {
        toml::from_str::<crate::config::PolicyToml>(policy).expect_err(policy);
    }
    let mut both = RuleSet {
        projects: ProjectsRule::Ask,
        bots: BotsRule::Ask,
        ..RuleSet::default()
    };
    both.extend(RuleSet::default());
    let kept = (ProjectsRule::Ask, BotsRule::Ask);
    assert_eq!(proposes(&both), kept, "what's added takes none");
}

/// A card in Ready starts work: no rule is never, not ask; a rule for
/// another action doesn't reach it; its own rule decides it as any
/// other, and a `never` from anywhere beats it (ADR 15).
#[test]
fn a_card_in_ready_needs_a_rule_of_its_own() {
    use BoardAction::{CreateCard, EditCard, MoveCard, ReadyCard};
    let none = RuleSet::default().decide(Action::Board(ReadyCard));
    assert_eq!((none.verdict, none.source), (Verdict::Deny, None));
    // A policy that asks caps a rule; alone it opens nothing.
    let capped = board(&[(ReadyCard, Mode::Ask, RuleSource::FactoryPolicy)]);
    assert_eq!(
        capped.decide(Action::Board(ReadyCard)).verdict,
        Verdict::Deny
    );
    let both = board(&[
        (ReadyCard, Mode::Always, RuleSource::Bot),
        (ReadyCard, Mode::Ask, RuleSource::FactoryPolicy),
    ]);
    assert_eq!(both.decide(Action::Board(ReadyCard)).verdict, Verdict::Ask);
    for granted in [RuleSource::PersonalGrant, RuleSource::RunGrant] {
        let rules = board(&[(ReadyCard, Mode::Always, granted)]);
        assert_eq!(
            rules.decide(Action::Board(ReadyCard)).verdict,
            Verdict::Allow
        );
    }
    for other in [CreateCard, MoveCard, EditCard] {
        let rules = board(&[(other, Mode::Always, RuleSource::Bot)]);
        let verdict = rules.decide(Action::Board(ReadyCard)).verdict;
        assert_eq!(verdict, Verdict::Deny, "by {other:?}");
    }
    let asks = board(&[(ReadyCard, Mode::Ask, RuleSource::Bot)]);
    assert_eq!(asks.decide(Action::Board(ReadyCard)).verdict, Verdict::Ask);
    let always = board(&[(ReadyCard, Mode::Always, RuleSource::Bot)]);
    assert_eq!(
        always.decide(Action::Board(ReadyCard)).verdict,
        Verdict::Allow
    );
    for &never in RuleSource::ALL {
        let rules = board(&[
            (ReadyCard, Mode::Always, RuleSource::Bot),
            (ReadyCard, Mode::Never, never),
        ]);
        assert_eq!(
            rules.decide(Action::Board(ReadyCard)).verdict,
            Verdict::Deny
        );
    }
}

/// Moving and editing cards are asked about with no rule, each by a rule
/// of its own: one for starting work allows neither, nor does one for the
/// other.
#[test]
fn moving_and_editing_a_card_each_have_their_own_rule() {
    use BoardAction::{EditCard, MoveCard, ReadyCard};
    for (action, others) in [
        (MoveCard, [EditCard, ReadyCard]),
        (EditCard, [MoveCard, ReadyCard]),
    ] {
        let decide = |rules: &RuleSet| rules.decide(Action::Board(action)).verdict;
        assert_eq!(decide(&RuleSet::default()), Verdict::Ask, "{action:?}");
        for other in others {
            let rules = board(&[(other, Mode::Always, RuleSource::Bot)]);
            assert_eq!(decide(&rules), Verdict::Ask, "{action:?} by {other:?}");
        }
        let always = board(&[(action, Mode::Always, RuleSource::Bot)]);
        assert_eq!(decide(&always), Verdict::Allow, "{action:?}");
        for &never in RuleSource::ALL {
            let rules = board(&[
                (action, Mode::Always, RuleSource::Bot),
                (action, Mode::Never, never),
            ]);
            assert_eq!(decide(&rules), Verdict::Deny, "{action:?} {never:?}");
        }
    }
}

/// What a run nobody typed for may do is read and comment: it's given no
/// rule to move, edit or start a card (spec §9.1).
#[test]
fn an_automated_run_is_given_no_rule_to_change_a_card() {
    use BoardAction::{EditCard, MoveCard, ReadyCard};
    for workspace in [
        WorkspaceKind::None,
        WorkspaceKind::Checkout,
        WorkspaceKind::Branch,
        WorkspaceKind::Snapshot,
    ] {
        let rules = RuleSet::automated(workspace);
        let verdicts =
            [MoveCard, EditCard, ReadyCard].map(|a| rules.decide(Action::Board(a)).verdict);
        assert_eq!(
            verdicts,
            [Verdict::Ask, Verdict::Ask, Verdict::Deny],
            "{workspace:?}"
        );
    }
}

#[test]
fn board_rules_combine_the_same_way_each_action_on_its_own() {
    use BoardAction::{Comment, CreateCard};
    let allows = [
        RuleSource::Bot,
        RuleSource::PersonalGrant,
        RuleSource::RunGrant,
    ];
    for allow in allows {
        let open = board(&[(CreateCard, Mode::Always, allow)]);
        assert_eq!(
            open.decide(Action::Board(CreateCard)).verdict,
            Verdict::Allow
        );
        assert_eq!(
            open.decide(Action::Board(Comment)).verdict,
            Verdict::Ask,
            "an allow for one action allows no other"
        );
        // A `never` from any source beats it.
        for never in RuleSource::ALL {
            let rules = board(&[
                (CreateCard, Mode::Always, allow),
                (CreateCard, Mode::Never, *never),
            ]);
            let d = rules.decide(Action::Board(CreateCard));
            assert_eq!(
                (d.verdict, d.source),
                (Verdict::Deny, Some(*never)),
                "{allow:?} {never:?}"
            );
            assert!(rules.never(Action::Board(CreateCard)));
        }
        // A policy's `ask` caps it, and no grant lifts the cap.
        let capped = board(&[
            (Comment, Mode::Always, allow),
            (Comment, Mode::Ask, RuleSource::FactoryPolicy),
        ]);
        assert_eq!(capped.decide(Action::Board(Comment)).verdict, Verdict::Ask);
        assert!(capped.capped(Action::Board(Comment)) && !capped.capped(Action::Board(CreateCard)));
    }
    // A policy's `always` allows nothing, and a team `ask` is no cap.
    let policy = board(&[(Comment, Mode::Always, RuleSource::FactoryPolicy)]);
    assert_eq!(policy.decide(Action::Board(Comment)).verdict, Verdict::Ask);
    let team = board(&[(Comment, Mode::Ask, RuleSource::Bot)]);
    assert!(!team.capped(Action::Board(Comment)));
    assert_eq!(
        RuleSet::default().decide(Action::Board(CreateCard)).verdict,
        Verdict::Ask,
        "anything not covered is asked about"
    );
    assert!(!RuleSet::default().never(Action::Board(Comment)));
}

#[test]
fn extending_a_rule_set_keeps_its_board_rules() {
    let mut rules = board(&[(BoardAction::Comment, Mode::Always, RuleSource::Bot)]);
    rules.extend(board(&[(
        BoardAction::Comment,
        Mode::Never,
        RuleSource::FactoryPolicy,
    )]));
    assert_eq!(
        rules.decide(Action::Board(BoardAction::Comment)).verdict,
        Verdict::Deny,
        "a policy's `never` added later still wins"
    );
}
