//! What a change a bot proposed to one of its skills (spec §5.2) would
//! change in the skill's `SKILL.md` as it is now. Answering it, and editing
//! its text first, are [`super::proposed`]'s: accepting writes it only
//! while the file is still the one the change was made to.

use super::diff_lines;
use super::proposed::stored;
use crate::host::FactoryHost;
use crate::inside;
use crate::tools::skills::sha256;
use forge_core::approval::SkillChangeAsk;
use forge_core::config::MAX_SKILL;
use forge_core::diff::Change;
use forge_core::redact::Redactor;
use forge_proto::ApprovalInfo;

/// What a pending skill change would change in the file as it is now:
/// the diff, and whether the file changed since the change was made to it.
/// `asked` says which file: the one in `shown` is made out for reading.
pub(super) async fn describe(
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &SkillChangeAsk,
    secrets: &Redactor,
) {
    let forge_proto::Ask::SkillChange(ask) = &mut shown.ask else {
        return;
    };
    if shown.status != forge_proto::ApprovalStatus::Pending {
        return;
    }
    let id = crate::rpc::stored(shown.id);
    let Ok(proposal) = stored(host, id).await else {
        return;
    };
    let create = asked.create;
    let name = forge_core::Slug::new(&asked.skill);
    let (root, rel, secrets) = (host.path.clone(), asked.file(), secrets.clone());
    // File work and a diff of up to two 64 KB texts: off the async threads.
    let described = tokio::task::spawn_blocking(move || {
        if create {
            let free = name.is_ok_and(|id| {
                crate::tools::skills::creation::publication(&root, &id, &proposal.content).is_ok()
            });
            return (!free, Change::between("", &proposal.content, &secrets));
        }
        let now = inside::read(&root, &rel, MAX_SKILL).ok();
        let stale = now.as_deref().map(sha256).as_deref() != Some(proposal.base_sha256.as_str());
        let old = now.as_deref().unwrap_or_default();
        (stale, Change::between(old, &proposal.content, &secrets))
    })
    .await;
    if let Ok((stale, change)) = described {
        (ask.stale, ask.diff, ask.more) = (stale, diff_lines(&change), change.more());
    }
}
