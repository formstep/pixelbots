//! `approval.*`: what waits on you, and your answers (spec §8.4).
//!
//! Every answer goes through [`resolve`]: the ask must still be pending,
//! then its kind decides who takes the answer. A permission answer is
//! checked before it's stored (an edited command must parse and must not
//! contain anything the bot may never run; an `always` answer needs rules
//! that say what it allows); a budget, trust, mention or run-start ask is
//! answered yes or no, and so is a proposal, whose text you may edit first
//! if it's a skill change or a brief (`proposal.edit`, [`proposed`]).
//! The run then goes on by itself, checking the call again before running
//! it.

mod brief;
mod budget;
mod cards;
mod decision;
mod done;
mod gate;
mod mcp_tools;
mod mention;
mod permission;
mod plan;
mod proposal;
pub(super) mod proposed;
pub(super) mod question;
mod request;
mod skill;
mod term;
mod trust;

pub(super) use done::files_changed;

use super::{Failure, admitting, board, host};
use crate::asks::{Told, shown};
use crate::daemon::Daemon;
use crate::host::FactoryHost;
use crate::phone::answers;
use crate::redaction;
use crate::rpc::{stored, wire};
use forge_core::approval::{
    ApprovalStatus, Ask, AskTarget, AskedWrite, Keep, PermissionAsk, YesNo,
};
use forge_core::caller::Caller;
use forge_core::command::Shown;
use forge_core::diff::{Change, DiffKind};
use forge_core::redact::{MARK, Redactor};
use forge_core::run::RunStatus;
use forge_core::text::{Lines, marked};
use forge_proto::{ApprovalInfo, ApprovalListParams, ApprovalParams, ApprovalResolveParams, code};
use forge_store::approvals::{self, Approval};
use forge_store::runs;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

/// Why nothing of a line a secret runs across can be kept.
const CROSSES: &str = "a secret runs across this command's `;`, `|`, `&&`, `||`, a redirect \
                       or a program's name, so it can't run, and no rule can be kept from it";

pub async fn list(daemon: &Daemon, p: ApprovalListParams) -> Result<Vec<ApprovalInfo>, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (all, limit) = (p.all, p.limit.min(500));
    let found = host
        .store
        .read(move |c| {
            let found = if all {
                approvals::recent(c, limit)?
            } else {
                approvals::with_status(c, ApprovalStatus::Pending, limit)?
            };
            found
                .into_iter()
                .map(|a| {
                    let run = a.run_id.as_deref().map(|id| runs::get(c, id)).transpose()?;
                    Ok((a, run.flatten()))
                })
                .collect::<forge_store::Result<Vec<_>>>()
        })
        .await?;
    // One redactor per project the asks' runs work in.
    let mut redactors: BTreeMap<Option<String>, Redactor> = BTreeMap::new();
    let mut shown = Vec::with_capacity(found.len());
    for (a, run) in &found {
        let root = run.as_ref().and_then(|r| r.workspace_path.clone());
        if !redactors.contains_key(&root) {
            let secrets = redactor_for(daemon, run.as_ref()).await;
            redactors.insert(root.clone(), secrets);
        }
        let mut one = info(a, run.as_ref(), &redactors[&root]);
        describe((daemon, &host), &mut one, &a.ask, &redactors[&root]).await;
        shown.push(one);
    }
    Ok(shown)
}

pub async fn get(daemon: &Daemon, p: ApprovalParams) -> Result<ApprovalInfo, Failure> {
    let host = host(daemon, p.factory.as_deref())?;
    let (a, run) = find(&host, p.id).await?;
    let secrets = redactor_for(daemon, run.as_ref()).await;
    let mut shown = info(&a, run.as_ref(), &secrets);
    describe((daemon, &host), &mut shown, &a.ask, &secrets).await;
    Ok(shown)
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
        Ask::RunStart(r) => request::describe(host, shown, r).await,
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
        | Ask::Done(_) => {}
    }
}

/// Answer an ask, as you said on `by`. The run that waits for it goes on by
/// itself.
pub async fn resolve(
    daemon: &Arc<Daemon>,
    p: ApprovalResolveParams,
    by: Caller,
) -> Result<ApprovalInfo, Failure> {
    admitting(daemon)?;
    let host = host(daemon, p.factory.as_deref())?;
    let (approval, run) = find(&host, p.id).await?;
    if by.phone().is_some() {
        answers::check(approval.ask.kind(), &p)?;
    }
    if approval.status != ApprovalStatus::Pending {
        return Err(Failure::new(
            code::CONFLICT,
            format!("approval {} is already {}", p.id, approval.status),
        ));
    }
    // Nobody would read them on another: you'd think its bot had. A question
    // is refused below, with the command that does take words.
    let reads_words = matches!(
        approval.ask,
        Ask::Permission(_) | Ask::Done(_) | Ask::Question(_)
    );
    if p.words.is_some() && !reads_words {
        return Err(Failure::invalid(
            "only an ask for permission, or whether a card is done, takes words",
        ));
    }
    match &approval.ask {
        Ask::Permission(ask) => {
            let run = waiting(run, p.id)?;
            permission::answer(daemon, &host, &approval, ask, &run, &p).await
        }
        Ask::Budget(ask) => {
            let run = waiting(run, p.id)?;
            let yes = yes_no(&p, "budget", "go on", "stop the run")?;
            budget::answer(daemon, &host, &approval, ask, &run, yes).await
        }
        Ask::Trust(ask) => {
            let yes = yes_no(&p, "trust", "apply the change", "keep the version in force")?;
            trust::answer(daemon, &host, &approval, ask, yes).await
        }
        Ask::Mention(_) => {
            let yes = yes_no(&p, "mention", "seen", "dismiss it")?;
            mention::answer(daemon, &host, &approval, (yes, by)).await
        }
        Ask::RunStart(ask) => {
            let yes = yes_no(&p, "run start", "start the bot", "start nothing")?;
            request::answer(daemon, &host, &approval, ask, yes).await
        }
        Ask::Proposal(ask) => proposal::answer(daemon, &host, &approval, ask, &p).await,
        Ask::SkillChange(ask) => {
            let file = proposed::File::skill(ask)?;
            proposed::answer(daemon, &host, &approval, file, &p).await
        }
        Ask::Brief(ask) => {
            let file = proposed::File::brief(ask)?;
            proposed::answer(daemon, &host, &approval, file, &p).await
        }
        Ask::Term(ask) => {
            let file = proposed::File::term(ask);
            proposed::answer(daemon, &host, &approval, file, &p).await
        }
        Ask::Decision(ask) => {
            let file = proposed::File::decision(ask)?;
            proposed::answer(daemon, &host, &approval, file, &p).await
        }
        Ask::McpTools(ask) => {
            let (yes, no) = if ask.server_only() {
                ("start it", "leave it off")
            } else {
                ("offer them to bots", "leave them out")
            };
            let yes = yes_no(&p, "MCP tools", yes, no)?;
            mcp_tools::answer(daemon, &host, &approval, ask, yes).await
        }
        Ask::Gate(ask) => {
            let yes = yes_no(&p, "gate", "pass it", "stop it there")?;
            gate::answer(daemon, &host, &approval, ask, yes).await
        }
        Ask::Done(ask) => done::answer(daemon, &host, (&approval, run.as_ref()), ask, &p).await,
        Ask::Question(_) => Err(question::isnt_resolved(p.id)),
        Ask::Plan(ask) => {
            let yes = yes_no(&p, "plan", "make it", "make nothing")?;
            plan::answer(daemon, &host, (&approval, run.as_ref()), ask, yes).await
        }
        Ask::ProjectChange(ask) => {
            let yes = yes_no(&p, "project change", "change it", "leave it as it is")?;
            plan::answer_change(daemon, &host, (&approval, run.as_ref()), ask, yes).await
        }
    }
}

/// The run that asked, if it still waits for the answer.
fn waiting(run: Option<runs::Run>, id: u64) -> Result<runs::Run, Failure> {
    run.filter(|r| r.status == RunStatus::Waiting)
        .ok_or_else(|| {
            Failure::new(
                code::CONFLICT,
                format!("the run that asked approval {id} isn't waiting anymore"),
            )
        })
}

/// The answer to a `kind` ask that is yes (`once`) or no (`deny`), with
/// nothing to edit.
fn yes_no(p: &ApprovalResolveParams, kind: &str, yes: &str, no: &str) -> Result<YesNo, Failure> {
    let Some(answer) = super::grant_scope(p.answer).yes_no() else {
        return Err(Failure::new(
            code::CONFLICT,
            format!("a {kind} ask is answered `once` ({yes}) or `deny` ({no})"),
        ));
    };
    if p.command.is_some() {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            format!("a {kind} ask has no command to edit"),
        ));
    }
    Ok(answer)
}

/// The most that an answer in your own words is, in characters.
const MAX_WORDS: usize = 4_000;

/// Your `words` to a bot, as they're kept with your answer: without secrets.
fn kept_words(words: &str, secrets: &Redactor) -> Result<String, Failure> {
    if words.chars().count() > MAX_WORDS {
        return Err(Failure::invalid(format!(
            "the words are too long; at most {MAX_WORDS} characters"
        )));
    }
    Ok(secrets.redact(words).into_owned())
}

/// The redactor for what a run's ask shows: with the `.env` values of the
/// project it works in (spec §16.2), like its notices.
async fn redactor_for(daemon: &Daemon, run: Option<&runs::Run>) -> Redactor {
    let root = run.and_then(|r| r.workspace_path.as_deref()).map(Path::new);
    redaction::redactor(daemon, root).await
}

async fn find(host: &FactoryHost, id: u64) -> Result<(Approval, Option<runs::Run>), Failure> {
    let n = stored(id);
    host.store
        .read(move |c| {
            let Some(a) = approvals::get(c, n)? else {
                return Ok(None);
            };
            let run = a.run_id.as_deref().map(|id| runs::get(c, id)).transpose()?;
            Ok(Some((a, run.flatten())))
        })
        .await?
        .ok_or_else(|| Failure::new(code::NOT_FOUND, format!("there's no approval {id}")))
}

/// Words of a bot's, a server's or a file's, as an ask shows them: without
/// secrets (spec §16.2), and with a mark for each character you wouldn't
/// see, so your OK covers nothing you weren't shown.
pub(super) fn as_shown(text: &str, lines: Lines, secrets: &Redactor) -> String {
    marked(&secrets.redact(text), lines).into_owned()
}

/// The lines of a change as clients see them: redacted and marked when the
/// change was made out, since a secret may have several lines.
fn diff_lines(change: &Change) -> Vec<forge_proto::DiffLine> {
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
fn asked_write(w: &AskedWrite) -> forge_proto::AskedWrite {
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
fn info(a: &Approval, run: Option<&runs::Run>, secrets: &Redactor) -> ApprovalInfo {
    let said = a.resolution.as_ref().and_then(|r| r.said.as_ref());
    ApprovalInfo {
        id: wire(a.id),
        status: super::approval_status(a.status),
        run: run.and_then(|r| u64::try_from(r.number).ok()),
        requested_by: a.requested_by.clone(),
        channel: a.channel.clone(),
        ask: ask_info(&a.ask, secrets),
        answer: a
            .resolution
            .as_ref()
            .filter(|r| r.said.is_none())
            .map(|r| super::grant_scope_info(r.answer)),
        said: said.map(|said| question::said_info(said, secrets)),
        created_at_ms: a.created_at_ms,
    }
}

/// The name of something an ask would act on, or of who is in it: no value
/// of a `.env` hides it (see [`Redactor::name`]).
pub(super) fn name_shown(name: &str, secrets: &Redactor) -> String {
    marked(&secrets.name(name), Lines::One).into_owned()
}

/// An ask as clients see it, with every text in it [`as_shown`] and every
/// name [`name_shown`].
fn ask_info(ask: &Ask, secrets: &Redactor) -> forge_proto::Ask {
    use forge_proto::Ask as W;
    let line = |text: &str| as_shown(text, Lines::One, secrets);
    let lines = |texts: &[String]| texts.iter().map(|t| line(t)).collect();
    let named = |name: &str| name_shown(name, secrets);
    let prose = |text: &str| as_shown(text, Lines::Many, secrets);
    match ask {
        Ask::Permission(p) => W::Permission(permission_info(p, secrets)),
        Ask::Budget(b) => W::Budget(forge_proto::BudgetAsk {
            budget: super::budget(b.budget),
            reached: line(&b.reached),
            more: line(&b.more),
        }),
        Ask::Trust(t) => W::Trust(forge_proto::TrustAsk {
            path: named(&t.path),
            change: super::trust_change(t.change),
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
            reason: line(&s.reason),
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
        // The server's own words: what it says its tools do.
        Ask::McpTools(m) => W::McpTools(forge_proto::McpToolsAsk {
            server: named(&m.server),
            reach: line(&m.reach),
            settings: lines(&m.settings),
            known: m.known,
            tools: m
                .tools
                .iter()
                .map(|t| forge_proto::McpToolAsked {
                    name: named(&t.name),
                    description: prose(&t.description),
                    arguments: lines(&t.arguments),
                    schema: prose(&t.schema),
                    changed: t.changed,
                })
                .collect(),
        }),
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
            trust: super::trust_label(r.trust),
            // Said by [`request::describe`], which knows the factory.
            model: None,
            project: None,
            folder: None,
            tainted: r.tainted,
        }),
    }
}

/// Each of `rules` as an ask shows it.
fn rules_shown(rules: &[String], secrets: &Redactor) -> Vec<String> {
    let each = rules.iter().map(|rule| shown::line(rule, secrets));
    each.map(|rule| marked(&rule, Lines::One).into_owned())
        .collect()
}

/// A permission ask, with every text in it [`as_shown`], and a command, a
/// rule, a call's arguments and what it acts on as [`shown`] has them.
/// Forge's reason there's no rule to keep is only marked. A command keeps
/// its own line breaks and tabs, since your edit starts from it; clients
/// mark them where they show it.
fn permission_info(p: &PermissionAsk, secrets: &Redactor) -> forge_proto::PermissionAsk {
    let one = |text: &str| as_shown(text, Lines::One, secrets);
    let many = |texts: &[String]| texts.iter().map(|t| one(t)).collect();
    let prose = |text: &str| as_shown(text, Lines::Many, secrets);
    let in_one = |clear: &str| marked(clear, Lines::One).into_owned();
    let named = |name: &str| name_shown(name, secrets);
    let in_many = |clear: &str| marked(clear, Lines::Many).into_owned();
    // A command line is read once for all that's shown of it.
    let all = match &p.target {
        AskTarget::Command { line, .. } => shown::all(line, secrets),
        _ => Shown::default(),
    };
    let target = match &p.target {
        AskTarget::Command {
            line, asking, cwd, ..
        } => forge_proto::AskTarget::Command {
            line: in_many(&all.line),
            asking: shown::asking(line, &all, asking, secrets)
                .iter()
                .map(|part| in_one(part))
                .collect(),
            cwd: named(cwd),
            given: Told::by(&p.target)
                .given()
                .map(|(i, _, names)| forge_proto::GivenTo {
                    command: in_many(all.commands.get(i).map_or(MARK, String::as_str)),
                    secrets: names.iter().map(ToString::to_string).collect(),
                })
                .collect(),
        },
        AskTarget::File { op, path, write } => forge_proto::AskTarget::File {
            op: super::file_op(*op),
            path: named(path),
            write: write.as_ref().map(asked_write),
        },
        AskTarget::Card {
            project,
            title,
            description,
            labels,
            priority,
            ready,
        } => forge_proto::AskTarget::Card {
            project: named(project),
            title: one(title),
            description: prose(description),
            labels: many(labels),
            priority: priority.map(board::card_priority),
            ready: ready.as_ref().map(|r| forge_proto::ReadyAsk {
                assignee: named(&r.assignee),
                starts: one(&r.starts),
            }),
        },
        AskTarget::Comment { card, text } => forge_proto::AskTarget::Comment {
            card: wire(*card),
            text: prose(text),
        },
        AskTarget::Move(asked) => {
            forge_proto::AskTarget::Move(Box::new(cards::moved(asked, secrets)))
        }
        AskTarget::Edit(asked) => {
            forge_proto::AskTarget::Edit(Box::new(cards::edited(asked, secrets)))
        }
        AskTarget::Tool {
            server,
            tool,
            arguments,
        } => forge_proto::AskTarget::Tool {
            server: named(server),
            tool: named(tool),
            arguments: in_one(&shown::arguments(arguments, secrets)),
        },
    };
    let keep = match &p.keep {
        // No rule can be kept from a line a secret runs across, nor shown:
        // it would tell a part of it. Nor is it run once: why is said.
        _ if all.crosses => forge_proto::Keep::OnlyOnce(CROSSES.into()),
        Keep::Rules(rules) => forge_proto::Keep::Rules(rules_shown(rules, secrets)),
        Keep::OnlyOnce(why) => forge_proto::Keep::OnlyOnce(in_one(why)),
    };
    forge_proto::PermissionAsk {
        tool: named(&p.tool),
        target,
        reason: p.reason.as_deref().map(one),
        keep,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_core::approval::{
        AfterDone, ApprovalKind, BriefAsk, BudgetAsk, DecisionAsk, DoneAsk, EditedFile, GateAsk,
        LastSaid, McpToolAsked, McpToolsAsk, MentionAsk, PlanAsk, ProjectChangeAsk, ProposalAsk,
        QuestionAsk, RunStartAsk, SkillChangeAsk, StaysAsk, TermAsk, TrustAsk, TrustChange,
    };
    use forge_core::budget::Exhausted;
    use forge_core::secret::SecretName;
    use forge_core::trust::DiskState;
    use forge_proto::GrantScope;
    use serde_json::Value;
    use std::time::Duration;

    /// Words that hide one of each: an escape that swallows what it
    /// carries, a mark that turns letters around, and a line of their own.
    const HIDING: &str = "a\u{1b}]0;rm -rf\u{7}b\u{202e}c\nd";
    const ON_ONE_LINE: &str = "a␛]0;rm -rf␇b⟨U+202E⟩c␊d";
    const WITH_ITS_LINES: &str = "a␛]0;rm -rf␇b⟨U+202E⟩c\nd";

    /// Each thing a permission ask can be about, with [`HIDING`] in every
    /// text it has.
    fn hiding_targets() -> [AskTarget; 7] {
        let text = || HIDING.to_string();
        let texts = || vec![text()];
        [
            AskTarget::Command {
                line: text(),
                asking: texts(),
                cwd: text(),
                given: vec![vec![SecretName::new("KEY").expect("a name")]],
            },
            AskTarget::File {
                op: forge_core::run::FileOp::Write,
                path: text(),
                // [`Change::between`] marks what it would change.
                write: None,
            },
            AskTarget::Card {
                project: text(),
                title: text(),
                description: text(),
                labels: texts(),
                priority: None,
                ready: Some(forge_core::approval::ReadyAsk {
                    assignee: text(),
                    starts: text(),
                }),
            },
            AskTarget::Comment {
                card: 4,
                text: text(),
            },
            AskTarget::Tool {
                server: text(),
                tool: text(),
                arguments: text(),
            },
            AskTarget::Move(Box::new(forge_core::approval::MoveAsk {
                card: forge_core::approval::CardAsked {
                    number: 4,
                    version: 1,
                    project: text(),
                    title: text(),
                    description: text(),
                    labels: texts(),
                    priority: forge_core::board::Priority::Normal,
                    assignee: None,
                    tainted: false,
                },
                from: forge_core::board::Column::Backlog.into(),
                to: forge_core::board::Column::Ready.into(),
                into: None,
                starts: vec![forge_core::approval::StartAsk {
                    card: 5,
                    title: text(),
                    bot: forge_core::Slug::new("qa").expect("an id"),
                    starts: text(),
                    after: Vec::new(),
                }],
                sets_off: vec![forge_core::approval::SetsOff {
                    routine: forge_core::Slug::new("draft").expect("an id"),
                    starts: text(),
                }],
            })),
            AskTarget::Edit(Box::new(forge_core::approval::EditAsk {
                number: 4,
                version: 1,
                project: text(),
                title: text(),
                new_title: Some(text()),
                // As a file's change, above.
                description: None,
                labels: Some(forge_core::approval::Was {
                    was: texts(),
                    now: texts(),
                }),
                priority: None,
                assignee: None,
            })),
        ]
    }

    /// An ask of every kind and about every target, hiding something in
    /// every text it has.
    fn hiding_asks() -> Vec<Ask> {
        let text = || HIDING.to_string();
        let texts = || vec![text()];
        let keeps = [Keep::Rules(texts()), Keep::OnlyOnce(text())];
        let mut asks: Vec<Ask> = hiding_targets()
            .into_iter()
            .zip(keeps.into_iter().cycle())
            .map(|(target, keep)| {
                Ask::Permission(PermissionAsk {
                    tool: text(),
                    target,
                    reason: Some(text()),
                    keep,
                })
            })
            .collect();
        asks.extend([
            Ask::Budget(BudgetAsk {
                budget: Exhausted::ToolCalls,
                reached: text(),
                more: text(),
            }),
            Ask::Trust(TrustAsk {
                path: text(),
                change: TrustChange::Changed,
                sha256: DiskState::Deleted,
            }),
            Ask::Proposal(ProposalAsk {
                bot: text(),
                file: text(),
                rules: texts(),
                from_approval: 3,
            }),
            Ask::SkillChange(SkillChangeAsk {
                bot: text(),
                skill: text(),
                reason: text(),
                tainted: false,
                template: Some(text()),
            }),
            Ask::McpTools(McpToolsAsk {
                server: text(),
                reach: text(),
                settings: texts(),
                entry: text(),
                known: true,
                tools: vec![McpToolAsked {
                    name: text(),
                    hash: text(),
                    description: text(),
                    arguments: texts(),
                    schema: text(),
                    changed: false,
                }],
            }),
            Ask::Mention(MentionAsk {
                bot: text(),
                channel: text(),
                run: 1,
                text: text(),
                // Forge's own.
                message: Some("m1".into()),
                tainted: false,
            }),
            Ask::RunStart(RunStartAsk::new(HIDING, HIDING, HIDING, 1, HIDING, HIDING)),
            Ask::Gate(GateAsk {
                workflow: text(),
                run: 5,
                step: text(),
                attempt: 1,
                card: Some(4),
                // Git's, as forged reads it.
                commit: None,
            }),
            Ask::Brief(BriefAsk {
                bot: text(),
                name: text(),
                reason: text(),
                tainted: false,
            }),
            Ask::Term(TermAsk {
                bot: text(),
                term: text(),
                avoid: texts(),
                reason: text(),
                tainted: false,
            }),
            Ask::Decision(DecisionAsk {
                bot: text(),
                name: text(),
                reason: text(),
                tainted: false,
            }),
            Ask::Done(Box::new(hiding_done())),
            Ask::Question(QuestionAsk {
                about: text(),
                question: text(),
                choices: texts(),
                tainted: false,
            }),
        ]);
        asks.extend(hiding_projects());
        asks
    }

    fn hiding_projects() -> [Ask; 2] {
        let change = ProjectChangeAsk {
            by: HIDING.into(),
            project: forge_core::Slug::new("shop").expect("a name"),
            // A diff, whose lines `forge_core::diff` marks.
            instructions: None,
            bots: None,
            tainted: false,
        };
        [
            Ask::Plan(Box::new(hiding_plan())),
            Ask::ProjectChange(Box::new(change)),
        ]
    }

    /// A plan with a card, hiding something in every text it has.
    fn hiding_plan() -> PlanAsk {
        use forge_core::approval::plan::{Pace, PlanCard, PlanFolder, PlanSetsOff, Then};
        let text = || HIDING.to_string();
        let slug = |name: &str| forge_core::Slug::new(name).expect("a name");
        PlanAsk {
            by: text(),
            project: slug("shop"),
            instructions: text(),
            bots: vec![slug("qa")],
            folder: Some(PlanFolder {
                name: slug("app"),
                path: text().into(),
            }),
            cards: vec![PlanCard {
                title: text(),
                text: text(),
                bot: slug("qa"),
                after: Vec::new(),
                then: Then::Starts,
                work: text(),
            }],
            sets_off: vec![PlanSetsOff {
                routine: slug("draft"),
                starts: text(),
                cards: vec![1],
            }],
            pace: Pace::SideBySide,
            tainted: false,
        }
    }

    /// Whether a card is done, hiding something in the same way.
    fn hiding_done() -> DoneAsk {
        let text = || HIDING.to_string();
        DoneAsk {
            card: 4,
            version: 1,
            title: text(),
            workflow: Some(text()),
            said: Some(LastSaid {
                bot: text(),
                message: "m1".into(),
                at_ms: 0,
                text: text(),
            }),
            tainted: false,
            edited: vec![EditedFile {
                path: text(),
                lines: None,
                deleted: false,
            }],
            branch: Some(forge_core::approval::DoneBranch {
                name: text(),
                onto: text(),
                // Git's, as forged reads it.
                tip: "aaa".into(),
                by_pull_request: false,
                changed: None,
            }),
            agreed: None,
            missed: Some(forge_core::arrival::Missed::after(
                None,
                forge_core::arrival::Cause::Check {
                    command: text(),
                    ran_out_ms: None,
                    printed: text(),
                },
                0,
            )),
            after: AfterDone {
                starts: vec![forge_core::approval::StartAsk {
                    card: 5,
                    title: text(),
                    bot: forge_core::Slug::new("qa").expect("an id"),
                    starts: text(),
                    after: Vec::new(),
                }],
                stays: vec![StaysAsk {
                    card: 6,
                    why: text(),
                }],
                sets_off: vec![forge_core::approval::SetsOff {
                    routine: forge_core::Slug::new("draft").expect("an id"),
                    starts: text(),
                }],
                works_on: None,
            },
            changed: None,
        }
    }

    /// Every text in `value`, with the name of the field it's in.
    fn texts<'a>(name: &'a str, value: &'a Value, found: &mut Vec<(&'a str, &'a str)>) {
        match value {
            Value::String(text) => found.push((name, text)),
            Value::Array(all) => all.iter().for_each(|v| texts(name, v, found)),
            Value::Object(fields) => fields.iter().for_each(|(name, v)| texts(name, v, found)),
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    /// A card for a line a secret runs across says why it can't run,
    /// whatever else its ask could keep or why it couldn't.
    #[test]
    fn a_crossing_lines_card_says_it_cant_run() {
        let secrets = Redactor::default().and_found(["s3cret word99".to_string()]);
        for keep in [
            Keep::Rules(vec!["./show.sh s3cret".into()]),
            Keep::OnlyOnce("the run read untrusted content".into()),
        ] {
            let ask = PermissionAsk {
                tool: "run_command".into(),
                target: AskTarget::Command {
                    line: "./show.sh s3cret ; word99 x".into(),
                    asking: vec!["./show.sh s3cret".into()],
                    cwd: "/p".into(),
                    given: Vec::new(),
                },
                reason: None,
                keep,
            };
            let card = permission_info(&ask, &secrets);
            assert_eq!(card.keep, forge_proto::Keep::OnlyOnce(CROSSES.into()));
        }
    }

    /// Whatever an ask is about, no text in it hides anything: only a
    /// command and prose keep their lines, which clients set in or mark.
    #[test]
    fn every_text_of_every_ask_shows_what_it_hides() {
        const PROSE: [&str; 8] = [
            "line",
            "text",
            "instructions",
            "question",
            "content",
            "description",
            "schema",
            "printed",
        ];
        let asks = hiding_asks();
        let missing = ApprovalKind::ALL
            .iter()
            .filter(|kind| !asks.iter().any(|ask| ask.kind() == **kind));
        // Kinds the spec has that forged asks nothing of yet.
        let none_yet = ["interrupted", "reconnect", "escalation"];
        assert!(missing.map(|kind| kind.as_str()).eq(none_yet));
        for ask in asks {
            let shown = serde_json::to_value(ask_info(&ask, &Redactor::default())).expect("JSON");
            let mut found = Vec::new();
            texts("", &shown, &mut found);
            let hid = found.iter().filter(|(_, text)| text.contains("rm -rf"));
            assert!(hid.count() > 0, "{shown}");
            for (name, text) in found {
                let expected = if PROSE.contains(&name) {
                    WITH_ITS_LINES
                } else {
                    ON_ONE_LINE
                };
                if text.contains("rm -rf") {
                    // A file's path: each name in it shown as a text.
                    let text = text
                        .replace("templates/", "")
                        .replace("skills/", "")
                        .replace("/SKILL.md", "")
                        .replace("knowledge/briefs/", "")
                        .replace("knowledge/adr/NNNN-", "")
                        .replace(".md", "");
                    for part in text.split('/') {
                        assert_eq!(part, expected, "{name} of {shown}");
                    }
                }
            }
        }
    }

    #[tokio::test]
    async fn nothing_is_answered_while_forged_shuts_down() {
        let (_home, daemon) = crate::testing::forged().await;
        daemon.drain(Duration::ZERO).await;
        let refused = resolve(
            &daemon,
            ApprovalResolveParams {
                factory: None,
                id: 1,
                answer: GrantScope::Once,
                command: None,
                words: None,
            },
            Caller::Mac,
        )
        .await
        .expect_err("refused while draining")
        .into_rpc();
        assert_eq!(refused.code, code::SHUTTING_DOWN);
    }
}
