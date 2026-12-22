//! What a brief a bot proposed (ADR 19) would write: its text, as lines
//! added to `knowledge/briefs/<name>.md`, and whether a file has that name
//! now. Answering it, and editing its text first, are
//! [`super::proposed`]'s: accepting makes the file only while no file has
//! its name, uncommitted, for you to commit.

use super::diff_lines;
use super::proposed::stored;
use crate::host::FactoryHost;
use crate::tools::briefs::{free, written};
use forge_core::Slug;
use forge_core::approval::{BriefAsk, brief_file};
use forge_core::diff::Change;
use forge_core::redact::Redactor;
use forge_proto::ApprovalInfo;

/// What a pending brief would write: its text, as lines added, and
/// whether a file has its name now (one with its text already is it,
/// written before its answer was).
pub(super) async fn describe(
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &BriefAsk,
    secrets: &Redactor,
) {
    let forge_proto::Ask::Brief(ask) = &mut shown.ask else {
        return;
    };
    if shown.status != forge_proto::ApprovalStatus::Pending {
        return;
    }
    let id = crate::rpc::stored(shown.id);
    let (Ok(proposal), Ok(name)) = (stored(host, id).await, Slug::new(&asked.name)) else {
        return;
    };
    let (root, secrets) = (host.path.clone(), secrets.clone());
    let described = tokio::task::spawn_blocking(move || {
        let file = brief_file(name.as_str());
        let taken = free(&root, &name).is_err() && !written(&root, &file, &proposal.content);
        (taken, Change::between("", &proposal.content, &secrets))
    })
    .await;
    if let Ok((taken, change)) = described {
        (ask.stale, ask.diff, ask.more) = (taken, diff_lines(&change), change.more());
    }
}
