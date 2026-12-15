//! Answering a trust ask (spec §8.6): `once` applies the change to a
//! factory file, `deny` keeps the version in force and the change isn't
//! asked about again.

use super::super::Failure;
use super::info;
use crate::asks::Resolution;
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_notice};
use crate::redaction;
use crate::trust::state_of;
use forge_core::approval::ApprovalStatus;
use forge_core::config::{Found, read_guarded};
use forge_proto::{ApprovalInfo, ApprovalResolveParams, GrantScope, TrustAsk, code};
use forge_store::StoreError;
use forge_store::approvals::{self, Approval};
use forge_store::factory_files::{self, Version};
use std::sync::Arc;

pub(super) async fn resolve(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    p: &ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    let apply = match p.answer {
        GrantScope::Once => true,
        GrantScope::Deny => false,
        _ => {
            return Err(Failure::new(
                code::CONFLICT,
                "a trust ask is answered `once` (apply the change) or `deny` (keep the \
                 version in force)",
            ));
        }
    };
    if p.command.is_some() {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            "a trust ask has no command to edit",
        ));
    }
    let ask: TrustAsk = serde_json::from_str(&approval.payload)
        .map_err(|e| Failure::new(code::INTERNAL, format!("the ask can't be read: {e}")))?;

    // Only the version you were shown is applied.
    let (root, rel) = (host.path.clone(), ask.path.clone());
    let found = tokio::task::spawn_blocking(move || read_guarded(&root, &rel))
        .await
        .map_err(|e| Failure::new(code::INTERNAL, e.to_string()))?;
    let state = state_of(found.as_ref());
    if state != ask.sha256 || matches!(found, Some(Found::TooBig(_))) {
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

    let stored = serde_json::to_string(&Resolution {
        answer: p.answer,
        command: None,
        rules: Vec::new(),
    })
    .map_err(|e| Failure::new(code::INTERNAL, e.to_string()))?;
    let status = if apply {
        ApprovalStatus::Approved
    } else {
        ApprovalStatus::Rejected
    };
    let text = answered(&ask, apply);
    let notice_id = daemon.ids.new_uuid().to_string();
    let channel = approval.channel.clone().unwrap_or_else(|| "all".into());
    let id = approval.id;
    let answered = host
        .write(daemon.now_ms(), move |tx| {
            let answered = approvals::resolve(tx, id, status, &stored, "you")?;
            match (apply, found) {
                (true, Some(Found::Bytes(content))) => {
                    let version = Version {
                        sha256: state,
                        content,
                    };
                    factory_files::trust(tx, &ask.path, &version, "you")?;
                }
                (true, None) => factory_files::forget(tx, &ask.path, "you")?,
                (true, Some(Found::TooBig(_))) => {
                    return Err(StoreError::Conflict("the file is too big".into()));
                }
                (false, _) => factory_files::refuse(tx, &ask.path, &state)?,
            }
            post_notice(tx, &notice_id, &channel, &text, None)?;
            Ok(answered)
        })
        .await?;
    if apply && let Err(issues) = host.reload(daemon).await {
        tracing::warn!(factory = %host.id, issues = issues.len(), "a trusted change doesn't load");
    }
    let secrets = redaction::redactor(daemon, None).await;
    Ok(info(&answered, None, &secrets))
}

/// The notice that records your answer.
fn answered(ask: &TrustAsk, apply: bool) -> String {
    let path = &ask.path;
    match (ask.change.as_str(), apply) {
        ("new", true) => format!("You trusted `{path}`; it applies now."),
        ("new", false) => format!("You left `{path}` out; it doesn't apply."),
        ("deleted", true) => format!("You accepted that `{path}` is gone; it no longer applies."),
        ("deleted", false) => {
            format!("You kept `{path}`: the version you trusted still applies.")
        }
        (_, true) => format!("You trusted the change to `{path}`; it applies now."),
        (_, false) => {
            format!("You kept the old `{path}`: the change doesn't apply.")
        }
    }
}
