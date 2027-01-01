//! What an ask looks like to clients (spec §8.4, §16.2): every text in it
//! without secrets and with a mark for each character you wouldn't see, and
//! what the ask itself doesn't hold, as it is now.

use super::permission::{permission_info, rules_shown};
use super::{
    bot, brief, decision, done, mcp_tools, plan, question, read_code, redactor_for, request, skill,
    term, trust,
};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::rpc::{self, wire};
use forge_core::approval::{Ask, AskedWrite};
use forge_core::diff::{Change, DiffKind};
use forge_core::redact::Redactor;
use forge_core::text::{Lines, marked};
use forge_proto::ApprovalInfo;
use forge_store::approvals::Approval;
use forge_store::runs;

/// An approval as clients are sent it now, with what [`describe`] adds.
pub(super) async fn as_sent(
    (daemon, host): (&Daemon, &FactoryHost),
    a: &Approval,
    run: Option<&runs::Run>,
) -> ApprovalInfo {
    let secrets = redactor_for(daemon, run).await;
    described((daemon, host), a, run, &secrets).await
}

/// [`as_sent`], with a redactor that's there already.
pub(super) async fn described(
    (daemon, host): (&Daemon, &FactoryHost),
    a: &Approval,
    run: Option<&runs::Run>,
    secrets: &Redactor,
) -> ApprovalInfo {
    let mut shown = info(a, run, secrets);
    describe((daemon, host), &mut shown, &a.ask, secrets).await;
    shown
}

/// Say of an ask what the ask itself doesn't hold: what would start, and
/// what would change in a file as it is now.
async fn describe(
    (daemon, host): (&Daemon, &FactoryHost),
    shown: &mut ApprovalInfo,
    ask: &Ask,
    secrets: &Redactor,
) {
    match ask {
        // What you answered is as it was then.
        Ask::Done(d) if shown.status == forge_proto::ApprovalStatus::Pending => {
            done::describe(daemon, host, shown, d, secrets).await;
        }
        Ask::Plan(p) if shown.status == forge_proto::ApprovalStatus::Pending => {
            plan::describe(daemon, host, shown, secrets, plan::Waiting::Plan(p)).await;
        }
        Ask::ProjectChange(c) if shown.status == forge_proto::ApprovalStatus::Pending => {
            plan::describe(daemon, host, shown, secrets, plan::Waiting::Change(c)).await;
        }
        Ask::NewBot(b) if shown.status == forge_proto::ApprovalStatus::Pending => {
            bot::describe(daemon, host, shown, b, secrets);
        }
        Ask::BotChange(c) if shown.status == forge_proto::ApprovalStatus::Pending => {
            bot::describe_change(host, shown, c, secrets).await;
        }
        Ask::RunStart(r) => request::describe(daemon, host, shown, r).await,
        Ask::SkillChange(s) => skill::describe(host, shown, s, secrets).await,
        Ask::Brief(b) => brief::describe(host, shown, b, secrets).await,
        Ask::Term(t) => term::describe(host, shown, t, secrets).await,
        Ask::Decision(d) => decision::describe(host, shown, d, secrets).await,
        Ask::Trust(t) => trust::describe(host, shown, t, secrets).await,
        Ask::Permission(_)
        | Ask::Budget(_)
        | Ask::Proposal(_)
        | Ask::McpTools(_)
        | Ask::Mention(_)
        | Ask::Gate(_)
        | Ask::Question(_)
        | Ask::Plan(_)
        | Ask::ProjectChange(_)
        | Ask::NewBot(_)
        | Ask::BotChange(_)
        | Ask::ReadCode(_)
        | Ask::Done(_) => {}
    }
}

/// Words of a bot's, a server's or a file's, as an ask shows them: without
/// secrets (spec §16.2), and with a mark for each character you wouldn't
/// see, so your OK covers nothing you weren't shown.
pub(in crate::rpc) fn as_shown(text: &str, lines: Lines, secrets: &Redactor) -> String {
    marked(&secrets.redact(text), lines).into_owned()
}

/// The lines of a change as clients see them: redacted and marked when the
/// change was made out, since a secret may have several lines.
pub(super) fn diff_lines(change: &Change) -> Vec<forge_proto::DiffLine> {
    let line = |l: &forge_core::diff::DiffLine| forge_proto::DiffLine {
        kind: match l.kind {
            DiffKind::Kept => forge_proto::DiffKind::Kept,
            DiffKind::Added => forge_proto::DiffKind::Added,
            DiffKind::Removed => forge_proto::DiffKind::Removed,
            DiffKind::Gap => forge_proto::DiffKind::Gap,
        },
        line: l.line,
        text: l.text.clone(),
    };
    change.lines.iter().map(line).collect()
}

/// What a write would change, as clients see it.
pub(super) fn asked_write(w: &AskedWrite) -> forge_proto::AskedWrite {
    forge_proto::AskedWrite {
        new: w.new,
        empty: w.text.is_empty(),
        added: w.change.added,
        removed: w.change.removed,
        diff: diff_lines(&w.change),
        more: w.change.more(),
    }
}

/// An approval as clients see it.
pub(super) fn info(a: &Approval, run: Option<&runs::Run>, secrets: &Redactor) -> ApprovalInfo {
    let said = a.resolution.as_ref().and_then(|r| r.said.as_ref());
    ApprovalInfo {
        id: wire(a.id),
        status: rpc::approval_status(a.status),
        run: run.and_then(|r| u64::try_from(r.number).ok()),
        requested_by: a.requested_by.clone(),
        channel: a.channel.clone(),
        ask: ask_info(&a.ask, secrets),
        answer: a
            .resolution
            .as_ref()
            .filter(|r| r.said.is_none())
            .map(|r| rpc::grant_scope_info(r.answer)),
        said: said.map(|said| question::said_info(said, secrets)),
        created_at_ms: a.created_at_ms,
    }
}

/// The name of something an ask would act on, or of who is in it: no value
/// of a `.env` hides it (see [`Redactor::name`]).
pub(in crate::rpc) fn name_shown(name: &str, secrets: &Redactor) -> String {
    marked(&secrets.name(name), Lines::One).into_owned()
}

/// An ask as clients see it, with every text in it [`as_shown`] and every
/// name [`name_shown`].
fn ask_info(ask: &Ask, secrets: &Redactor) -> forge_proto::Ask {
    use forge_proto::Ask as W;
    let line = |text: &str| as_shown(text, Lines::One, secrets);
    let named = |name: &str| name_shown(name, secrets);
    let prose = |text: &str| as_shown(text, Lines::Many, secrets);
    match ask {
        Ask::Permission(p) => W::Permission(permission_info(p, secrets)),
        Ask::Budget(b) => W::Budget(forge_proto::BudgetAsk {
            budget: rpc::budget(b.budget),
            reached: line(&b.reached),
            more: line(&b.more),
        }),
        Ask::Trust(t) => W::Trust(forge_proto::TrustAsk {
            path: named(&t.path),
            change: rpc::trust_change(t.change),
            sha256: t.sha256.to_string(),
            // [`trust::describe`]'s, which reads the file as it is.
            diff: Vec::new(),
            more: 0,
            stale: false,
        }),
        Ask::Proposal(p) => W::Proposal(forge_proto::ProposalAsk {
            bot: named(&p.bot),
            file: named(&p.file),
            rules: rules_shown(&p.rules, secrets),
            from_approval: wire(p.from_approval),
        }),
        // Its diff is [`skill::describe`]'s: it needs the file as it is.
        Ask::SkillChange(s) => W::SkillChange(forge_proto::SkillChangeAsk {
            bot: named(&s.bot),
            skill: named(&s.skill),
            file: named(&s.file()),
            reason: if s.create {
                format!(
                    "Create a new factory skill without assigning it. {}",
                    line(&s.reason)
                )
            } else {
                line(&s.reason)
            },
            tainted: s.tainted,
            diff: Vec::new(),
            more: 0,
            stale: false,
        }),
        // Its diff is [`brief::describe`]'s: the text is the proposal's.
        Ask::Brief(b) => W::Brief(forge_proto::BriefAsk {
            bot: named(&b.bot),
            name: named(&b.name),
            file: named(&b.file()),
            reason: line(&b.reason),
            tainted: b.tainted,
            diff: Vec::new(),
            more: 0,
            stale: false,
        }),
        Ask::Term(t) => W::Term(term::info(t, secrets)),
        Ask::Decision(d) => W::Decision(decision::info(d, secrets)),
        Ask::McpTools(m) => W::McpTools(mcp_tools::shown(m, secrets)),
        // Forge's words and facts: nothing in it was written by a bot.
        Ask::Gate(g) => W::Gate(forge_proto::GateAsk {
            workflow: named(&g.workflow),
            run: wire(g.run),
            step: named(&g.step),
            attempt: g.attempt,
            card: g.card.map(wire),
            commit: g.commit.clone(),
        }),
        Ask::Done(d) => W::Done(Box::new(done::shown(d, secrets))),
        Ask::Question(q) => W::Question(question::info(q, secrets)),
        Ask::Plan(p) => W::Plan(Box::new(plan::shown(p, secrets))),
        Ask::ProjectChange(c) => W::ProjectChange(Box::new(plan::change_shown(c, secrets))),
        Ask::NewBot(b) => W::NewBot(Box::new(bot::shown(b, secrets))),
        Ask::BotChange(c) => W::BotChange(Box::new(bot::change_shown(c, secrets))),
        Ask::ReadCode(r) => W::ReadCode(read_code::shown(r, secrets)),
        Ask::Mention(m) => W::Mention(forge_proto::MentionAsk {
            bot: named(&m.bot),
            channel: named(&m.channel),
            message: m.message.clone(),
            run: m.run,
            text: prose(&m.text),
            tainted: m.tainted,
        }),
        Ask::RunStart(r) => W::RunStart(forge_proto::RunStartAsk {
            bot: named(&r.bot),
            by: named(&r.by),
            channel: named(&r.channel),
            run: r.run,
            text: prose(&r.text),
            trust: rpc::trust_label(r.trust),
            // Said by [`request::describe`], which knows the factory.
            model: None,
            project: None,
            folder: None,
            tainted: r.tainted,
        }),
    }
}

#[cfg(test)]
mod tests;
