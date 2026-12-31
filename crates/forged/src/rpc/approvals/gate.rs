//! Answering a workflow's gate (ADR 17): `once` passes its step and the
//! run goes on, `deny` stops it there and the run pauses for you. Refused
//! unless the run still waits at that step.

use super::super::Failure;
use super::{info, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::workflows::gate;
use forge_core::approval::{GateAsk, Via, YesNo};
use forge_proto::ApprovalInfo;
use forge_store::approvals::Approval;
use std::sync::Arc;

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &GateAsk,
    (yes, via): (YesNo, Option<Via>),
) -> Result<ApprovalInfo, Failure> {
    let (approval, ask, ids) = (approval.clone(), ask.clone(), Arc::clone(&daemon.ids));
    let answered = host
        .write(daemon.now_ms(), move |tx| {
            gate::answer(tx, &*ids, &approval, &ask, (yes, via.as_ref()))
        })
        .await?;
    daemon.workflows.notify_one();
    let secrets = redactor_for(daemon, None).await;
    Ok(info(&answered, None, &secrets))
}
