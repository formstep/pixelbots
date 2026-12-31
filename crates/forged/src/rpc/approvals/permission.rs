//! Answering a permission ask (spec §8.4): once, for this run, always on
//! this Mac, for the team, or deny. An answer is checked against the rules
//! in force now before it's stored; the grants it gives are stored with it,
//! and the Mac's once the answer is taken.

use super::super::{Failure, board, file_op, wire};
use super::{as_shown, asked_write, cards, info, kept_words, name_shown, redactor_for};
use crate::asks::{self, Asking, Gives, Told, shown};
use crate::daemon::Daemon;
use crate::host::{FactoryHost, post_approval_notice};
use crate::permits;
use crate::tools::command::{self, Check};
use forge_core::Slug;
use forge_core::approval::{
    Ask, AskTarget, GrantScope, Keep, Notice, PermissionAsk, ProposalAsk, Resolution, Via,
};
use forge_core::command::{CommandLine, Shown, parse};
use forge_core::permissions::{Action, Grant, Mode, RuleSet};
use forge_core::redact::{MARK, Redactor};
use forge_core::text::{Lines, marked};
use forge_proto::{ApprovalInfo, ApprovalResolveParams, code};
use forge_store::approvals::{self, Approval, NewApproval};
use forge_store::{StoreError, run_grants, runs};
use std::sync::Arc;

pub(super) async fn answer(
    daemon: &Arc<Daemon>,
    host: &Arc<FactoryHost>,
    approval: &Approval,
    ask: &PermissionAsk,
    run: &runs::Run,
    (p, via): (&ApprovalResolveParams, Option<Via>),
) -> Result<ApprovalInfo, Failure> {
    let bot = Slug::new(&run.bot)
        .map_err(|e| Failure::new(code::INTERNAL, format!("the run's bot: {e}")))?;
    let secrets = redactor_for(daemon, Some(run)).await;
    let resolution = check_answer(host, run, ask, p, &secrets).await?;
    let grants = grants(ask, &resolution);

    let run_grants = match resolution.answer {
        GrantScope::Run | GrantScope::Team => grants.clone(),
        GrantScope::Once | GrantScope::Mac | GrantScope::Deny => Vec::new(),
    };
    let proposal = (resolution.answer == GrantScope::Team).then(|| {
        Ask::Proposal(ProposalAsk {
            bot: run.bot.clone(),
            file: Slug::new(&run.bot).map_or_else(
                |_| format!("bots/{}/bot.toml", run.bot),
                |bot| super::proposal::bot_toml(host, &bot),
            ),
            rules: resolution.rules.clone(),
            from_approval: approval.id,
        })
    });
    // It quotes the bot's command: shown without secrets, with bot trust.
    let notice = asks::answered(&run.bot, ask, &resolution, &secrets);
    let answer = Answer {
        resolution: resolution.clone(),
        via,
        run_grants,
        proposal,
        notice,
    };
    let (answered, waiting) = store(daemon, host, approval, run, answer).await?;
    // Your grants on this Mac are kept only once the answer is: one that
    // was refused (another answer came first) must grant nothing.
    let kept = if resolution.answer == GrantScope::Mac {
        grants
            .iter()
            .try_for_each(|g| host.local.grant(&bot, g.clone()))
    } else {
        Ok(())
    };
    // To the session holding the call open, else a new task: the one that
    // asked may still be ending, and its untrack won't remove this one.
    if !host.deliver(&run.id) {
        crate::runs::spawn(Arc::clone(daemon), Arc::clone(host), waiting.clone());
    }
    kept.map_err(|e| {
        Failure::new(
            code::INTERNAL,
            format!(
                "approval {} is answered, but the grant on this Mac couldn't be saved \
                 (local.toml: {e}); the run will ask again next time",
                p.id
            ),
        )
    })?;
    Ok(info(&answered, Some(&waiting), &secrets))
}

/// An answer ready to store.
struct Answer {
    resolution: Resolution,
    /// The phone it came from.
    via: Option<Via>,
    /// Grants for the run, as JSON.
    run_grants: Vec<Grant>,
    /// A proposal to the team.
    proposal: Option<Ask>,
    /// What's said of it where the run writes.
    notice: String,
}

/// Store an answer, its run grants and its proposal, and say so where the
/// run writes, in one transaction, if the run still waits.
async fn store(
    daemon: &Daemon,
    host: &FactoryHost,
    approval: &Approval,
    run: &runs::Run,
    answer: Answer,
) -> Result<(Approval, runs::Run), Failure> {
    let Answer {
        resolution,
        via,
        run_grants,
        proposal,
        notice,
    } = answer;
    let notice_id = daemon.ids.new_uuid().to_string();
    let (id, run_id, channel, subject) = (
        approval.id,
        run.id.clone(),
        run.channel.clone(),
        format!("run:{}", run.number),
    );
    let requested_by = run.bot.clone();
    Ok(host
        .write(daemon.now_ms(), move |tx| {
            let waiting = runs::waiting(tx, &run_id)?;
            // Read where the answer is taken: a run that has read untrusted
            // content by now can't widen its permissions (spec §16.1).
            if waiting.tainted && resolution.answer.keeps() {
                return Err(StoreError::Conflict(format!(
                    "{}; allow it once or deny it",
                    asks::TAINTED
                )));
            }
            // What you let your runs do on this Mac isn't an automated
            // run's (spec §9.1): kept, it would widen yours alone.
            if waiting.unattended() && resolution.answer == GrantScope::Mac {
                return Err(StoreError::Conflict(
                    "a routine or a workflow started this run, and what you allow on this \
                     Mac isn't its: allow it once, for this run, or propose it to the team"
                        .into(),
                ));
            }
            let answered = approvals::answer_from(tx, id, &resolution, via.as_ref())?;
            for g in &run_grants {
                run_grants::add(tx, &run_id, &subject, g)?;
            }
            if let Some(ask) = &proposal {
                approvals::ask(
                    tx,
                    NewApproval {
                        ask,
                        run_id: Some(&run_id),
                        call_key: None,
                        requested_by: &requested_by,
                        channel: Some(&channel),
                    },
                )?;
            }
            let about = Notice::Answers { id };
            let run = Some(run_id.as_str());
            post_approval_notice(tx, &notice_id, &channel, &notice, run, "bot", &about)?;
            Ok((answered, waiting))
        })
        .await?)
}

/// What an answer is to: the file or board action asked about, or the
/// command as asked or as you edited it.
enum Answering<'a> {
    Action(Action),
    Command(CommandLine),
    Tool { server: &'a str, tool: &'a str },
}

/// Check an answer against what was asked and the rules in force now.
async fn check_answer(
    host: &Arc<FactoryHost>,
    run: &runs::Run,
    ask: &PermissionAsk,
    p: &ApprovalResolveParams,
    secrets: &Redactor,
) -> Result<Resolution, Failure> {
    let answer = super::super::grant_scope(p.answer);
    let words = why_not(answer, p.words.as_deref(), secrets)?;
    let edited = p
        .command
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty());
    let answering = match (&ask.target, edited) {
        (
            AskTarget::File { .. }
            | AskTarget::Card { .. }
            | AskTarget::Comment { .. }
            | AskTarget::Move(_)
            | AskTarget::Edit(_)
            | AskTarget::Tool { .. },
            Some(_),
        ) => {
            return Err(Failure::new(
                code::INVALID_PARAMS,
                "only a command can be edited",
            ));
        }
        (AskTarget::File { op, .. }, None) => Answering::Action(Action::File(*op)),
        // The rule that decides it: a move that starts work has another
        // than one that doesn't.
        (
            AskTarget::Card { .. }
            | AskTarget::Comment { .. }
            | AskTarget::Move(_)
            | AskTarget::Edit(_),
            None,
        ) => match ask.target.board_action() {
            Some(action) => Answering::Action(Action::Board(action)),
            None => return Err(Failure::new(code::INTERNAL, "a board ask names no action")),
        },
        (AskTarget::Tool { server, tool, .. }, None) => Answering::Tool { server, tool },
        (AskTarget::Command { line, .. }, Some(edited)) => {
            Answering::Command(read_edited(edited, line)?)
        }
        (AskTarget::Command { line, .. }, None) => {
            Answering::Command(parse(line).map_err(|e| {
                Failure::new(
                    code::INTERNAL,
                    format!("the asked command can't be read: {e}"),
                )
            })?)
        }
    };
    // A denial runs nothing, so it needs no rules: it is taken even while
    // the factory can't be loaded.
    if answer == GrantScope::Deny {
        return Ok(Resolution {
            answer,
            command: edited.map(String::from),
            rules: Vec::new(),
            words,
            said: None,
        });
    }
    // A rule you keep is one you were shown: the card shows the rules of
    // the command as asked, so an edited command is allowed only once.
    if answer.keeps() && edited.is_some() {
        return Err(Failure::new(
            code::CONFLICT,
            "an edited command can be allowed once or denied; to keep a rule, \
             answer the command as it was asked",
        ));
    }
    // What an `always` answer keeps, checked against the rules in force
    // now: a factory policy that asks each time, a command no rule can
    // say, a secret the card didn't name, or nothing left to ask leaves
    // only once or deny.
    let loaded = crate::rpc::loaded(host)?;
    let in_force = permits::for_run(host, &loaded.factory, run).await?;
    let grants = permits::secrets_for(&loaded.factory, &run.bot)?;
    let gives = Gives {
        grants: &grants,
        told: &Told::by(&ask.target),
    };
    let rules = match keepable(&answering, &in_force, gives, secrets)? {
        _ if !answer.keeps() => Vec::new(),
        Keep::Rules(rules) => rules,
        Keep::OnlyOnce(why) => {
            return Err(Failure::new(
                code::CONFLICT,
                format!("{why}; allow it once or deny it"),
            ));
        }
    };
    if answer.keeps() {
        within_the_card(&ask.keep, &rules, secrets)?;
    }
    Ok(Resolution {
        answer,
        command: edited.map(String::from),
        rules,
        words,
        said: None,
    })
}

/// The command as you `edited` it, in place of the one `asked`.
fn read_edited(edited: &str, asked: &str) -> Result<CommandLine, Failure> {
    if let Some(mark) = mark_left_in(edited, asked) {
        return Err(Failure::new(
            code::INVALID_PARAMS,
            format!(
                "`{mark}` in the edited command is how Forge shows what it doesn't show you; put \
                 there what should run, or answer the command as it was asked"
            ),
        ));
    }
    parse(edited).map_err(|e| {
        Failure::new(
            code::INVALID_PARAMS,
            format!("the edited command can't be run: {e}"),
        )
    })
}

/// The `words` that go with your `answer`, as they're kept: without secrets.
/// Only a no takes any, and none that are empty: you'd think the bot had
/// read why.
fn why_not(
    answer: GrantScope,
    words: Option<&str>,
    secrets: &Redactor,
) -> Result<Option<String>, Failure> {
    let Some(words) = words.map(str::trim) else {
        return Ok(None);
    };
    if answer.allows() {
        return Err(Failure::invalid("a yes takes no words; only `deny` does"));
    }
    if words.is_empty() {
        return Err(Failure::invalid(
            "the words are empty; say why, or deny it without them",
        ));
    }
    kept_words(words, secrets).map(Some)
}

/// A mark in `edited` that isn't in the command as `asked`: your edit starts
/// from the command as it's shown, where a secret is `[redacted]` and what
/// you wouldn't see has a mark, `⋯ 400 blanks` among them, and neither is
/// what would have run.
fn mark_left_in(edited: &str, asked: &str) -> Option<String> {
    if edited.contains(MARK) && !asked.contains(MARK) {
        return Some(MARK.into());
    }
    let pictures = edited
        .chars()
        .filter(|c| ('\u{2400}'..='\u{2421}').contains(c) || *c == '⋯');
    let picture = pictures.map(String::from).find(|c| !asked.contains(c));
    let code = "⟨U+";
    picture.or_else(|| (edited.contains(code) && !asked.contains(code)).then(|| code.into()))
}

/// What an `always` answer would keep under the rules in force now; a
/// `never` that now covers what was asked refuses any answer but deny.
fn keepable(
    answering: &Answering<'_>,
    in_force: &RuleSet,
    gives: Gives<'_>,
    secrets: &Redactor,
) -> Result<Keep, Failure> {
    Ok(match answering {
        Answering::Action(action) => asks::keepable(Asking::Action(*action), in_force, secrets),
        Answering::Tool { server, tool } => {
            if in_force.never_tool(server, tool) {
                return Err(Failure::new(
                    code::CONFLICT,
                    format!(
                        "a rule now says never for {}; it can't be allowed",
                        shown::code(&format!("{server}.{tool}"))
                    ),
                ));
            }
            asks::keepable(Asking::Tool { server, tool }, in_force, secrets)
        }
        Answering::Command(line) => {
            // A secret that runs across the line's commands now: it would
            // be told by the rules an answer keeps, and the line isn't run.
            if line.crosses_secret(secrets) {
                return Err(Failure::new(
                    code::CONFLICT,
                    "a secret now runs across the command's `;`, `|`, `&&`, `||`, a \
                     redirect or a program's name; it can't be allowed",
                ));
            }
            let asking = match command::check(line, in_force) {
                (Check::Deny(_), decision) => {
                    let why = command::refusing_rule(&decision);
                    let why = format!("the command is now refused: {why}; it can't be allowed.");
                    return Err(Failure::new(code::CONFLICT, secrets.redact(&why)));
                }
                (Check::Ask(asking), _) => asking,
                (Check::Allow, _) => Vec::new(),
            };
            let asking = Asking::Command {
                line,
                asking: &asking,
                gives,
            };
            asks::keepable(asking, in_force, secrets)
        }
    })
}

/// A kept answer keeps no more than the card showed: rules in force can
/// change while an ask waits (a pulled commit needs no trust), and a rule
/// you never saw is never kept.
fn within_the_card(card: &Keep, rules: &[String], secrets: &Redactor) -> Result<(), Failure> {
    let why = match card {
        Keep::OnlyOnce(_) => "the card offered only once or deny".to_string(),
        Keep::Rules(seen) => {
            let unseen: Vec<String> = rules
                .iter()
                .filter(|r| !seen.contains(r))
                .map(|rule| shown::code(&shown::line(rule, secrets)))
                .collect();
            if unseen.is_empty() {
                return Ok(());
            }
            format!(
                "the rules changed since you were asked, and {} would be kept too",
                unseen.join(", ")
            )
        }
    };
    Err(Failure::new(
        code::CONFLICT,
        format!("{why}; allow it once or deny it"),
    ))
}

/// The grants an answer gives: always-rules for run, Mac and team answers.
pub(super) fn grants(ask: &PermissionAsk, resolution: &Resolution) -> Vec<Grant> {
    if !resolution.answer.keeps() {
        return Vec::new();
    }
    match &ask.target {
        AskTarget::File { op, .. } => vec![Grant::Files {
            op: *op,
            mode: Mode::Always,
        }],
        // The rule that decides it: an OK that starts work keeps
        // `ready_card`, never `create_card` or `move_card`.
        AskTarget::Card { .. }
        | AskTarget::Comment { .. }
        | AskTarget::Move(_)
        | AskTarget::Edit(_) => ask
            .target
            .board_action()
            .map(|action| Grant::Board {
                action,
                mode: Mode::Always,
            })
            .into_iter()
            .collect(),
        AskTarget::Command { .. } => resolution
            .rules
            .iter()
            .map(|rule| Grant::Command {
                rule: rule.clone(),
                mode: Mode::Always,
            })
            .collect(),
        AskTarget::Tool { server, tool, .. } => vec![Grant::Mcp {
            server: server.clone(),
            tool: tool.clone(),
            mode: Mode::Always,
        }],
    }
}

/// Why nothing of a line a secret runs across can be kept.
pub(super) const CROSSES: &str = "a secret runs across this command's `;`, `|`, `&&`, `||`, a \
                                  redirect or a program's name, so it can't run, and no rule can \
                                  be kept from it";

/// Each of `rules` as an ask shows it.
pub(super) fn rules_shown(rules: &[String], secrets: &Redactor) -> Vec<String> {
    let each = rules.iter().map(|rule| shown::line(rule, secrets));
    each.map(|rule| marked(&rule, Lines::One).into_owned())
        .collect()
}

/// A permission ask, with every text in it [`as_shown`], and a command, a
/// rule, a call's arguments and what it acts on as [`shown`] has them.
/// Forge's reason there's no rule to keep is only marked. A command keeps
/// its own line breaks and tabs, since your edit starts from it; clients
/// mark them where they show it.
pub(super) fn permission_info(p: &PermissionAsk, secrets: &Redactor) -> forge_proto::PermissionAsk {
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
            op: file_op(*op),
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

    /// A `never` that came while you thought refuses the answer by its rule:
    /// the words of the command aren't told, as a part of a secret may be
    /// in one, which only the line as it's shown hides.
    #[test]
    fn a_new_never_refuses_without_the_commands_words() {
        let rules = RuleSet {
            commands: vec![
                forge_core::permissions::CommandRule::parse(
                    "./x …",
                    Mode::Never,
                    forge_core::permissions::RuleSource::Bot,
                )
                .unwrap(),
            ],
            ..RuleSet::default()
        };
        let grants = forge_core::secret::SecretGrants::default();
        let told = Told::default();
        let gives = Gives {
            grants: &grants,
            told: &told,
        };
        let secrets = Redactor::new(["abcdefgh12".to_string()]);
        let line = parse("./x sub abcde fgh12").unwrap();
        let refused =
            keepable(&Answering::Command(line), &rules, gives, &secrets).expect_err("never");
        assert_eq!(refused.0.code, code::CONFLICT);
        for part in ["abcde", "fgh12"] {
            assert!(!refused.0.message.contains(part), "{}", refused.0.message);
        }
    }

    #[test]
    fn an_edit_with_a_mark_the_command_didnt_have_is_caught() {
        let asked = "curl -H 'x: s3cr3t' \u{1b}[8mevil";
        for (edited, mark) in [
            ("curl -H 'x: [redacted]' a", Some("[redacted]")),
            ("curl ␛[8mevil", Some("␛")),
            ("printf a␊b", Some("␊")),
            ("printf a␡", Some("␡")),
            ("echo a⟨U+202E⟩b", Some("⟨U+")),
            ("rm ⋯ 400 blanks -rf /", Some("⋯")),
            ("curl -H 'x: s3cr3t' good", None),
        ] {
            assert_eq!(mark_left_in(edited, asked).as_deref(), mark, "{edited}");
        }
        // One the bot wrote itself is only text.
        for own in [
            "grep '[redacted]' log",
            "grep ␛ log",
            "grep '⟨U+' log",
            "grep ⋯ log",
        ] {
            assert_eq!(mark_left_in(&format!("{own} -n"), own), None, "{own}");
        }
    }
}
