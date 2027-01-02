use super::super::permission::CROSSES;
use super::*;
use forge_core::approval::{
    AfterDone, ApprovalKind, AskTarget, BriefAsk, BudgetAsk, DecisionAsk, DoneAsk, EditedFile,
    GateAsk, Keep, LastSaid, McpToolAsked, McpToolsAsk, MentionAsk, PermissionAsk, PlanAsk,
    ProjectChangeAsk, ProposalAsk, QuestionAsk, ReadCodeAsk, RunStartAsk, SkillChangeAsk, StaysAsk,
    TermAsk, TrustAsk, TrustChange,
};
use forge_core::budget::Exhausted;
use forge_core::secret::SecretName;
use forge_core::trust::DiskState;
use serde_json::Value;

/// Words that hide one of each: an escape that swallows what it
/// carries, a mark that turns letters around, and a line of their own.
const HIDING: &str = "a\u{1b}]0;rm -rf\u{7}b\u{202e}c\nd";
const ON_ONE_LINE: &str = "a␛]0;rm -rf␇b⟨U+202E⟩c␊d";
const WITH_ITS_LINES: &str = "a␛]0;rm -rf␇b⟨U+202E⟩c\nd";

/// Each thing a permission ask can be about, with [`HIDING`] in every
/// text it has.
fn hiding_targets() -> [AskTarget; 7] {
    let text = || HIDING.to_string();
    let texts = || vec![text()];
    [
        AskTarget::Command {
            line: text(),
            asking: texts(),
            cwd: text(),
            given: vec![vec![SecretName::new("KEY").expect("a name")]],
        },
        AskTarget::File {
            op: forge_core::run::FileOp::Write,
            path: text(),
            // [`Change::between`] marks what it would change.
            write: None,
        },
        AskTarget::Card {
            project: text(),
            title: text(),
            description: text(),
            labels: texts(),
            priority: None,
            ready: Some(forge_core::approval::ReadyAsk {
                assignee: text(),
                starts: text(),
            }),
        },
        AskTarget::Comment {
            card: 4,
            text: text(),
        },
        AskTarget::Tool {
            server: text(),
            tool: text(),
            arguments: text(),
        },
        AskTarget::Move(Box::new(forge_core::approval::MoveAsk {
            card: forge_core::approval::CardAsked {
                number: 4,
                version: 1,
                project: text(),
                title: text(),
                description: text(),
                labels: texts(),
                priority: forge_core::board::Priority::Normal,
                assignee: None,
                tainted: false,
            },
            from: forge_core::board::Column::Backlog.into(),
            to: forge_core::board::Column::Ready.into(),
            into: None,
            starts: vec![forge_core::approval::StartAsk {
                card: 5,
                title: text(),
                bot: forge_core::Slug::new("qa").expect("an id"),
                starts: text(),
                after: Vec::new(),
            }],
            sets_off: vec![forge_core::approval::SetsOff {
                routine: forge_core::Slug::new("draft").expect("an id"),
                starts: text(),
            }],
        })),
        AskTarget::Edit(Box::new(forge_core::approval::EditAsk {
            number: 4,
            version: 1,
            project: text(),
            title: text(),
            new_title: Some(text()),
            // As a file's change, above.
            description: None,
            labels: Some(forge_core::approval::Was {
                was: texts(),
                now: texts(),
            }),
            priority: None,
            assignee: None,
        })),
    ]
}

/// An ask of every kind and about every target, hiding something in
/// every text it has.
fn hiding_asks() -> Vec<Ask> {
    let text = || HIDING.to_string();
    let texts = || vec![text()];
    let mut asks = hiding_permissions();
    asks.extend([
        Ask::Budget(BudgetAsk {
            budget: Exhausted::ToolCalls,
            reached: text(),
            more: text(),
        }),
        Ask::Trust(TrustAsk {
            path: text(),
            change: TrustChange::Changed,
            sha256: DiskState::Deleted,
        }),
        Ask::Proposal(ProposalAsk {
            bot: text(),
            file: text(),
            rules: texts(),
            from_approval: 3,
        }),
        Ask::SkillChange(SkillChangeAsk {
            create: false,
            bot: text(),
            skill: text(),
            reason: text(),
            tainted: false,
            template: Some(text()),
        }),
        Ask::McpTools(McpToolsAsk {
            server: text(),
            reach: text(),
            settings: texts(),
            entry: text(),
            known: true,
            tools: vec![McpToolAsked {
                name: text(),
                hash: text(),
                description: text(),
                arguments: texts(),
                schema: text(),
                changed: false,
            }],
        }),
        Ask::Mention(MentionAsk {
            bot: text(),
            channel: text(),
            run: 1,
            text: text(),
            // Forge's own.
            message: Some("m1".into()),
            tainted: false,
        }),
        Ask::RunStart(RunStartAsk::new(HIDING, HIDING, HIDING, 1, HIDING, HIDING)),
        Ask::Gate(GateAsk {
            workflow: text(),
            run: 5,
            step: text(),
            attempt: 1,
            card: Some(4),
            // Git's, as forged reads it.
            commit: None,
        }),
        Ask::Brief(BriefAsk {
            bot: text(),
            name: text(),
            reason: text(),
            tainted: false,
        }),
        Ask::Term(TermAsk {
            bot: text(),
            term: text(),
            avoid: texts(),
            reason: text(),
            tainted: false,
        }),
        Ask::Decision(DecisionAsk {
            bot: text(),
            name: text(),
            reason: text(),
            tainted: false,
        }),
        Ask::Done(Box::new(hiding_done())),
        Ask::Question(QuestionAsk {
            about: text(),
            question: text(),
            choices: texts(),
            tainted: false,
        }),
    ]);
    asks.extend(hiding_projects().into_iter().chain(bot::hiding(HIDING)));
    asks.push(Ask::ReadCode(ReadCodeAsk {
        bot: forge_core::Slug::new("lead").expect("an id"),
        folder: HIDING.into(),
    }));
    asks
}

/// Asks for each of [`hiding_targets`], which a yes can keep or can't.
fn hiding_permissions() -> Vec<Ask> {
    let text = || HIDING.to_string();
    let keeps = [Keep::Rules(vec![text()]), Keep::OnlyOnce(text())];
    hiding_targets()
        .into_iter()
        .zip(keeps.into_iter().cycle())
        .map(|(target, keep)| {
            Ask::Permission(PermissionAsk {
                tool: text(),
                target,
                reason: Some(text()),
                keep,
            })
        })
        .collect()
}

fn hiding_projects() -> [Ask; 2] {
    let change = ProjectChangeAsk {
        by: HIDING.into(),
        project: forge_core::Slug::new("shop").expect("a name"),
        // A diff, whose lines `forge_core::diff` marks.
        instructions: None,
        bots: None,
        tainted: false,
    };
    [
        Ask::Plan(Box::new(hiding_plan())),
        Ask::ProjectChange(Box::new(change)),
    ]
}

/// A plan with a card, hiding something in every text it has.
fn hiding_plan() -> PlanAsk {
    use forge_core::approval::plan::{Pace, PlanCard, PlanFolder, PlanSetsOff, Then};
    let text = || HIDING.to_string();
    let slug = |name: &str| forge_core::Slug::new(name).expect("a name");
    PlanAsk {
        by: text(),
        project: slug("shop"),
        instructions: text(),
        new_bots: vec![bot::hiding_bot(HIDING)],
        bots: vec![slug("qa")],
        folder: Some(PlanFolder {
            name: slug("app"),
            path: text().into(),
        }),
        cards: vec![PlanCard {
            title: text(),
            text: text(),
            bot: slug("qa"),
            after: Vec::new(),
            then: Then::Starts,
            work: text(),
        }],
        sets_off: vec![PlanSetsOff {
            routine: slug("draft"),
            starts: text(),
            cards: vec![1],
        }],
        pace: Pace::SideBySide,
        tainted: false,
    }
}

/// Whether a card is done, hiding something in the same way.
fn hiding_done() -> DoneAsk {
    let text = || HIDING.to_string();
    DoneAsk {
        card: 4,
        version: 1,
        title: text(),
        workflow: Some(text()),
        said: Some(LastSaid {
            bot: text(),
            message: "m1".into(),
            at_ms: 0,
            text: text(),
        }),
        tainted: false,
        edited: vec![EditedFile {
            path: text(),
            lines: None,
            deleted: false,
        }],
        branch: Some(forge_core::approval::DoneBranch {
            name: text(),
            onto: text(),
            // Git's, as forged reads it.
            tip: "aaa".into(),
            by_pull_request: false,
            changed: None,
        }),
        agreed: None,
        missed: Some(forge_core::arrival::Missed::after(
            None,
            forge_core::arrival::Cause::Check {
                command: text(),
                ran_out_ms: None,
                printed: text(),
            },
            0,
        )),
        after: AfterDone {
            starts: vec![forge_core::approval::StartAsk {
                card: 5,
                title: text(),
                bot: forge_core::Slug::new("qa").expect("an id"),
                starts: text(),
                after: Vec::new(),
            }],
            stays: vec![StaysAsk {
                card: 6,
                why: text(),
            }],
            sets_off: vec![forge_core::approval::SetsOff {
                routine: forge_core::Slug::new("draft").expect("an id"),
                starts: text(),
            }],
            works_on: None,
        },
        changed: None,
    }
}

/// Every text in `value`, with the name of the field it's in.
fn texts<'a>(name: &'a str, value: &'a Value, found: &mut Vec<(&'a str, &'a str)>) {
    match value {
        Value::String(text) => found.push((name, text)),
        Value::Array(all) => all.iter().for_each(|v| texts(name, v, found)),
        Value::Object(fields) => fields.iter().for_each(|(name, v)| texts(name, v, found)),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// A card for a line a secret runs across says why it can't run,
/// whatever else its ask could keep or why it couldn't.
#[test]
fn a_crossing_lines_card_says_it_cant_run() {
    let secrets = Redactor::default().and_found(["s3cret word99".to_string()]);
    for keep in [
        Keep::Rules(vec!["./show.sh s3cret".into()]),
        Keep::OnlyOnce("the run read untrusted content".into()),
    ] {
        let ask = PermissionAsk {
            tool: "run_command".into(),
            target: AskTarget::Command {
                line: "./show.sh s3cret ; word99 x".into(),
                asking: vec!["./show.sh s3cret".into()],
                cwd: "/p".into(),
                given: Vec::new(),
            },
            reason: None,
            keep,
        };
        let card = permission_info(&ask, &secrets);
        assert_eq!(card.keep, forge_proto::Keep::OnlyOnce(CROSSES.into()));
    }
}

/// Whatever an ask is about, no text in it hides anything: only a
/// command and prose keep their lines, which clients set in or mark.
#[test]
fn every_text_of_every_ask_shows_what_it_hides() {
    const PROSE: [&str; 8] = [
        "line",
        "text",
        "instructions",
        "question",
        "content",
        "description",
        "schema",
        "printed",
    ];
    let asks = hiding_asks();
    let missing = ApprovalKind::ALL
        .iter()
        .filter(|kind| !asks.iter().any(|ask| ask.kind() == **kind));
    // Kinds the spec has that forged asks nothing of yet.
    let none_yet = ["interrupted", "reconnect", "escalation"];
    assert!(missing.map(|kind| kind.as_str()).eq(none_yet));
    for ask in asks {
        let shown = serde_json::to_value(ask_info(&ask, &Redactor::default())).expect("JSON");
        let mut found = Vec::new();
        texts("", &shown, &mut found);
        let hid = found.iter().filter(|(_, text)| text.contains("rm -rf"));
        assert!(hid.count() > 0, "{shown}");
        for (name, text) in found {
            let expected = if PROSE.contains(&name) {
                WITH_ITS_LINES
            } else {
                ON_ONE_LINE
            };
            if text.contains("rm -rf") {
                // A file's path: each name in it shown as a text.
                let text = text
                    .replace("templates/", "")
                    .replace("skills/", "")
                    .replace("/SKILL.md", "")
                    .replace("knowledge/briefs/", "")
                    .replace("knowledge/adr/NNNN-", "")
                    .replace(".md", "");
                for part in text.split('/') {
                    assert_eq!(part, expected, "{name} of {shown}");
                }
            }
        }
    }
}
