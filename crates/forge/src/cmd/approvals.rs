//! `forge approval <list|show|resolve|text|edit>`: what waits on you, in a
//! shell or a script. In the Mac app the ask appears in place.
//! A skill change's text is printed by `text` and replaced by `edit`.

mod done;
mod plan;
mod question;

use super::SET_IN;
use super::chat::Notes;
use crate::render::Printer;
use clap::{Subcommand, ValueEnum};
use forge::Client;
use forge::asks::{
    Act, CARD_FROM_OUTSIDE, Proposed, ProposedKind, READS_ONLY, answers, changes,
    description_words, given_words, if_kept, start_warning, start_words, starts_tainted,
    starts_who, what, whole_text, works_in, write_words,
};
use forge::columns::hung;
use forge::runs::{interrupted, may_go_on, not_starting, waiting_line};
use forge::text::{Out, clean, printed};
use forge_proto::{
    Actor, ApprovalInfo, ApprovalListParams, ApprovalParams, ApprovalResolveParams, ApprovalStatus,
    Ask, AskTarget, DiffKind, DiffLine, EditAsk, FileOp, GrantScope, Keep, MoveAsk, PermissionAsk,
    ProposalEditParams, ProposalText, QuestionAnswerParams, RunDetail, RunParams, RunStartAsk,
    Said, TrustAsk, method,
};
use std::borrow::Cow;
use std::io::{Read, Write};
use std::path::PathBuf;

#[derive(Subcommand)]
pub enum ApprovalCommand {
    /// List what waits on you: asks (`--all` for answered ones too), then
    /// runs that may go on after your limit and interrupted runs.
    List {
        #[arg(long)]
        all: bool,
    },
    /// Show one ask in full.
    Show { id: u64 },
    /// Answer an ask, then print what its run does until it ends or waits
    /// for you again (through a wait for your subscription's limit too).
    Resolve {
        id: u64,
        answer: Answer,
        /// Run this command instead of the one asked; it's checked again.
        #[arg(long)]
        command: Option<String>,
        /// Say why, with `deny`: the bot reads it as its call's result. Of
        /// whether a card is done, what's missing: it's written on the card
        /// as your message, and its bot works on.
        #[arg(long, value_name = "WORDS")]
        say: Option<String>,
    },
    /// Answer a bot's question, with one of its choices or in your own
    /// words, then print what its run does as `resolve` does.
    Answer {
        id: u64,
        /// Your answer in your own words.
        #[arg(required_unless_present = "choice", conflicts_with = "choice")]
        words: Option<String>,
        /// One of its choices, by the number `show` has before it.
        #[arg(long, value_name = "NUMBER")]
        choice: Option<u32>,
    },
    /// Print the text a skill change, or a file a bot asks to write, would
    /// have.
    Text { id: u64 },
    /// Replace the text a skill change would write with a file's (`-`:
    /// standard input), checked as the bot's was; it still waits for your
    /// answer.
    Edit { id: u64, file: PathBuf },
}

/// The five answers to a permission ask (spec §8.4). A budget ask takes
/// `once` (go on) or `deny` (stop the run), a trust ask `once` (apply the
/// change) or `deny` (keep the version in force), a run start `once` (start
/// the bot a bot asked for) or `deny` (start nothing). Whether a card is
/// done takes `once` (it is); if it isn't, `pixelbots card not-done` says why.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Answer {
    /// Allow this one call.
    Once,
    /// Allow it for the rest of this run.
    Run,
    /// Always allow it for this bot, on this Mac.
    Mac,
    /// Always allow it, shared with the team (a proposal to the bot's bot.toml).
    Team,
    /// Don't allow it.
    Deny,
}

impl From<Answer> for GrantScope {
    fn from(a: Answer) -> Self {
        match a {
            Answer::Once => Self::Once,
            Answer::Run => Self::Run,
            Answer::Mac => Self::Mac,
            Answer::Team => Self::Team,
            Answer::Deny => Self::Deny,
        }
    }
}

pub async fn approval(
    mut client: Client,
    factory: Option<String>,
    command: ApprovalCommand,
) -> anyhow::Result<()> {
    match command {
        ApprovalCommand::List { all } => {
            print(&waiting(&client, factory, all).await?);
        }
        ApprovalCommand::Show { id } => {
            let a: ApprovalInfo = client
                .call(method::APPROVAL_GET, ApprovalParams { factory, id })
                .await?;
            print(&show(&a));
        }
        ApprovalCommand::Resolve {
            id,
            answer,
            command,
            say,
        } => {
            let answer = ApprovalResolveParams {
                factory,
                id,
                answer: answer.into(),
                command,
                words: say,
            };
            resolve(&mut client, answer, std::io::stdout()).await?;
        }
        ApprovalCommand::Answer { id, words, choice } => {
            // clap takes one of the two.
            let words = || Said::Text(words.unwrap_or_default());
            let said = choice.map_or_else(words, Said::Choice);
            let answer = QuestionAnswerParams::new(factory, id, said);
            question::answer(&mut client, answer, std::io::stdout()).await?;
        }
        ApprovalCommand::Text { id } => {
            let text: ProposalText = client
                .call(method::PROPOSAL_GET, ApprovalParams { factory, id })
                .await?;
            // Bot-written: no escape codes reach a terminal (spec §16.8).
            print!("{}", printed(&text.content, Out::stdout()));
        }
        ApprovalCommand::Edit { id, file } => {
            let content = if file.as_os_str() == "-" {
                let mut text = String::new();
                std::io::stdin().read_to_string(&mut text)?;
                text
            } else {
                std::fs::read_to_string(&file)?
            };
            let a: ApprovalInfo = client
                .call(
                    method::PROPOSAL_EDIT,
                    ProposalEditParams {
                        factory,
                        id,
                        content,
                    },
                )
                .await?;
            print(&show(&a));
        }
    }
    Ok(())
}

/// How many of the newest runs are looked through for ones that wait on
/// you: the most the background service gives, besides the older ones that haven't ended.
const RUNS: u32 = 500;

/// What waits on you, a line each: the asks (`all`: answered ones too),
/// then the runs that may go on after your limit, those whose Claude Code
/// doesn't start, and the interrupted ones.
async fn waiting(
    client: &Client,
    factory: Option<String>,
    all: bool,
) -> anyhow::Result<Vec<String>> {
    let asks = asks(client, factory.clone(), all).await?;
    let runs = super::runs::fetch(client, factory, RUNS).await?;
    let mut lines: Vec<String> = asks.iter().map(line).collect();
    let runs = [may_go_on(&runs), not_starting(&runs), interrupted(&runs)];
    lines.extend(runs.into_iter().flatten().map(waiting_line));
    if lines.is_empty() {
        lines.push("nothing waits on you".into());
    }
    Ok(lines)
}

/// The asks (`all`: answered ones too).
async fn asks(
    client: &Client,
    factory: Option<String>,
    all: bool,
) -> anyhow::Result<Vec<ApprovalInfo>> {
    let params = ApprovalListParams {
        factory,
        all,
        limit: 100,
    };
    Ok(client.call(method::APPROVAL_LIST, params).await?)
}

/// The changes to the factory's files that wait for your yes, a line each
/// with how to give it: loading the factory again applies none of them. The
/// commands name the `factory` you named, as they'd need it too.
pub async fn held_files(client: &Client, factory: Option<String>) -> anyhow::Result<Vec<String>> {
    let of = factory.as_deref().map(|id| format!(" --factory {id}"));
    let of = of.unwrap_or_default();
    let asks = asks(client, factory, false).await?;
    let held = asks.iter().filter(|a| matches!(a.ask, Ask::Trust(_)));
    Ok(held
        .map(|a| {
            format!(
                "! {what}; that waits for your yes: `pixelbots approval show {id}{of}` shows it, \
                 `pixelbots approval resolve {id} once{of}` applies it",
                what = what(a),
                id = a.id
            )
        })
        .collect())
}

/// Answer an ask, then print what the run that waited does, as `say`
/// would have: until it ends or waits for you again.
async fn resolve(
    client: &mut Client,
    answer: ApprovalResolveParams,
    mut out: impl Write,
) -> anyhow::Result<()> {
    let factory = answer.factory.clone();
    // Subscribed first, so nothing the run does in answer is missed.
    let mut notes = super::chat::subscribed(client, factory.clone()).await?;
    let a: ApprovalInfo = client.call(method::APPROVAL_RESOLVE, answer).await?;
    writeln!(out, "approval {} is {}", a.id, a.status)?;
    // The run a card's work ended with doesn't go on.
    let run = a.run.filter(|_| !matches!(a.ask, Ask::Done(_)));
    if let Some(run) = run {
        follow(client, &mut notes, RunParams { factory, run }, out).await?;
    }
    Ok(())
}

/// Print what the run you let go on does, until it ends or waits for you
/// again.
async fn follow(
    client: &Client,
    notes: &mut Notes,
    run: RunParams,
    out: impl Write,
) -> anyhow::Result<()> {
    let detail: RunDetail = client.call(method::RUN_GET, run).await?;
    let mut printer = Printer::to(out).only(&detail.run.channel);
    super::chat::follow(notes, &mut printer, detail.run.id).await
}

/// One line per approval: id, status, who asks, what. Bot-written text is
/// cleaned of terminal escapes (spec §16.8).
pub fn line(a: &ApprovalInfo) -> String {
    let run = a.run.map(|n| format!(" (run #{n})")).unwrap_or_default();
    format!(
        "{:>4}  {:<8}  {}{run}: {}",
        a.id,
        a.status,
        clean(&a.requested_by),
        what(a)
    )
}

/// One ask in full, a line each; bot-written text is cleaned as in
/// [`line`].
fn show(a: &ApprovalInfo) -> Vec<String> {
    let mut out = vec![line(a)];
    if let Ask::Permission(p) = &a.ask {
        if let Some(reason) = &p.reason {
            out.push(format!("  reason:  {}", clean(reason)));
        }
        match &p.target {
            AskTarget::Command {
                line,
                asking,
                cwd,
                given,
            } => {
                out.push(format!("  in:      {}", clean(cwd)));
                if !asking.is_empty() {
                    out.push(format!("  asking:  {}", clean(&asking.join(" · "))));
                }
                if !given.is_empty() {
                    out.push(format!("  given:   {}", given_words(line, given)));
                }
            }
            AskTarget::Card {
                project,
                description,
                labels,
                priority,
                ready,
                ..
            } => {
                let board = clean(project);
                let bot = clean(&a.requested_by);
                match ready {
                    None => out.push(format!("  board:   {board} (in Backlog, as {bot})")),
                    Some(r) => {
                        out.push(format!("  board:   {board} (in Ready, as {bot})"));
                        out.push(format!("  for:     {}", clean(&r.assignee)));
                        out.push(format!("  starts:  {}", clean(&r.starts)));
                    }
                }
                if !description.is_empty() {
                    out.push(format!("  says:    {}", set_in(description)));
                }
                if !labels.is_empty() {
                    out.push(format!("  labels:  {}", clean(&labels.join(", "))));
                }
                if let Some(priority) = priority {
                    out.push(format!("  priority: {}", priority.as_str()));
                }
            }
            AskTarget::Comment { text, .. } => {
                out.push(format!("  comment: {}", set_in(text)));
            }
            AskTarget::Tool { arguments, .. } => {
                out.push(format!("  with:    {}", clean(arguments)));
            }
            AskTarget::Move(m) => out.extend(moved(m, &a.requested_by)),
            AskTarget::Edit(e) => out.extend(edited(e, a)),
            AskTarget::File { write: Some(w), .. } => {
                out.push(format!("  writes:  {}", write_words(w)));
                out.extend(diff(&w.diff, w.more, &whole_text(a.id)));
            }
            AskTarget::File {
                op: FileOp::Write, ..
            } => out.push("  writes:  Pixelbots can't show what it changes; read the file".into()),
            AskTarget::File { .. } => {}
        }
        if let Keep::Rules(rules) = &p.keep {
            out.push(format!("  keeps:   {}", clean(&rules.join(", "))));
            let covers = if_kept(&a.requested_by, p);
            out.extend(covers.map(|covers| format!("  if kept: {covers}")));
        }
    }
    match &a.ask {
        Ask::SkillChange(s) => out.extend(proposed(a.id, &s.into())),
        Ask::Brief(b) => out.extend(proposed(a.id, &b.into())),
        Ask::Term(t) => out.extend(proposed(a.id, &t.into())),
        Ask::Decision(d) => out.extend(proposed(a.id, &d.into())),
        Ask::McpTools(m) => out.extend(mcp_tools(m)),
        Ask::Mention(m) => {
            out.push(format!("  says:    {}", set_in(&m.text)));
            out.extend(m.tainted.then(|| OUTSIDE.into()));
        }
        Ask::RunStart(r) => out.extend(run_start(r, a.status)),
        Ask::Trust(t) => out.extend(trust(t)),
        Ask::Done(d) => out.extend(done::finished(d)),
        Ask::Question(q) => out.extend(question::asked(q, a.said.as_ref())),
        Ask::Plan(p) => out.extend(plan::plan(p)),
        Ask::ProjectChange(c) => out.extend(plan::change(c)),
        Ask::NewBot(b) => out.extend(plan::new_bot_ask(b)),
        Ask::BotChange(c) => out.extend(plan::bot_change(c)),
        Ask::ReadCode(_) => out.push(format!("  {READS_ONLY}")),
        Ask::Permission(_) | Ask::Budget(_) | Ask::Proposal(_) | Ask::Gate(_) => {}
    }
    out.push(answers_line(a.id, &a.ask));
    if let Some(answer) = a.answer {
        out.push(format!("  answered: {answer}"));
    }
    out
}

fn trust(t: &TrustAsk) -> Vec<String> {
    let mut out = Vec::new();
    if t.stale {
        out.push("  stale:   it changed again since; trusting it is refused".into());
    } else if t.diff.is_empty() {
        out.push("  diff:    Pixelbots can't show what changed; read the file".into());
    }
    out.extend(diff(&t.diff, t.more, "read them in the file"));
    out
}

/// Words of more than one line, cleaned, with each line after the first
/// set in under it: none can pass for a line of the ask's own.
fn set_in(text: &str) -> String {
    let next = format!("\n{}", " ".repeat(SET_IN));
    clean(text.trim_end()).replace('\n', &next)
}

/// Print an ask's lines. On a terminal, the rest of one that's too long
/// for it is set in too: at the edge, it would read like Pixelbots’.
fn print(lines: &[String]) {
    let wide = super::terminal_columns();
    for line in lines {
        println!("{}", fitted(line, wide));
    }
}

fn fitted(line: &str, wide: Option<usize>) -> Cow<'_, str> {
    wide.map_or(line.into(), |wide| hung(line, wide, SET_IN).into())
}

/// The board an ask is about, and as whom: `web (as qa)`.
fn on_board(project: &str, bot: &str) -> String {
    format!("  board:   {} (as {})", clean(project), clean(bot))
}

/// A move a bot asks for: the card whole, then what it starts, if it
/// starts work.
fn moved(m: &MoveAsk, bot: &str) -> Vec<String> {
    let mut out = vec![on_board(&m.project, bot)];
    let whom = m.assignee.as_ref().map_or("nobody", Actor::name);
    out.push(format!("  for:     {}", clean(whom)));
    if !m.description.is_empty() {
        out.push(format!("  says:    {}", set_in(&m.description)));
    }
    if !m.labels.is_empty() {
        out.push(format!("  labels:  {}", clean(&m.labels.join(", "))));
    }
    out.push(format!("  priority: {}", m.priority));
    if let Some(who) = starts_who(m) {
        out.push(format!("  starts:  {who}"));
        let each = m.starts.iter();
        out.extend(each.map(|s| format!("           {}", set_in(&start_words(s, m.card)))));
    }
    if starts_tainted(m) {
        out.push(format!("  trust:   {CARD_FROM_OUTSIDE}"));
    }
    out
}

/// An edit a bot asks for: each field it changes and what it was, the
/// description as a diff.
fn edited(e: &EditAsk, a: &ApprovalInfo) -> Vec<String> {
    let mut out = vec![on_board(&e.project, &a.requested_by)];
    for change in changes(e) {
        let name = format!("{}:", change.field);
        let now = clean(&change.now).replace('\n', " ");
        out.push(format!("  {name:<8} {now}"));
        out.push(format!(
            "    was:   {}",
            clean(&change.was).replace('\n', " ")
        ));
    }
    if let Some(w) = &e.description {
        out.push(format!("  description: {}", description_words(w)));
        out.extend(diff(&w.diff, w.more, &whole_text(a.id)));
    }
    out
}

/// Said of what a run wrote after reading untrusted content (spec §16.1).
const OUTSIDE: &str = "  trust:   the run that wrote it had read content from outside";

/// A bot's request for work: the message the other bot would read, whole,
/// what makes a yes fail while it waits for one, then what would start.
fn run_start(r: &RunStartAsk, status: ApprovalStatus) -> Vec<String> {
    let mut out = vec![format!("  says:    {}", set_in(&r.text))];
    if status == ApprovalStatus::Pending {
        let mut sign = "! ";
        for line in start_warning(r) {
            out.push(format!("  {sign}{line}"));
            sign = "  ";
        }
    }
    let model = r.model.as_deref().map_or("its default model".into(), clean);
    let project = r.project.as_deref().map(|p| format!(", for {}", clean(p)));
    out.push(format!(
        "  starts:  {} on {model}{}",
        clean(&r.bot),
        project.unwrap_or_default()
    ));
    out.extend(works_in(r).map(|folder| format!("  in:      {folder}")));
    out.extend(r.tainted.then(|| OUTSIDE.into()));
    out
}

/// An ask about an MCP server: its entry, then each tool with all the
/// model would be shown of it (its description and its input schema),
/// cleaned and set in: the server wrote them.
fn mcp_tools(m: &forge_proto::McpToolsAsk) -> Vec<String> {
    let mut out = vec![format!(
        "  server:  {} ({})",
        clean(&m.server),
        clean(&m.reach)
    )];
    out.extend(
        m.settings
            .iter()
            .map(|s| format!("           {}", clean(s))),
    );
    for tool in &m.tools {
        let state = if tool.changed { "changed" } else { "new" };
        out.push(format!("  tool:    {} ({state})", clean(&tool.name)));
        out.push(format!("           {}", set_in(&tool.description)));
        out.push(format!("  schema:  {}", set_in(&tool.schema)));
    }
    out
}

/// The answers `pixelbots approval resolve` takes for ask `id`, by the scope
/// you name: a permission ask's as they are, anyone else's with what each
/// does. One a rule can't keep says why. A question has a command of its own.
fn answers_line(id: u64, ask: &Ask) -> String {
    if let Ask::Question(q) = ask {
        return question::answers_line(id, q);
    }
    let permission = matches!(ask, Ask::Permission(_));
    let all = answers(ask);
    let offered: Vec<String> = all
        .iter()
        .filter_map(|a| match a.act {
            Act::Answer(scope) if permission => Some(scope.as_str().to_string()),
            Act::Answer(scope) => {
                let does: Vec<&str> = std::iter::once(&*a.label)
                    .chain(a.also.iter().map(String::as_str))
                    .collect();
                Some(format!("{} ({})", scope.as_str(), does.join("; ")))
            }
            Act::Edit | Act::SayWhatsMissing | Act::Pick(_) | Act::InWords => None,
        })
        .collect();
    let answers = offered.join(" · ");
    if answers.is_empty() {
        return "  answers: none that you can give here now".into();
    }
    match ask {
        Ask::Permission(PermissionAsk {
            keep: Keep::OnlyOnce(why),
            ..
        }) => format!("  answers: {answers} ({})", clean(why)),
        _ => format!("  answers: {answers}"),
    }
}

/// A proposed text's lines: the file, why, why accepting it is refused if
/// it is, its diff, and how to edit it in a file first.
fn proposed(id: u64, p: &Proposed<'_>) -> Vec<String> {
    let (stale, edited) = match p.kind {
        ProposedKind::SkillChange => (
            "the file changed since; accepting it is refused",
            "skill.md",
        ),
        ProposedKind::Brief => (
            "a file has its name now; accepting it is refused",
            "brief.md",
        ),
        ProposedKind::Term => (
            "the glossary can't take its row now; accepting it is refused",
            "meaning.txt",
        ),
        ProposedKind::Decision => (
            "a decision has its name now; accepting it is refused",
            "decision.md",
        ),
    };
    let tainted = if p.tainted {
        " (from a run that read content from outside)"
    } else {
        ""
    };
    let mut out = vec![
        format!("  file:    {}{tainted}", clean(p.file)),
        format!("  reason:  {}", clean(p.reason)),
    ];
    out.extend(p.stale.then(|| format!("  stale:   {stale}")));
    out.extend(diff(p.diff, p.more, &whole_text(id)));
    out.push(format!(
        "  edit:    pixelbots approval text {id} > {edited}; then pixelbots approval edit {id} {edited}"
    ));
    out
}

/// What changes in a file, a line each, cleaned; then how many more
/// changed lines there are, and `where_`.
fn diff(lines: &[DiffLine], more: u32, where_: &str) -> Vec<String> {
    if lines.is_empty() && more == 0 {
        return Vec::new();
    }
    let mut out = vec!["  diff:".to_string()];
    for line in lines {
        let text = clean(&line.text);
        out.push(match line.kind {
            DiffKind::Added => format!("  {:>5} + {text}", line.line),
            DiffKind::Removed => format!("  {:>5} - {text}", line.line),
            DiffKind::Kept => format!("  {:>5}   {text}", line.line),
            DiffKind::Gap => format!("        ⋯ {} unchanged", line.line),
        });
    }
    if more > 0 {
        let s = if more == 1 { "" } else { "s" };
        out.push(format!("        ⋯ {more} more changed line{s}: {where_}"));
    }
    out
}

#[cfg(test)]
mod tests;
