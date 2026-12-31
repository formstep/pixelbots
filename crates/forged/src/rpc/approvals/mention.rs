//! Answering a mention (spec §6.2): `once` marks it seen and `deny`
//! dismisses it. Either only clears it from Waiting: no run starts or goes
//! on.

use super::super::Failure;
use super::{info, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use forge_core::approval::{Resolution, Via, YesNo};
use forge_proto::ApprovalInfo;
use forge_store::approvals::{self, Approval};
use std::sync::Arc;

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    (yes, via): (YesNo, Option<Via>),
) -> Result<ApprovalInfo, Failure> {
    let (id, resolution) = (approval.id, Resolution::yes_no(yes));
    let answered = host
        .write(daemon.now_ms(), move |tx| {
            approvals::answer_from(tx, id, &resolution, via.as_ref())
        })
        .await?;
    let secrets = redactor_for(daemon, None).await;
    Ok(info(&answered, None, &secrets))
}
