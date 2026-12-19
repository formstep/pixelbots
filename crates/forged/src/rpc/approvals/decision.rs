//! What a decision record a bot proposed (ADR 24) would write: its text,
//! as lines added to `knowledge/adr/<number>-<name>.md` with the number it
//! would get now, and whether a decision has its name now. Answering it,
//! and editing its text first, are [`super::proposed`]'s: accepting makes
//! the file, numbered then, uncommitted, for you to commit.

use super::diff_lines;
use super::proposed::stored;
use crate::host::FactoryHost;
use crate::tools::briefs::written;
use crate::tools::knowledge::decisions::{named, next};
use forge_core::Slug;
use forge_core::approval::{DecisionAsk, decision_file, decisions};
use forge_core::diff::Change;
use forge_core::redact::Redactor;
use forge_core::text::Lines;
use forge_proto::ApprovalInfo;

/// The decision as clients see it, every text in it shown as Forge shows
/// one; its number and diff are [`describe`]'s.
pub(super) fn info(d: &DecisionAsk, secrets: &Redactor) -> forge_proto::DecisionAsk {
    forge_proto::DecisionAsk {
        bot: super::name_shown(&d.bot, secrets),
        name: super::name_shown(&d.name, secrets),
        file: super::name_shown(&d.file(), secrets),
        reason: super::as_shown(&d.reason, Lines::One, secrets),
        tainted: d.tainted,
        diff: Vec::new(),
        more: 0,
        stale: false,
    }
}

/// What a decision would write: the file it makes, by the number it would
/// get now or has; while it's pending, its text, as lines added, and
/// whether a decision has its name now (one with its text already is it,
/// written before its answer was).
pub(super) async fn describe(
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &DecisionAsk,
    secrets: &Redactor,
) {
    let forge_proto::Ask::Decision(ask) = &mut shown.ask else {
        return;
    };
    let pending = shown.status == forge_proto::ApprovalStatus::Pending;
    let id = crate::rpc::stored(shown.id);
    let (Ok(proposal), Ok(name)) = (stored(host, id).await, Slug::new(&asked.name)) else {
        return;
    };
    let (root, hidden) = (host.path.clone(), secrets.clone());
    let described = tokio::task::spawn_blocking(move || {
        let text = &proposal.content;
        let (file, taken) = match named(&root, &name) {
            Ok(Some(file)) => {
                let file = format!("{}/{file}", decisions());
                let taken = !written(&root, &file, text);
                (Some(file), taken)
            }
            Ok(None) if pending => (
                next(&root).ok().map(|n| decision_file(n, name.as_str())),
                false,
            ),
            Ok(None) => (None, false),
            Err(_) => (None, true),
        };
        (file, taken, Change::between("", text, &hidden))
    })
    .await;
    let Ok((file, taken, change)) = described else {
        return;
    };
    if let Some(file) = file {
        ask.file = super::name_shown(&file, secrets);
    }
    if pending {
        (ask.stale, ask.diff, ask.more) = (taken, diff_lines(&change), change.more());
    }
}
