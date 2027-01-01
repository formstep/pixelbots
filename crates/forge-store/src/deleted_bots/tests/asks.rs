//! Valid asks exercising deletion's owner, identity and factory-file checks.

use super::slug;
use forge_core::approval::{
    Ask, AskTarget, CardAsked, Keep, MoveAsk, PermissionAsk, ProjectChangeAsk, QuestionAsk,
    RunStartAsk, TrustAsk, TrustChange, Was,
};
use forge_core::board::{Column, Priority, Who};

pub(super) fn question() -> Ask {
    Ask::Question(QuestionAsk {
        about: "developer".into(),
        question: "developer?".into(),
        choices: vec![],
        tainted: false,
    })
}

pub(super) fn trust(path: &str) -> Ask {
    Ask::Trust(TrustAsk {
        path: path.into(),
        change: TrustChange::Deleted,
        sha256: forge_core::trust::DiskState::Deleted,
    })
}

/// Each former JSON fixture, now as a valid ask: requester, target bot,
/// referring bot, project membership, card owner and a factory file.
pub(super) fn about() -> [(&'static str, Ask); 6] {
    [
        ("developer", question()),
        (
            "lead",
            Ask::RunStart(RunStartAsk::new("developer", "qa", "all", 1, "m", "Work")),
        ),
        (
            "lead",
            Ask::RunStart(RunStartAsk::new("qa", "developer", "all", 1, "m", "Work")),
        ),
        (
            "lead",
            Ask::ProjectChange(Box::new(ProjectChangeAsk {
                by: "lead".into(),
                project: slug("shop"),
                instructions: None,
                bots: Some(Was {
                    was: vec![slug("qa")],
                    now: vec![slug("qa"), slug("developer")],
                }),
                tainted: false,
            })),
        ),
        (
            "lead",
            Ask::Permission(PermissionAsk {
                tool: "move_card".into(),
                target: AskTarget::Move(Box::new(MoveAsk {
                    card: CardAsked {
                        number: 1,
                        version: 1,
                        project: "shop".into(),
                        title: "Work".into(),
                        description: String::new(),
                        labels: vec![],
                        priority: Priority::Normal,
                        assignee: Some(Who::Bot(slug("developer"))),
                        tainted: false,
                    },
                    from: Column::Backlog.into(),
                    to: Column::Ready.into(),
                    into: None,
                    starts: vec![],
                    sets_off: vec![],
                })),
                reason: None,
                keep: Keep::Rules(vec!["board.ready_card".into()]),
            }),
        ),
        ("forge", trust("bots/developer/bot.toml")),
    ]
}
