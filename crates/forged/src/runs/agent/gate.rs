//! The gate a tool call passes before it runs (spec §8): the bot's own
//! tools need no permission, a question settles by itself, and every other
//! call is checked where it would act, decided by the rules, and asked
//! about when they say so.

use super::{Agent, NO_FOLDER, NOT_DECIDED, board};
use crate::asks::{self, Asking, Gives, Told};
use crate::context::overview;
use crate::host::post_approval_notice;
use crate::permits::{self, RunSecrets};
use crate::platform::secrets::Store;
use crate::runner;
use crate::tools::answering::{self, ASKS_NOTHING};
use crate::tools::board::{Would, changes};
use crate::tools::command::browser::BrowserCall;
use crate::tools::command::{Check, Prepared};
use crate::tools::files;
use crate::tools::overview::NOT_THE_LEAD;
use crate::tools::{
    self, Access, BoardCall, Call, CommandArgs, FileCall, FileMemory, Outcome, OwnCall, Tool,
};
use crate::workspace::Workspace;
use forge_core::approval::{
    ApprovalStatus, Ask, AskTarget, AskedWrite, Keep, Notice, PermissionAsk,
};
use forge_core::browser::Sites;
use forge_core::conversation::ToolCall;
use forge_core::ids::Slug;
use forge_core::permissions::{Action, Capability, DecidedBy, Hooks, RuleSet, RuleSource, Verdict};
use forge_core::redact::Redactor;
use forge_core::run::{FileOp, RunMode, RunStatus, WaitReason};
use forge_core::text::start;
use forge_store::runs;
use forge_store::{StoreError, approvals, permission_decisions};

/// What the gate decided for a call: settled now, or the run waits.
pub(super) enum Gate {
    /// Settled now, and journaled as the call's step.
    Now(Box<Settle>),
    /// Asked you; the run waits.
    Wait,
    /// A question whose run is going on; the run waits for it.
    Asking(String),
}

impl Gate {
    pub(super) fn now(settle: Settle) -> Self {
        Self::Now(Box::new(settle))
    }
}

/// A call settled now.
pub(super) enum Settle {
    Go(Box<Go>),
    /// Refused; the text is what the model is told.
    Refuse {
        text: String,
        decision: Option<permission_decisions::Decision>,
    },
    /// One of the bot's own tools, which need no permission: its skills
    /// and its memory.
    Own(OwnCall),
    /// Decided with its result: a bot's answer to a question, or yours.
    Done(Box<Outcome>),
}

/// The most of a bot's reason shown with an ask.
const MAX_REASON: usize = 300;

/// A call to ask you about, with what decided it.
struct Asked<'a> {
    key: &'a str,
    call: &'a Call,
    decided: &'a Decided,
    asking: &'a [String],
    rules: &'a RuleSet,
    /// What's hidden from the bot, as the call was checked.
    secrets: &'a Redactor,
}

/// A call allowed to run.
pub(super) struct Go {
    pub(super) call: Call,
    /// Its arguments as stored with its step: what actually runs.
    pub(super) args: String,
    pub(super) ready: Ready,
    /// Whether you changed the command before allowing it.
    pub(super) edited: bool,
    pub(super) decision: permission_decisions::Decision,
    /// Whether git hooks may run for it.
    pub(super) hooks: Hooks,
    /// What was hidden from the bot as the call was checked. A file call
    /// runs with the same, so an edit changes the place its check found.
    pub(super) secrets: Redactor,
}

/// A call checked where it would act and decided by the rules.
pub(super) struct Decided {
    pub(super) check: Check,
    /// Why it can't run as things are now, whatever the rules or you say,
    /// if it can't. A `never` is told first.
    pub(super) stops: Option<String>,
    /// What it needs permission for, and the line or path.
    pub(super) capability: Capability,
    pub(super) target: String,
    pub(super) rule: Option<String>,
    pub(super) source: Option<RuleSource>,
    pub(super) ready: Ready,
}

impl Decided {
    /// Its line, or what it acts on, without `secrets`.
    fn target_shown(&self, secrets: &Redactor) -> String {
        match self.capability {
            Capability::Command => asks::shown::line(&self.target, secrets),
            Capability::Files(_) | Capability::Mcp => secrets.name(&self.target).into_owned(),
            Capability::Board(_) | Capability::Projects | Capability::Bots => {
                secrets.redact(&self.target).into_owned()
            }
        }
    }
}

/// A call checked where it would act, as it runs if it may.
#[derive(Debug, Clone)]
pub(super) enum Ready {
    File(FileCall),
    /// A command, parsed and checked where it runs.
    Command(Prepared),
    /// A `forge browser` command, which forged runs itself, checked as its
    /// line.
    Browser(BrowserCall),
    /// A board call, checked against `board`, its run's project's or another
    /// for a card made there, and what it would do there, as decided and
    /// asked; it's worked out there again as it's written.
    Board {
        call: BoardCall,
        board: String,
        would: Would,
    },
    /// A call of an MCP server's tool, of the version offered.
    Mcp(tools::mcp::McpCall),
    /// Knowledge, checked, to propose: never asked about, as the proposal
    /// waits for you (ADR 19, ADR 24).
    Knowledge(tools::knowledge::Knowledge),
    /// A project, a bot or a change to one, worked out, to propose: never
    /// asked about, as it's the ask itself (ADR 50, ADR 51).
    Ask(Box<tools::asking::ToAsk>),
    /// What a bot is told, read as the call was decided, without secrets.
    Told(String),
    /// A call about a project or a bot that was refused before anything of
    /// it was read: it never runs.
    Refused,
}

impl Agent {
    /// What the gate decides for a call the model made: your no to it stands,
    /// the bot's own tools need no permission, a question is settled by
    /// itself, and the rest are decided by the rules or your yes.
    pub(super) async fn gated(&mut self, key: &str, call: &ToolCall) -> Result<Gate, StoreError> {
        let k = key.to_string();
        let approval = self
            .host
            .store
            .read(move |c| approvals::by_call(c, &k))
            .await?;
        // Before the call is read or checked again: whatever has changed
        // since you were asked, the bot is told what you said.
        if let Some(no) = approval
            .as_ref()
            .filter(|a| a.status == ApprovalStatus::Rejected)
        {
            return self.denied(no).await;
        }
        let offered = self.offered().await?;
        let parsed = Call::parse_offered(&call.name, &call.arguments, &offered);
        // A run that only answers reads, and does nothing else (spec §5.5,
        // §6.2); and the overview is the lead's alone (ADR 48).
        let kept_from =
            |tool| answering::kept_from(&self.run, tool).or_else(|| self.isnt_the_leads(tool));
        if let Ok(parsed) = &parsed
            && let Some(why) = kept_from(parsed.tool())
        {
            return Ok(Gate::now(Settle::Refuse {
                text: why.into(),
                decision: None,
            }));
        }
        Ok(match parsed {
            Ok(Call::Own(own)) => Gate::now(Settle::Own(own)),
            Ok(Call::Ask(args)) => self.question(key, &args).await?,
            Ok(Call::AskYou(args)) => self.ask_you(key, &args, approval).await?,
            Ok(parsed) => self.gate(key, call, parsed, approval).await?,
            Err(why) => Gate::now(Settle::Refuse {
                text: why,
                decision: None,
            }),
        })
    }

    /// Refuse the call you said `no` to, decided by you as it was asked.
    async fn denied(&self, no: &approvals::Approval) -> Result<Gate, StoreError> {
        let (run_id, ask) = (self.run.id.clone(), no.id);
        let read = move |c: &_| permission_decisions::asked(c, &run_id, ask);
        let asked = self.host.store.read(read).await?;
        if asked.is_none() {
            tracing::error!(
                run = self.run.number,
                approval = no.id,
                "a call you refused has no decision of its ask, so the log doesn't say it"
            );
        }
        Ok(Gate::now(Settle::Refuse {
            text: said_no(no),
            decision: asked.map(|asked| permission_decisions::Decision {
                outcome: Verdict::Deny,
                source: Some(DecidedBy::You),
                matched_rule: None,
                ..asked
            }),
        }))
    }

    /// Why this run may not call `tool`, if that's only for the factory's
    /// lead and its bot isn't.
    fn isnt_the_leads(&self, tool: Option<Tool>) -> Option<&'static str> {
        let leads_only = tool.is_some_and(|tool| tool.access() == Access::Lead);
        (leads_only && !overview::leads(&self.loaded.factory, &self.run)).then_some(NOT_THE_LEAD)
    }

    /// Decide a call you haven't said no to: by the rules in force, or by
    /// your answer to this very call, `approval`. A yes covers only the call
    /// it was asked for, and a `never` refuses even after one.
    async fn gate(
        &self,
        key: &str,
        raw: &ToolCall,
        call: Call,
        approval: Option<approvals::Approval>,
    ) -> Result<Gate, StoreError> {
        let (call, args, edited) = as_answered(raw, call, approval.as_ref());
        let rules = permits::for_run(&self.host, &self.loaded.factory, &self.run).await?;
        let cant_run = |text: String| {
            Gate::now(Settle::Refuse {
                text: if edited {
                    format!("You changed the command, and it can't run: {text}")
                } else {
                    text
                },
                decision: None,
            })
        };
        // What's hidden from the bot: it's checked against it, and the
        // decision, shown in the log, holds none of it.
        let secrets = self.secrets().await;
        let decided = match self.decide(&call, &rules, &secrets).await? {
            Ok(d) => d,
            Err(text) => return Ok(cant_run(text)),
        };
        let mut decision = permission_decisions::Decision {
            run_id: self.run.id.clone(),
            call_key: key.to_string(),
            capability: decided.capability,
            target: decided.target_shown(&secrets),
            // The rules' verdict; your answer, if any, replaces it below.
            outcome: match decided.check {
                Check::Allow => Verdict::Allow,
                Check::Deny(_) => Verdict::Deny,
                Check::Ask(_) => Verdict::Ask,
            },
            matched_rule: decided.rule.clone(),
            source: decided.source.map(DecidedBy::Rule),
            approval_id: approval.as_ref().map(|a| a.id),
        };
        let go = |decision: permission_decisions::Decision| {
            Ok(Gate::now(Settle::Go(Box::new(Go {
                call: call.clone(),
                args: args.clone(),
                ready: decided.ready.clone(),
                edited,
                decision,
                hooks: rules.hooks(),
                secrets: secrets.clone(),
            }))))
        };
        let uncovered = self
            .uncovered(approval.as_ref(), &decided, edited, &secrets)
            .await;
        // A no doesn't come this far (see `gated`); were it to, it refuses
        // here too. A `never` refuses even after a yes.
        match (&decided.check, approval.as_ref().map(|a| (a.status, a))) {
            (_, Some((ApprovalStatus::Rejected, no))) => self.denied(no).await,
            (Check::Deny(text), _) => Ok(Gate::now(Settle::Refuse {
                text: text.clone(),
                decision: Some(decision),
            })),
            _ if decided.stops.is_some() => Ok(cant_run(decided.stops.clone().unwrap_or_default())),
            _ if uncovered.is_some() => Ok(Gate::now(Settle::Refuse {
                text: uncovered.unwrap_or_default(),
                decision: None,
            })),
            (Check::Allow, _) => go(decision),
            (Check::Ask(_), _) if self.asks_nothing() => Ok(cant_run(ASKS_NOTHING.into())),
            (Check::Ask(asking), None) => {
                let asked = Asked {
                    key,
                    call: &call,
                    decided: &decided,
                    asking,
                    rules: &rules,
                    secrets: &secrets,
                };
                self.ask(asked, decision).await?;
                Ok(Gate::Wait)
            }
            (Check::Ask(_), Some((ApprovalStatus::Pending, _))) => Ok(Gate::Wait),
            (Check::Ask(_), Some((ApprovalStatus::Approved, _))) => {
                decision.outcome = Verdict::Allow;
                decision.source = Some(DecidedBy::You);
                decision.matched_rule = None;
                go(decision)
            }
            (Check::Ask(_), Some((ApprovalStatus::Expired | ApprovalStatus::Superseded, _))) => {
                Ok(Gate::now(Settle::Refuse {
                    text: "This ask was closed without an answer; nothing was run.".into(),
                    decision: None,
                }))
            }
        }
    }

    /// Whether what the rules would ask you is refused instead: a roll call
    /// never puts anything in front of you (spec §6.2).
    fn asks_nothing(&self) -> bool {
        self.run.mode == RunMode::RollCall
    }

    /// Why your OK to this call, if you gave one, doesn't cover what it
    /// would do now. What a rule allows needs no OK, but a change on the
    /// board is held to what its ask showed all the same: your OK may be
    /// what keeps that rule.
    async fn uncovered(
        &self,
        approval: Option<&approvals::Approval>,
        decided: &Decided,
        edited: bool,
        secrets: &Redactor,
    ) -> Option<String> {
        let approved = approval.filter(|a| a.status == ApprovalStatus::Approved);
        let ask = &approved?.ask;
        let held = match decided.check {
            Check::Ask(_) => true,
            Check::Allow => matches!(decided.ready, Ready::Board { .. }),
            Check::Deny(_) => false,
        };
        if !held {
            return None;
        }
        match gives_unnamed(ask, &decided.ready, edited, secrets) {
            Some(unnamed) => Some(unnamed),
            None => self.acts_elsewhere(ask, decided, secrets).await,
        }
    }

    /// Check a call where it would act (on disk: paths, redirects, the
    /// stale-write check; on the board: its card and limits) and decide it
    /// by the rules. The inner error refuses it outright, before any ask.
    async fn decide(
        &self,
        call: &Call,
        rules: &RuleSet,
        hidden: &Redactor,
    ) -> Result<Result<Decided, String>, StoreError> {
        let (memory, rules) = (self.memory.clone(), rules.clone());
        let checked = match (call, self.workspace.clone()) {
            (Call::Board(b), _) => return self.decide_board(b, None, &rules).await,
            (Call::CardElsewhere(a), _) => {
                return self
                    .decide_board(&a.there(), Some(&a.project), &rules)
                    .await;
            }
            (Call::Knowledge(k), _) => return Ok(self.decide_knowledge(k, &rules).await),
            (Call::Projects(p), _) => return self.decide_projects(p, &rules).await,
            (Call::Bots(b), _) => return self.decide_bots(b, &rules).await,
            (Call::Mcp(m), _) => return self.decide_mcp(m, &rules).await,
            // Never decided by rules: `settle` runs them as the bot's own,
            // and settles questions itself.
            (Call::Own(_) | Call::Ask(_) | Call::AskYou(_), _) => {
                return Ok(Err(NOT_DECIDED.into()));
            }
            (_, None) => return Ok(Err(NO_FOLDER.into())),
            (Call::Command(args), Some(ws)) => {
                let args = args.clone();
                let tainted = self.tainted().await?;
                let factory = &self.loaded.factory;
                let secrets = RunSecrets::now(&self.host, factory, &self.run.bot)?;
                let (store, id) = (self.daemon.cfg.secrets.clone(), factory.id().clone());
                let hidden = hidden.clone();
                let sites = self.daemon.reader.sites().unwrap_or_default();
                tokio::task::spawn_blocking(move || {
                    let cmd = CommandIn {
                        args: &args,
                        ws: &ws,
                        memory: &memory,
                        secrets: &secrets,
                        hidden: &hidden,
                        store: &store,
                        factory: &id,
                        sites: &sites,
                    };
                    decide_command(&cmd, &rules, tainted)
                })
                .await
            }
            (Call::File(file), Some(ws)) => {
                let (file, hidden) = (file.clone(), hidden.clone());
                tokio::task::spawn_blocking(move || {
                    Ok(decide_file(&file, &ws, &memory, &rules, &hidden))
                })
                .await
            }
        };
        Ok(checked.unwrap_or_else(|e| {
            tracing::error!(run = self.run.number, error = %e, "a check panicked");
            Err("The call can't be checked; Forge logged why.".into())
        }))
    }

    /// Ask you about a call: store the ask, set the run waiting and say so
    /// where it writes, in one transaction. The run's task then ends; your
    /// answer starts it again.
    async fn ask(
        &self,
        asked: Asked<'_>,
        mut decision: permission_decisions::Decision,
    ) -> Result<(), StoreError> {
        let Asked {
            key,
            call,
            decided,
            asking,
            rules,
            secrets,
        } = asked;
        let write = self.asked_write(decided, secrets).await;
        let (target, keep) = self.asked(decided, write, asking, rules, secrets)?;
        let reason = match call {
            Call::Command(a) => a.reason.as_deref(),
            Call::Board(b) => b.reason(),
            Call::CardElsewhere(a) => a.reason.as_deref(),
            Call::Knowledge(k) => Some(k.reason()),
            Call::File(_)
            | Call::Own(_)
            | Call::Ask(_)
            | Call::AskYou(_)
            | Call::Mcp(_)
            | Call::Projects(_)
            | Call::Bots(_) => None,
        };
        let mut ask = PermissionAsk {
            tool: call.name(),
            target,
            // Redacted before it's cut: a secret at the cut would show.
            reason: reason.map(|r| start(&secrets.redact(r.trim()), MAX_REASON)),
            keep,
        };
        let (run_id, bot, channel, key) = (
            self.run.id.clone(),
            self.run.bot.clone(),
            self.run.channel.clone(),
            key.to_string(),
        );
        let subject = format!("run:{}", self.run.number);
        let notice_id = self.daemon.ids.new_uuid().to_string();
        let secrets = secrets.clone();
        let approval = self
            .host
            .write(self.daemon.now_ms(), move |tx| {
                // A run that has read untrusted content can't widen its
                // permissions (spec §16.1): read here, where the ask is.
                if runs::tainted(tx.conn(), &run_id)? {
                    ask.keep = Keep::OnlyOnce(asks::TAINTED.into());
                }
                let stored = Ask::Permission(ask.clone());
                let approval = approvals::ask(
                    tx,
                    approvals::NewApproval {
                        ask: &stored,
                        run_id: Some(&run_id),
                        call_key: Some(&key),
                        requested_by: &bot,
                        channel: Some(&channel),
                    },
                )?;
                decision.approval_id = Some(approval.id);
                permission_decisions::record(tx, &subject, &decision)?;
                runs::set_status(
                    tx,
                    &run_id,
                    RunStatus::Waiting,
                    Some(WaitReason::Permission),
                    None,
                )?;
                // It quotes the bot's command and reason: bot trust.
                let what = asks::asking(&bot, &ask, &secrets);
                let text = asks::asked(&what, approval.id, &ask, &secrets);
                let about = Notice::Asks {
                    id: approval.id,
                    what,
                };
                let run = Some(run_id.as_str());
                post_approval_notice(tx, &notice_id, &channel, &text, run, "bot", &about)?;
                Ok(approval)
            })
            .await?;
        tracing::info!(
            run = self.run.number,
            approval = approval.id,
            "run asks for permission"
        );
        Ok(())
    }

    /// What a write to ask about would change in its file as it is now.
    async fn asked_write(&self, decided: &Decided, secrets: &Redactor) -> Option<AskedWrite> {
        let (Ready::File(file), Some(ws)) = (&decided.ready, &self.workspace) else {
            return None;
        };
        let (file, ws, secrets) = (file.clone(), ws.clone(), secrets.clone());
        // File work and a diff: off the async threads.
        tokio::task::spawn_blocking(move || file.asked(&ws, &secrets))
            .await
            .ok()
            .flatten()
    }

    /// Why a call you allowed doesn't go ahead, if it would act somewhere
    /// else than its ask showed: a link leads to another file or folder
    /// since, or a file is there that wasn't. The bot is told to make the
    /// call again, which asks about what it would do now.
    async fn acts_elsewhere(
        &self,
        ask: &Ask,
        decided: &Decided,
        secrets: &Redactor,
    ) -> Option<String> {
        let Ask::Permission(asked) = ask else {
            return None;
        };
        let tool = &asked.tool;
        let (shown, now) = match (&asked.target, &decided.ready) {
            (AskTarget::File { path, .. }, Ready::File(_)) if *path != decided.target => {
                (path.clone(), decided.target.clone())
            }
            (AskTarget::File { path, write, .. }, Ready::File(_)) => {
                let now = self.asked_write(decided, secrets).await;
                return files::drift(path, write.as_ref(), now.as_ref());
            }
            (
                AskTarget::Command { cwd, .. },
                Ready::Command(p) | Ready::Browser(BrowserCall { prepared: p, .. }),
            ) => (cwd.clone(), p.cwd.display().to_string()),
            // A card moves, starts and says what you OK'd, or stays as it is.
            (AskTarget::Move(asked), Ready::Board { would: now, .. }) => {
                return changes::drifted(&Would::Move(asked.clone()), now);
            }
            (AskTarget::Edit(asked), Ready::Board { would: now, .. }) => {
                return changes::drifted(&Would::Edit(asked.clone()), now);
            }
            // A card in Ready starts what you OK'd, or isn't made (ADR 15).
            (
                AskTarget::Card {
                    ready: Some(asked), ..
                },
                Ready::Board { would, .. },
            ) => {
                let now = match would {
                    Would::Start(work) => Some(secrets.redact(work.trim())),
                    _ => None,
                };
                return (now.as_deref() != Some(asked.starts.as_str())).then(|| {
                    format!(
                        "Nothing was written: the card would start {} now, and the person was \
                         shown that it starts {}. Call {tool} again to ask them about it.",
                        now.as_deref().unwrap_or("nothing"),
                        asked.starts
                    )
                });
            }
            _ => return None,
        };
        (shown != now).then(|| {
            format!(
                "Nothing was done: it would act in `{now}` now, and the person was shown \
                 `{shown}`. Make the call again to ask them about it."
            )
        })
    }

    /// What an ask is about, and what an `always` answer would keep.
    fn asked(
        &self,
        decided: &Decided,
        write: Option<AskedWrite>,
        asking: &[String],
        rules: &RuleSet,
        secrets: &Redactor,
    ) -> Result<(AskTarget, Keep), StoreError> {
        Ok(match &decided.ready {
            Ready::File(f) => (
                AskTarget::File {
                    op: f.op(),
                    path: decided.target.clone(),
                    write,
                },
                asks::keepable(Asking::Action(Action::File(f.op())), rules, secrets),
            ),
            Ready::Command(p) | Ready::Browser(BrowserCall { prepared: p, .. }) => {
                let given = p.given.by_command();
                let told = Told::new(&p.line, &given);
                let secrets_now = RunSecrets::now(&self.host, &self.loaded.factory, &self.run.bot)?;
                let command = Asking::Command {
                    line: &p.line,
                    asking,
                    gives: Gives {
                        grants: &secrets_now.grants,
                        told: &told,
                    },
                };
                let keep = asks::keepable(command, rules, secrets);
                let target = AskTarget::Command {
                    line: p.shown.clone(),
                    asking: asking.to_vec(),
                    cwd: p.cwd.display().to_string(),
                    given,
                };
                (target, keep)
            }
            Ready::Board { call, board, would } => {
                // A policy that asks about every use of the tool asks each
                // time, whichever rule decides this one.
                let own = Action::Board(call.action());
                let action = if rules.capped(own) {
                    own
                } else {
                    Action::Board(would.action(call))
                };
                (
                    board::ask_target(call, board, would, secrets)?,
                    asks::keepable(Asking::Action(action), rules, secrets),
                )
            }
            Ready::Mcp(call) => super::mcp::asked(call, rules, secrets),
            Ready::Ask(_) | Ready::Told(_) | Ready::Refused => {
                return Err(StoreError::Corrupt(
                    "a call about a project or a bot is never asked about: a proposal is the ask"
                        .into(),
                ));
            }
            // Never asked (see `decide_knowledge`); were it, it's the file
            // it would write.
            Ready::Knowledge(proposed) => (
                AskTarget::File {
                    op: FileOp::Write,
                    path: proposed.target(),
                    write: None,
                },
                asks::keepable(
                    Asking::Action(Action::Board(proposed.action())),
                    rules,
                    secrets,
                ),
            ),
        })
    }
}

/// The call as it runs after your answer, its arguments as stored, and
/// whether you edited it: with your edited command in place of the bot's,
/// checked like any other.
fn as_answered(
    raw: &ToolCall,
    call: Call,
    approval: Option<&approvals::Approval>,
) -> (Call, String, bool) {
    let edit = approval
        .filter(|a| a.status == ApprovalStatus::Approved)
        .and_then(|a| a.resolution.as_ref())
        .and_then(|r| r.command.clone());
    match (call, edit) {
        (Call::Command(mut a), Some(edited)) => {
            a.command = edited;
            let args = edited_args(&raw.arguments, &a.command);
            (Call::Command(a), args, true)
        }
        (call, _) => (call, raw.arguments.clone(), false),
    }
}

/// What the bot is told of your `no`: your words, which may say what to do
/// instead, or not to try it another way.
fn said_no(no: &approvals::Approval) -> String {
    match no.resolution.as_ref().and_then(|r| r.words.as_deref()) {
        Some(words) => format!("The person said no: {words}"),
        None => "You denied this; nothing was run. Don't try it another way; ask in the chat if \
                 you need it."
            .into(),
    }
}

/// Why a command you allowed doesn't run, if it would be given a secret its
/// ask didn't name for it: one granted while the ask waited, or to the
/// command as you `edited` it. The bot is told what to run so the next ask
/// names it, without `secrets` in it.
fn gives_unnamed(ask: &Ask, ready: &Ready, edited: bool, secrets: &Redactor) -> Option<String> {
    let (Ask::Permission(asked), Ready::Command(prepared)) = (ask, ready) else {
        return None;
    };
    let secret = Told::by(&asked.target).leaves_out(&prepared.line, &prepared.given)?;
    Some(if edited {
        let line = asks::shown::line(&prepared.shown, secrets);
        format!(
            "Nothing was run: the person changed the command to `{line}`, which would be given \
             the secret `{secret}`, and what they were shown didn't name it. Run `{line}` to ask \
             them with it."
        )
    } else {
        format!(
            "Nothing was run: the command would be given the secret `{secret}`, which the person \
             wasn't shown when they allowed it. Run it again to ask them with it."
        )
    })
}

/// A command line the model asked to run, and what it's checked against.
struct CommandIn<'a> {
    args: &'a CommandArgs,
    ws: &'a Workspace,
    memory: &'a FileMemory,
    /// The secrets the run's commands are given, kept in `store` under
    /// `factory`'s name.
    secrets: &'a RunSecrets,
    /// What's hidden of what the run shows.
    hidden: &'a Redactor,
    store: &'a Store,
    factory: &'a Slug,
    /// The ones you listed in the Pixelbots extension; none while it isn't there.
    sites: &'a Sites,
}

/// Check and decide a command line. Blocking: file system work, and the
/// secret store.
fn decide_command(cmd: &CommandIn<'_>, rules: &RuleSet, tainted: bool) -> Result<Decided, String> {
    let (mut prepared, browser) = tools::command::prepare(cmd.args, cmd.ws, cmd.hidden)?;
    prepared.given = cmd.secrets.given(&prepared.line);
    tools::command::check_variables(&prepared.line, &prepared.given)?;
    let (check, decision) = tools::command::check(&prepared.line, rules);
    // A run that has read untrusted content asks before it sends anything
    // outside, or gives a command a secret (spec §16.1, §16.2).
    let check = if tainted {
        let browser = browser.as_ref().map(|asked| (asked, cmd.sites));
        tools::command::tainted_check(check, &prepared.line, &prepared.given, browser)
    } else {
        check
    };
    // The rule that decided: the refusing one, else the first.
    let deciding = decision
        .segments
        .iter()
        .find(|s| s.verdict == Verdict::Deny)
        .or_else(|| decision.segments.first());
    Ok(Decided {
        stops: runs_now(cmd, &prepared, &check).err(),
        check,
        capability: Capability::Command,
        target: prepared.shown.clone(),
        rule: deciding.and_then(|s| s.rule.clone()),
        source: deciding.and_then(|s| s.source),
        ready: match browser {
            Some(asked) => Ready::Browser(BrowserCall { asked, prepared }),
            None => Ready::Command(prepared),
        },
    })
}

/// Whether a command the rules don't refuse could run as things are now,
/// checked before any ask. One they do is looked at no further: reading its
/// secret could have macOS ask you about it.
fn runs_now(cmd: &CommandIn<'_>, prepared: &Prepared, check: &Check) -> Result<(), String> {
    if matches!(check, Check::Deny(_)) {
        return Ok(());
    }
    tools::command::check_redirect_writes(prepared, cmd.ws, cmd.memory)?;
    // The runner checks them again.
    runner::check_git_files(&prepared.line, cmd.ws, &prepared.cwd)
        .map_err(|why| format!("{why}; nothing was run."))?;
    cmd.secrets.sure(&prepared.given)?;
    // A secret that isn't set here stops the line; it's read again when the
    // line runs.
    let values = prepared
        .given
        .values(cmd.store, cmd.factory, &prepared.line);
    values.map(drop)
}

/// Check and decide a file call. Blocking: file system work.
fn decide_file(
    file: &FileCall,
    ws: &Workspace,
    memory: &FileMemory,
    rules: &RuleSet,
    secrets: &Redactor,
) -> Decided {
    let op = file.op();
    let decision = rules.decide(Action::File(op));
    let (check, stops) = match decision.verdict {
        Verdict::Deny => (
            Check::Deny(format!(
                "This bot may never {op} files (set in {}).",
                decision.source.map_or("its rules", RuleSource::place)
            )),
            None,
        ),
        verdict => (
            if verdict == Verdict::Allow {
                Check::Allow
            } else {
                Check::Ask(vec![format!("{op} {}", file.path())])
            },
            tools::check_file_call(file, ws, memory, secrets).err(),
        ),
    };
    Decided {
        check,
        stops,
        capability: Capability::Files(op),
        target: file.target(ws),
        rule: None,
        source: decision.source,
        ready: Ready::File(file.clone()),
    }
}

/// The call's arguments with your edited command in place, as stored with
/// its step.
fn edited_args(original: &str, command: &str) -> String {
    // A model may write them as a list, which has no place for an edit.
    let mut args: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(original).unwrap_or_default();
    args.insert("command".into(), command.into());
    args.insert("edited_by_you".into(), true.into());
    serde_json::Value::Object(args).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_edit_is_stored_as_what_ran() {
        let args = edited_args(
            r#"{"command":"cargo test","reason":"r"}"#,
            "cargo test -p a",
        );
        let v: serde_json::Value = serde_json::from_str(&args).unwrap();
        assert_eq!(v["command"], "cargo test -p a");
        assert_eq!(v["reason"], "r");
        assert_eq!(v["edited_by_you"], true);
        let list = edited_args(r#"["cargo test"]"#, "cargo test -p a");
        assert_eq!(
            list,
            r#"{"command":"cargo test -p a","edited_by_you":true}"#
        );
    }
}
