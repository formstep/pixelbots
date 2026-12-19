//! What a glossary term a bot proposed (ADR 24) would write: its row in
//! `knowledge/GLOSSARY.md` as the file is now, as a diff, and whether the
//! glossary can take it now. Answering it, and editing its meaning first,
//! are [`super::proposed`]'s: accepting writes the row into the glossary as
//! it is then, uncommitted, for you to commit.

use super::diff_lines;
use super::proposed::stored;
use crate::host::FactoryHost;
use crate::tools::knowledge::terms::applied;
use forge_core::approval::TermAsk;
use forge_core::diff::Change;
use forge_core::glossary::entry::Entry;
use forge_core::redact::Redactor;
use forge_core::text::Lines;
use forge_proto::ApprovalInfo;

/// The term as clients see it, every text in it shown as Forge shows
/// one; its diff is [`describe`]'s, which needs the glossary as it is.
pub(super) fn info(t: &TermAsk, secrets: &Redactor) -> forge_proto::TermAsk {
    let line = |text: &str| super::as_shown(text, Lines::One, secrets);
    forge_proto::TermAsk {
        bot: super::name_shown(&t.bot, secrets),
        term: line(&t.term),
        avoid: t.avoid.iter().map(|w| line(w)).collect(),
        file: super::name_shown(&t.file(), secrets),
        reason: line(&t.reason),
        tainted: t.tainted,
        diff: Vec::new(),
        more: 0,
        stale: false,
    }
}

/// What a pending term would write: the glossary's change, as it is now.
/// One it can't take now is stale, shown as its meaning alone.
pub(super) async fn describe(
    host: &FactoryHost,
    shown: &mut ApprovalInfo,
    asked: &TermAsk,
    secrets: &Redactor,
) {
    let forge_proto::Ask::Term(ask) = &mut shown.ask else {
        return;
    };
    if shown.status != forge_proto::ApprovalStatus::Pending {
        return;
    }
    let Ok(proposal) = stored(host, crate::rpc::stored(shown.id)).await else {
        return;
    };
    let (root, secrets, asked) = (host.path.clone(), secrets.clone(), asked.clone());
    let described = tokio::task::spawn_blocking(move || {
        let meaning = proposal.content;
        let entry = Entry::new(&asked.term, &meaning, &asked.avoid);
        match entry.and_then(|entry| applied(&root, &entry)) {
            Ok((now, written)) => (false, Change::between(&now, &written, &secrets)),
            Err(_) => (true, Change::between("", &meaning, &secrets)),
        }
    })
    .await;
    if let Ok((stale, change)) = described {
        (ask.stale, ask.diff, ask.more) = (stale, diff_lines(&change), change.more());
    }
}
