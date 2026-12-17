//! Answering a change a bot proposed to one of its skills (spec §5.2):
//! accepting writes the proposed text as the skill's `SKILL.md`, only while
//! the file is still the one the change was made to, and rejecting changes
//! nothing. Before you answer, you may replace the text with your own
//! ([`edit`]), checked as the bot's was. The text is checked again when
//! it's written: no secret the run's project knows now, and front matter
//! that names the skill. Skills aren't guarded files: what Forge writes is
//! left uncommitted for you to commit, like any change to the factory's
//! Git repo.

use super::super::factory_edit::{self, Answering};
use super::super::{Failure, admitting, grant_scope, host};
use super::{find, info, redactor_for};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::inside;
use crate::rpc::wire;
use crate::tools::skills::{check_text, sha256};
use forge_core::Slug;
use forge_core::approval::{ApprovalStatus, Ask, GrantScope, Resolution, SkillChangeAsk, YesNo};
use forge_core::config::MAX_SKILL;
use forge_core::redact::Redactor;
use forge_core::text::{Lines, marked};
use forge_proto::{
    ApprovalInfo, ApprovalResolveParams, DiffKind, DiffLine, ProposalEditParams, ProposalText, code,
};
use forge_store::approvals::Approval;
use forge_store::proposals::{self, Proposal};
use similar::{ChangeTag, TextDiff};
use std::sync::Arc;
use std::time::Duration;

/// The most diff lines a skill change shows; the rest are counted.
const SHOWN_LINES: usize = 300;
/// Unchanged lines shown around each change.
const AROUND: usize = 3;
/// The longest a diff looks for the shortest way from one text to another.
const DIFF_TIME: Duration = Duration::from_millis(500);

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &SkillChangeAsk,
    p: &ApprovalResolveParams,
) -> Result<ApprovalInfo, Failure> {
    let id = approval.id;
    if p.command.is_some() {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            "a skill change has no command; change its text with `proposal.edit`",
        ));
    }
    let answer = match grant_scope(p.answer) {
        GrantScope::Once => YesNo::Yes,
        GrantScope::Deny => YesNo::No,
        GrantScope::Run | GrantScope::Mac | GrantScope::Team => {
            return Err(Failure::new(
                code::CONFLICT,
                "a proposal is answered `once` (accept it) or `deny` (reject it)",
            ));
        }
    };
    let (_, run) = find(host, wire(id)).await?;
    let secrets = redactor_for(daemon, run.as_ref()).await;
    let resolution = Resolution::yes_no(answer);
    if answer == YesNo::No {
        let answered = factory_edit::answer(daemon, host, id, resolution).await?;
        return Ok(info(&answered, None, &secrets));
    }
    let proposal = stored(host, id).await?;
    let skill = slug(ask)?;
    // Read under the lock: the text as you last edited it.
    let text = async {
        let now = stored(host, id).await?;
        check_text(&skill, &now.content, &secrets).map_err(|why| {
            Failure::new(
                code::CONFLICT,
                format!("the change can't be written: {why}"),
            )
        })?;
        Ok(now.content)
    };
    let answering = Answering { id, resolution };
    // The skill's own file, whatever the row says.
    factory_edit::rewrite_skill(daemon, host, &skill, &proposal.base_sha256, text, answering)
        .await?;
    // No run waits on it: the answer names none, so nothing follows one.
    let (answered, _) = find(host, wire(id)).await?;
    Ok(info(&answered, None, &secrets))
}

/// `proposal.get`: the text a skill change would write, to edit it.
pub async fn text(
    daemon: &Daemon,
    p: forge_proto::ApprovalParams,
) -> Result<ProposalText, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (approval, run) = find(&host, p.id).await?;
    let Ask::SkillChange(ask) = &approval.ask else {
        return Err(not_a_skill_change(p.id));
    };
    let proposal = stored(&host, approval.id).await?;
    let secrets = redactor_for(daemon, run.as_ref()).await;
    Ok(ProposalText {
        id: p.id,
        file: ask.file(),
        content: secrets.redact(&proposal.content).into_owned(),
    })
}

/// `proposal.edit`: replace the text a skill change would write with
/// yours, checked as the bot's was; it still waits for your answer.
pub async fn edit(daemon: &Arc<Daemon>, p: ProposalEditParams) -> Result<ApprovalInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let (approval, run) = find(&host, p.id).await?;
    let Ask::SkillChange(ask) = &approval.ask else {
        return Err(not_a_skill_change(p.id));
    };
    if approval.status != ApprovalStatus::Pending {
        return Err(Failure::new(
            code::CONFLICT,
            format!("approval {} is already {}", p.id, approval.status),
        ));
    }
    let secrets = redactor_for(daemon, run.as_ref()).await;
    check_text(&slug(ask)?, &p.content, &secrets).map_err(|why| {
        Failure::new(
            code::INVALID_PARAMS,
            format!("the text can't be kept: {why}"),
        )
    })?;
    let (id, content) = (approval.id, p.content);
    factory_edit::while_pending(daemon, &host, id, move |tx| {
        proposals::set_content(tx, id, &content)
    })
    .await?;
    let (edited, run) = find(&host, p.id).await?;
    let mut shown = info(&edited, run.as_ref(), &secrets);
    describe(&host, &mut shown, &secrets).await;
    Ok(shown)
}

/// What a pending skill change would change in the file as it is now:
/// the diff, and whether the file changed since the change was made to it.
pub(super) async fn describe(host: &FactoryHost, shown: &mut ApprovalInfo, secrets: &Redactor) {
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
    let (root, rel, secrets) = (host.path.clone(), ask.file.clone(), secrets.clone());
    // File work and a diff of up to two 64 KB texts: off the async threads.
    let described = tokio::task::spawn_blocking(move || {
        let now = inside::read(&root, &rel, MAX_SKILL).ok();
        let stale = now.as_deref().map(sha256).as_deref() != Some(proposal.base_sha256.as_str());
        let old = secrets
            .redact(now.as_deref().unwrap_or_default())
            .into_owned();
        let new = secrets.redact(&proposal.content).into_owned();
        (stale, diff(&old, &new))
    })
    .await;
    if let Ok((stale, (lines, more))) = described {
        (ask.stale, ask.diff, ask.more) = (stale, lines, more);
    }
}

/// The lines that change from `old` to `new`, with [`AROUND`] unchanged
/// ones around each change and a `gap` for those left out; at most
/// [`SHOWN_LINES`], and the number of changed lines past them. What you
/// wouldn't see in a line is marked.
pub fn diff(old: &str, new: &str) -> (Vec<DiffLine>, u32) {
    // Past it, the diff is a correct one but maybe not the shortest.
    let changes = TextDiff::configure()
        .timeout(DIFF_TIME)
        .diff_lines(old, new);
    let mut shown = Vec::new();
    let (mut more, mut next_old) = (0u32, 0usize);
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    for group in changes.grouped_ops(AROUND) {
        let Some(first) = group.first() else { continue };
        let skipped = first.old_range().start.saturating_sub(next_old);
        if skipped > 0 && shown.len() < SHOWN_LINES {
            shown.push(gap(skipped));
        }
        for op in &group {
            for change in changes.iter_changes(op) {
                let (kind, line) = match change.tag() {
                    ChangeTag::Equal => (DiffKind::Kept, change.new_index()),
                    ChangeTag::Insert => (DiffKind::Added, change.new_index()),
                    ChangeTag::Delete => (DiffKind::Removed, change.old_index()),
                };
                if shown.len() >= SHOWN_LINES {
                    more += u32::from(kind != DiffKind::Kept);
                    continue;
                }
                let text = change.value().trim_end_matches(['\n', '\r']);
                shown.push(DiffLine {
                    kind,
                    line: count(line.unwrap_or_default() + 1),
                    text: marked(text, Lines::Many).into_owned(),
                });
            }
            next_old = op.old_range().end;
        }
    }
    let left = old.lines().count().saturating_sub(next_old);
    if left > 0 && !shown.is_empty() && shown.len() < SHOWN_LINES {
        shown.push(gap(left));
    }
    (shown, more)
}

fn gap(lines: usize) -> DiffLine {
    DiffLine {
        kind: DiffKind::Gap,
        line: u32::try_from(lines).unwrap_or(u32::MAX),
        text: String::new(),
    }
}

async fn stored(host: &FactoryHost, id: i64) -> Result<Proposal, Failure> {
    host.store
        .read(move |c| proposals::by_approval(c, id))
        .await?
        .ok_or_else(|| {
            Failure::new(
                code::INTERNAL,
                format!("approval {id} is a skill change with no proposal stored"),
            )
        })
}

fn slug(ask: &SkillChangeAsk) -> Result<Slug, Failure> {
    Slug::new(&ask.skill)
        .map_err(|e| Failure::new(code::INTERNAL, format!("the proposal's skill: {e}")))
}

fn not_a_skill_change(id: u64) -> Failure {
    Failure::new(
        code::CONFLICT,
        format!("approval {id} isn't a skill change; only a skill change's text can be edited"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(lines: &[DiffLine]) -> Vec<(DiffKind, u32, &str)> {
        lines
            .iter()
            .map(|l| (l.kind, l.line, l.text.as_str()))
            .collect()
    }

    #[test]
    fn a_diff_shows_the_changes_with_three_lines_around_and_gaps_for_the_rest() {
        use DiffKind::{Added, Gap, Kept, Removed};
        let old = (1..=20)
            .map(|n| format!("line {n}\n"))
            .collect::<Vec<_>>()
            .concat();
        let new = old.replace("line 10\n", "line ten\nline 10b\n");
        let (shown, more) = diff(&old, &new);
        assert_eq!(
            kinds(&shown),
            [
                (Gap, 6, ""),
                (Kept, 7, "line 7"),
                (Kept, 8, "line 8"),
                (Kept, 9, "line 9"),
                (Removed, 10, "line 10"),
                (Added, 10, "line ten"),
                (Added, 11, "line 10b"),
                (Kept, 12, "line 11"),
                (Kept, 13, "line 12"),
                (Kept, 14, "line 13"),
                (Gap, 7, ""),
            ]
        );
        assert_eq!(more, 0);
        let (all_new, _) = diff("", "a\nb\n");
        assert_eq!(kinds(&all_new), [(Added, 1, "a"), (Added, 2, "b")]);
        assert_eq!(diff("same\n", "same\n"), (Vec::new(), 0));
    }

    #[test]
    fn a_diff_shows_what_its_lines_hide() {
        let (shown, _) = diff("a\u{202e}b\n", "\tkept\u{1b}[8mhidden\r\n");
        assert_eq!(
            kinds(&shown),
            [
                (DiffKind::Removed, 1, "a⟨U+202E⟩b"),
                (DiffKind::Added, 1, "\tkept␛[8mhidden"),
            ]
        );
    }

    #[test]
    fn a_long_diff_is_cut_and_says_how_many_changes_it_left_out() {
        let new = (0..SHOWN_LINES + 40)
            .map(|n| format!("{n}\n"))
            .collect::<Vec<_>>()
            .concat();
        let (shown, more) = diff("", &new);
        assert_eq!(shown.len(), SHOWN_LINES);
        assert_eq!(more, 40);
    }
}
