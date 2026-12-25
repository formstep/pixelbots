//! Answering a trust ask (spec §8.6): yes applies the change to a factory
//! file, no keeps the version in force and the change isn't asked about
//! again. The ask shows what the change is.

use super::super::Failure;
use super::{diff_lines, info, redactor_for};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_approval_notice};
use forge_core::approval::{Notice, Resolution, TrustAsk, TrustChange, YesNo};
use forge_core::config::{Found, read_guarded};
use forge_core::diff::Change;
use forge_core::redact::Redactor;
use forge_core::text::before_and_after;
use forge_core::trust::{DiskState, TrustSource, Version};
use forge_proto::{ApprovalInfo, code};
use forge_store::StoreError;
use forge_store::approvals::{self, Approval};
use forge_store::factory_files;
use std::sync::Arc;

/// Say what a pending ask's change is: the diff from the version in force
/// to the file as it is, if that's still the version asked about. Of a file
/// too big to be trusted there's none, and the ask says nothing changes.
pub(super) async fn describe(
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &TrustAsk,
    secrets: &Redactor,
) {
    let forge_proto::Ask::Trust(ask) = &mut shown.ask else {
        return;
    };
    if shown.status != forge_proto::ApprovalStatus::Pending {
        return;
    }
    let path = asked.path.clone();
    let Ok(known) = host.store.read(move |c| factory_files::get(c, &path)).await else {
        return;
    };
    let (root, asked, secrets) = (host.path.clone(), asked.clone(), secrets.clone());
    // File work and a diff: off the async threads.
    let described = tokio::task::spawn_blocking(move || {
        let found = read_guarded(&root, &asked.path);
        if DiskState::of(found.as_ref()) != asked.sha256 {
            return None;
        }
        let old = known.as_ref().and_then(|k| k.trusted.as_ref());
        let old = old.map(Version::content).unwrap_or_default();
        let new = match &found {
            Some(Found::Bytes(content)) => &**content,
            Some(Found::TooBig(_)) => return Some(Change::default()),
            None => &[],
        };
        let (old, new) = before_and_after(old, new);
        Some(Change::between(&old, &new, &secrets))
    })
    .await;
    match described {
        Ok(Some(change)) => (ask.diff, ask.more) = (diff_lines(&change), change.more()),
        Ok(None) | Err(_) => ask.stale = true,
    }
}

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &TrustAsk,
    yes: YesNo,
) -> Result<ApprovalInfo, Failure> {
    // Only the version you were shown is applied.
    let (root, rel) = (host.path.clone(), ask.path.clone());
    let found = tokio::task::spawn_blocking(move || read_guarded(&root, &rel))
        .await
        .map_err(|e| Failure::new(code::INTERNAL, e.to_string()))?;
    let state = DiskState::of(found.as_ref());
    let found = match found {
        Some(Found::Bytes(content)) if state == ask.sha256 => Some(content),
        None if state == ask.sha256 => None,
        _ => {
            // The check replaces this ask with one about the newest version.
            let _ = host.reload(daemon).await;
            return Err(Failure::new(
                code::CONFLICT,
                format!(
                    "`{}` changed again since you were asked; answer the new ask about it",
                    ask.path
                ),
            ));
        }
    };

    let resolution = Resolution::yes_no(yes);
    let text = answered(ask, yes);
    let notice_id = daemon.ids.new_uuid().to_string();
    let asked_in = approval.channel.clone();
    let channel = asked_in.unwrap_or_else(|| host.main_chat());
    let (id, path) = (approval.id, ask.path.clone());
    let answered = host
        .write(daemon.now_ms(), move |tx| {
            let answered = approvals::answer(tx, id, &resolution, "you")?;
            match (yes, found) {
                (YesNo::Yes, Some(content)) => {
                    factory_files::trust(tx, &path, &Version::new(content), TrustSource::You)?;
                }
                (YesNo::Yes, None) => factory_files::forget(tx, &path, TrustSource::You)?,
                (YesNo::No, _) => factory_files::refuse(tx, &path, &state)?,
            }
            let about = Notice::Answers { id };
            post_approval_notice(tx, &notice_id, &channel, &text, None, "factory", &about)?;
            Ok::<_, StoreError>(answered)
        })
        .await?;
    if yes == YesNo::Yes
        && let Err(issues) = host.reload(daemon).await
    {
        tracing::warn!(factory = %host.id, issues = issues.len(), "a trusted change doesn't load");
    }
    let secrets = redactor_for(daemon, None).await;
    Ok(info(&answered, None, &secrets))
}

/// The notice that records your answer.
fn answered(ask: &TrustAsk, yes: YesNo) -> String {
    let path = &ask.path;
    match (ask.change, yes) {
        (TrustChange::New, YesNo::Yes) => format!("You trusted `{path}`; it applies now."),
        (TrustChange::New, YesNo::No) => format!("You left `{path}` out; it doesn't apply."),
        (TrustChange::Deleted, YesNo::Yes) => {
            format!("You accepted that `{path}` is gone; it no longer applies.")
        }
        (TrustChange::Deleted, YesNo::No) => {
            format!("You kept `{path}`: the version you trusted still applies.")
        }
        (TrustChange::Changed, YesNo::Yes) => {
            format!("You trusted the change to `{path}`; it applies now.")
        }
        (TrustChange::Changed, YesNo::No) => {
            format!("You kept the old `{path}`: the change doesn't apply.")
        }
    }
}
