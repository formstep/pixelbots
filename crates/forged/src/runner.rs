//! Running a bot's command (spec §8.2).
//!
//! Forge never hands a command to a shell. The parsed command line is run
//! here: each command's argv directly, in the run's workspace, in its own
//! process group, with stdin closed, no terminal, only the environment it is
//! given plus `CI=1`, a time limit and a cap on the output kept. Pipes and
//! redirects are set up by Forge; `&&`, `||` and `;` follow the shell's
//! rules. Stopping a command (time out, cancel) is SIGTERM to all it
//! started, in whatever group, then SIGKILL five seconds later to whoever is
//! left, though the command itself has ended (`platform::process::started`).
//! What couldn't be ended is said in the output.
//!
//! Permission checks happen before this; redirect targets are checked here
//! against the workspace like any other path.

use crate::git::{self, Snapshot};
use crate::platform::process;
use crate::platform::process::started::{self, Left, Survivor, watched::Watched};
use crate::platform::sandbox::{Plants, Sandbox};
use crate::workspace::{PathError, Workspace};
use forge_core::command::{CommandLine, Op, RedirectKind, Segment};
use forge_core::descriptors::unshared;
use forge_core::git::{Destructive, GitCommand, RefAtRisk, classify, is_git};
use forge_core::redact::Redactor;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{PipeReader, PipeWriter};
use std::os::fd::OwnedFd;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::unix::pipe::Receiver;
use tokio::process::{Child, Command};
use tokio::time::{Instant, timeout, timeout_at};
use tokio_util::sync::CancellationToken;

/// How long a stopped command gets between SIGTERM and SIGKILL.
pub const KILL_GRACE: Duration = Duration::from_secs(5);
/// The most output kept: the first 4 MB and the last 1 MB.
const KEEP_HEAD: usize = 4 * 1024 * 1024;
const KEEP_TAIL: usize = 1024 * 1024;
/// How long output may keep coming after the commands exited, from
/// something they left running, before that is stopped too.
const DRAIN_GRACE: Duration = Duration::from_secs(2);

/// A command line to run.
#[derive(Debug)]
pub struct Job<'a> {
    pub line: &'a CommandLine,
    pub workspace: &'a Workspace,
    /// The real path of the folder to run in, inside the workspace.
    pub cwd: PathBuf,
    /// The whole environment the commands get; `CI=1` is added.
    pub env: Vec<(String, String)>,
    /// The environment Forge's own git runs in, around the commands: its
    /// settings forced as for them, and never a hook, whatever the bot's
    /// `hooks` says (spec §8.6).
    pub git_env: Vec<(String, String)>,
    /// What the commands run in, if this run's do (spec §8.6).
    pub sandbox: Option<&'a Sandbox>,
    pub timeout: Duration,
    /// Cancelled when the run is stopped.
    pub stop: CancellationToken,
    /// Snapshot names start with this; one is saved around every git
    /// command that may change the repository, and kept if it lost
    /// something (spec §8.6).
    pub snapshot_prefix: String,
    /// A snapshot names its command without them: it's stored, shown and
    /// written into the snapshot's commit (spec §16.2).
    pub secrets: &'a Redactor,
    /// For each command of the line, in order, the secrets it's given:
    /// added to its environment only (spec §16.2). Missing means none.
    pub granted: Vec<Vec<(String, String)>>,
}

/// How a command line ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    /// The last command that ran exited with this code.
    Exited(i32),
    /// The last command that ran was killed by this signal.
    Signalled(i32),
    TimedOut(Duration),
    Stopped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    pub ending: Ending,
    /// stdout and stderr together, as written; at most 5 MB of it.
    pub output: String,
    /// The snapshots kept of what git commands lost.
    pub snapshots: Vec<Snapshot>,
    /// The refs it moved (ADR 13).
    pub moves: git::Moves,
}

/// Why a command line didn't start.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("redirect: {0}")]
    Path(#[from] PathError),
    #[error("the output pipe can't be made: {0}")]
    Io(#[from] std::io::Error),
    /// Something git would obey was planted in the folder and couldn't be
    /// taken out ([`Plants`]): nothing more runs there.
    #[error("{0}")]
    Planted(String),
    /// A secret runs across what's always shown of it, found since it was
    /// checked: it would be told by what runs and is shown.
    #[error(
        "a secret runs across the command's `;`, `|`, `&&`, `||`, a redirect or a program's name"
    )]
    Crosses,
}

/// Check every redirect in a line that runs in `cwd` against the workspace.
pub fn check_line(ws: &Workspace, line: &CommandLine, cwd: &Path) -> Result<(), PathError> {
    let from = ws.starting_at(cwd);
    line.segments
        .iter()
        .try_for_each(|seg| check_redirects(&from, seg))
}

/// Check the files and folders the line's git commands open themselves,
/// before anything runs (see `check_files`): from the folder they run in.
/// Just before each pipeline runs, they're checked again, from the
/// repository's top folder too.
pub fn check_git_files(line: &CommandLine, ws: &Workspace, cwd: &Path) -> Result<(), String> {
    pipelines(line)
        .iter()
        .try_for_each(|(_, pipeline)| check_files(pipeline, ws, &[cwd]))
}

/// Run a command line to its end.
pub async fn run(job: Job<'_>) -> Result<Finished, RunError> {
    let pipelines = pipelines(job.line);
    // Check every redirect before anything runs: again, in case the
    // workspace changed since the line was prepared.
    check_line(job.workspace, job.line, &job.cwd)?;
    let shown = job.line.shown_all(job.secrets);
    if shown.crosses {
        return Err(RunError::Crosses);
    }
    let (reader, writer) = unshared(std::io::pipe)?;
    let reader = Receiver::from_owned_fd(OwnedFd::from(reader))?;
    let captured = Arc::new(Mutex::new(Captured::default()));
    let reading = tokio::spawn(capture(reader, Arc::clone(&captured)));

    let deadline = Instant::now() + job.timeout;
    let mut groups = Vec::new();
    let mut status = 0;
    let mut ending = None;
    let mut snapshots = Vec::new();
    let mut pending = 0;
    let plants = job.sandbox.map(Sandbox::plants);
    // What a process that outlived the run's last command planted since:
    // out before Forge's git looks, as `ready` does.
    let before = take_out(plants.as_ref()).await.transpose();
    let before = before.map_err(RunError::Planted)?.unwrap_or_default();
    note(&writer, &before).await;
    // Which refs the line moves, whatever its words: read as Forge's git
    // reads, once what was planted is out.
    let tips = tips(&job).await;
    let mut unsettled = false;
    // Where each pipeline's first command is in the line.
    let mut place = 0;
    for (op, segments) in pipelines {
        let first = place;
        place += segments.len();
        let runs = match op {
            None | Some(Op::Seq | Op::Pipe) => true,
            Some(Op::And) => status == 0,
            Some(Op::Or) => status != 0,
        };
        if !runs {
            continue;
        }
        let named = &shown.commands[first..place];
        let watching = match ready(&job, &segments, named, &mut pending).await {
            Ok(watching) => watching,
            Err(why) => {
                note(&writer, &format!("forge: {why}, so it wasn't run\n")).await;
                status = 1;
                ending = None;
                continue;
            }
        };
        if let Some(watching) = &watching {
            for line in &watching.notes {
                note(&writer, line).await;
            }
        }
        let ran = run_pipeline(&job, first, segments, &writer, deadline, &mut groups).await;
        // Before Forge's git looks, and before anything else runs.
        let planted = match take_out(plants.as_ref()).await.transpose() {
            Ok(planted) => planted.unwrap_or_default(),
            Err(said) => {
                snapshots.extend(stuck(&writer, watching, &said).await);
                // What it left may still move refs: no git looks again.
                unsettled = true;
                status = 1;
                ending = ran.err();
                break;
            }
        };
        note(&writer, &planted).await;
        if let Some(watching) = watching {
            let (snapshot, notes) = watching.after(&job.git_env, ran.is_err()).await;
            for line in notes {
                note(&writer, &line).await;
            }
            snapshots.extend(snapshot);
        }
        if !planted.is_empty() {
            status = 1;
            ending = ran.err();
            break;
        }
        match ran {
            Ok(Exit::Code(code)) => status = code,
            Ok(Exit::Signal(signal)) => {
                status = 128 + signal;
                ending = Some(Ending::Signalled(signal));
                continue;
            }
            Err(stopped) => {
                ending = Some(stopped);
                break;
            }
        }
        ending = None;
    }
    let moves = moved(&job, tips, unsettled).await;
    drop(writer);
    drain(reading, &groups).await;
    let output = captured.lock().expect("captured output lock").text();
    Ok(Finished {
        ending: ending.unwrap_or(Ending::Exited(status)),
        output,
        snapshots,
        moves,
    })
}

/// Where Forge's own git runs: for a sandboxed bot, at the run's root,
/// never where the bot chose to run, which may be a repository it planted
/// (spec §8.6).
fn forge_git_at<'a>(job: &'a Job<'_>) -> &'a Path {
    job.sandbox
        .map_or(job.cwd.as_path(), |_| job.workspace.root())
}

/// The refs of the run's repository; none outside one, nor for a line
/// that can't move them, whoever else does (ADR 13).
async fn tips(job: &Job<'_>) -> Option<(PathBuf, Result<git::Tips, String>)> {
    if job.sandbox.is_some_and(|s| !s.moves_refs()) {
        return None;
    }
    let top = git::top(forge_git_at(job), &job.git_env).await?;
    let tips = git::Tips::of(&top, &job.git_env).await;
    Some((top, tips))
}

/// The refs a line moved, from where they were before it (ADR 13).
async fn moved(
    job: &Job<'_>,
    before: Option<(PathBuf, Result<git::Tips, String>)>,
    unsettled: bool,
) -> git::Moves {
    let Some((top, before)) = before else {
        return git::Moves::default();
    };
    match (before, unsettled) {
        (Ok(before), false) => match git::Tips::of(&top, &job.git_env).await {
            Ok(after) => git::Moves::Known(after.moved_since(&before)),
            Err(_) => git::Moves::Unknown,
        },
        _ => git::Moves::Unknown,
    }
}

/// Wait for the output to end: when every process holding the pipe has
/// exited. What's left in the commands' groups is killed if it takes long.
/// One that left its group can hold it forever: then the pipe is closed
/// under it, and its next write fails.
async fn drain<T>(mut reading: tokio::task::JoinHandle<T>, groups: &[u32]) {
    if timeout(DRAIN_GRACE, &mut reading).await.is_err() {
        if let Err(why) = started::kill_left_in(groups).await {
            tracing::warn!(error = %why, "what a command left in its groups wasn't killed");
        }
        if timeout(DRAIN_GRACE, &mut reading).await.is_err() {
            reading.abort();
            // Wait for the reader to be dropped, which closes the pipe.
            let _ = reading.await;
        }
    }
}

/// What was planted, moved out ([`Plants::take_out`]), off the runtime's
/// threads: a command decides how much there is to read.
pub async fn take_out(plants: Option<&Arc<Plants>>) -> Option<Result<String, String>> {
    let plants = Arc::clone(plants?);
    let taken = tokio::task::spawn_blocking(move || plants.take_out()).await;
    Some(taken.unwrap_or_else(|_| Err("forge: the folder's check failed".into())))
}

/// Get a pipeline ready to run: the files its git commands open checked
/// again, since an earlier command of the line can have made a symlink
/// since the line was checked, then, if a git command in it may change the
/// repository, its refs recorded and kept (see `git::Pending`). If either
/// fails, the pipeline doesn't run.
async fn ready(
    job: &Job<'_>,
    segments: &[&Segment],
    named: &[String],
    pending: &mut usize,
) -> Result<Option<git::Pending>, String> {
    let at = forge_git_at(job);
    let top = if segments.iter().any(|seg| is_git(seg.command())) {
        if job.sandbox.is_some()
            && let Some(inner) = inner_repository(&job.cwd, job.workspace.root())
        {
            return Err(format!(
                "`{}` is a repository inside the run's folder, and a sandboxed bot runs git only \
                 in the run's own",
                job.workspace.relative(&inner)
            ));
        }
        git::top(at, &job.git_env).await
    } else {
        None
    };
    let from: Vec<&Path> = std::iter::once(job.cwd.as_path())
        .chain(top.as_deref())
        .collect();
    check_files(segments, job.workspace, &from)?;
    let mut plan = git::Plan::default();
    for (seg, shown) in segments.iter().zip(named) {
        if !is_git(seg.command()) {
            continue;
        }
        let Ok(command) = classify(seg.command()) else {
            continue;
        };
        if command.only_reads && command.destructive.is_none() {
            continue;
        }
        if let Some(unforced) = command.unforced
            && git::refuses_by(&job.git_env, unforced)
        {
            return Err(unforced.refusal(shown.clone()).to_string());
        }
        plan.add(shown.clone(), loses(job, at, command).await?);
    }
    if plan.is_empty() {
        return Ok(None);
    }
    *pending += 1;
    let name = format!("{}-{pending}", job.snapshot_prefix);
    git::Pending::before(at, &job.git_env, &plan, &name)
        .await
        .map_err(|e| format!("no snapshot could be saved before `{}` ({e})", plan.shown()))
}

/// What a git command can lose, if anything: as its words say, and for a
/// fetch, as the refspecs in your config make it (`forge_core::git::Fetch`).
async fn loses(
    job: &Job<'_>,
    at: &Path,
    command: GitCommand,
) -> Result<Option<(Destructive, Vec<RefAtRisk>)>, String> {
    let (mut kind, mut refs) = (command.destructive, command.at_risk);
    if let Some(fetch) = command.fetch {
        let config = git::fetch_config(at, &job.git_env)
            .await
            .map_err(|e| format!("your git config can't be read ({e})"))?;
        let moved = fetch.configured(&config).map_err(|why| why.to_string())?;
        if !moved.is_empty() {
            kind.get_or_insert(Destructive::DeleteRef);
            refs.extend(moved);
        }
    }
    Ok(kind.map(|kind| (kind, refs)))
}

/// The folder from `cwd` up to `root`, not `root` itself, that git would
/// take for a repository's: one holding a `.git`, or a `HEAD` that isn't a
/// folder, in any case. Read by name, without running git there; one that
/// can't be read counts.
fn inner_repository(cwd: &Path, root: &Path) -> Option<PathBuf> {
    let found = cwd
        .ancestors()
        .take_while(|dir| *dir != root && dir.starts_with(root));
    found.into_iter().find_map(|dir| {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Some(dir.to_path_buf());
        };
        let repository = entries.into_iter().any(|entry| {
            let Ok(entry) = entry else { return true };
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            name.eq_ignore_ascii_case(".git") || (name.eq_ignore_ascii_case("HEAD") && !folder)
        });
        repository.then(|| dir.to_path_buf())
    })
}

/// The files and folders git commands open themselves (`commit -F msg`,
/// `hash-object -w x`, `apply p.diff`, `init sub`), checked on disk as a
/// file tool's path is, from each folder in `from` (the first is the one
/// the command runs in): a symlink can't lead outside the workspace, into
/// `.git` or into the factory. git opens most from the folder it runs in,
/// but some from the repository's top folder (`notes add -F`, `commit-tree
/// -F`, `blame -S`, `bisect replay`), so the runner checks every one from
/// both. A repository a command names (`fetch origin`, `push ../x`) is
/// read from the folder it runs in only: from the top, a remote's name in
/// a project inside a larger repository would be outside the workspace. A
/// git command that opens files runs on its own: a pipeline's commands
/// start together, so another of them could make a symlink after the
/// check.
fn check_files(pipeline: &[&Segment], ws: &Workspace, from: &[&Path]) -> Result<(), String> {
    for seg in pipeline {
        if !is_git(seg.command()) {
            continue;
        }
        let Ok(git) = classify(seg.command()) else {
            continue;
        };
        // For the bot that wrote it: its tool's result is cleared of secrets
        // as all of them are.
        let shown = seg.words.join(" ");
        if !git.files.is_empty() && pipeline.len() > 1 {
            return Err(format!(
                "`{shown}` opens files itself, so it runs on its own, not in a pipeline"
            ));
        }
        let checked = |folder: &Path, name: &String| {
            // The folder git runs in, or the workspace's own, spelled another
            // way (`././.`): as a repository that's the run's own, which
            // `git push` could then lose a branch of.
            let named = folder.join(name);
            let own = [folder, ws.root()];
            let resolved = if own.iter().any(|at| named.components().eq(at.components())) {
                Err(PathError::Invalid(name.clone()))
            } else {
                ws.starting_at(folder).resolve_new(name)
            };
            resolved
                .map(drop)
                .map_err(|why| format!("`{shown}`: {why}"))
        };
        for folder in from {
            git.files
                .iter()
                .try_for_each(|file| checked(folder, file))?;
        }
        if let Some(here) = from.first() {
            git.repositories
                .iter()
                .try_for_each(|repo| checked(here, repo))?;
        }
    }
    Ok(())
}

/// How one pipeline ended.
enum Exit {
    Code(i32),
    Signal(i32),
}

/// Split a command line into pipelines, each with the operator before it.
fn pipelines(line: &CommandLine) -> Vec<(Option<Op>, Vec<&Segment>)> {
    let mut out: Vec<(Option<Op>, Vec<&Segment>)> = Vec::new();
    let mut before = None;
    let mut current = Vec::new();
    for seg in &line.segments {
        current.push(seg);
        if seg.then != Some(Op::Pipe) {
            out.push((before, std::mem::take(&mut current)));
            before = seg.then;
        }
    }
    out
}

fn check_redirects(ws: &Workspace, seg: &Segment) -> Result<(), PathError> {
    for r in &seg.redirects {
        match r.kind {
            RedirectKind::In => {
                ws.open_read(&r.target)?;
            }
            RedirectKind::Out
            | RedirectKind::Append
            | RedirectKind::Err
            | RedirectKind::ErrAppend => {
                ws.resolve_new(&r.target)?;
            }
            RedirectKind::ErrToOut => {}
        }
    }
    Ok(())
}

/// Where a command's output goes.
enum Target {
    Pipe(PipeWriter),
    File(File),
}

impl Target {
    fn try_clone(&self) -> std::io::Result<Self> {
        Ok(match self {
            Self::Pipe(p) => Self::Pipe(p.try_clone()?),
            Self::File(f) => Self::File(f.try_clone()?),
        })
    }
}

impl From<Target> for Stdio {
    fn from(t: Target) -> Self {
        match t {
            Target::Pipe(p) => p.into(),
            Target::File(f) => f.into(),
        }
    }
}

/// Start every command of a pipeline and wait for them. A command that
/// can't start says so in the output and counts as exit code 127, as in a
/// shell.
async fn run_pipeline(
    job: &Job<'_>,
    first: usize,
    segments: Vec<&Segment>,
    capture: &PipeWriter,
    deadline: Instant,
    groups: &mut Vec<u32>,
) -> Result<Exit, Ending> {
    let mut children: Vec<Child> = Vec::new();
    let mut next_stdin: Option<PipeReader> = None;
    let mut last_failed = false;
    let count = segments.len();
    for (i, seg) in segments.into_iter().enumerate() {
        let last = i + 1 == count;
        let spawned = spawn(job, first + i, seg, capture, next_stdin.take(), last);
        match spawned {
            Ok((child, stdin_for_next)) => {
                if let Some(pgid) = child.id() {
                    groups.push(pgid);
                }
                children.push(child);
                next_stdin = stdin_for_next;
                last_failed = false;
            }
            Err(why) => {
                note(capture, &format!("forge: {why}\n")).await;
                last_failed = true;
            }
        }
    }
    drop(next_stdin);

    let mut watched = Watched::new(&unwaited(&children));
    let waited = tokio::select! {
        statuses = timeout_at(deadline, wait(&mut children, &mut watched)) => statuses.ok(),
        () = job.stop.cancelled() => None,
    };
    let Some(statuses) = waited else {
        if let Some(left) = stop(watched, &mut children).await {
            note(capture, &left).await;
        }
        return Err(if job.stop.is_cancelled() {
            Ending::Stopped
        } else {
            Ending::TimedOut(job.timeout)
        });
    };
    if last_failed {
        return Ok(Exit::Code(127));
    }
    match statuses.last() {
        Some(Ok(status)) => Ok(exit(*status)),
        Some(Err(_)) | None => Ok(Exit::Code(127)),
    }
}

/// Those that weren't waited for yet: their numbers are still theirs.
fn unwaited(children: &[Child]) -> Vec<u32> {
    children.iter().filter_map(Child::id).collect()
}

/// Wait for every command, with a look now and then at what they started.
async fn wait(children: &mut [Child], watched: &mut Watched) -> Vec<std::io::Result<ExitStatus>> {
    let mut statuses = Vec::with_capacity(children.len());
    while let Some(child) = children.get_mut(statuses.len()) {
        tokio::select! {
            biased;
            status = child.wait() => statuses.push(status),
            look = watched.look() => watched.saw(look, &unwaited(children)),
        }
    }
    statuses
}

fn exit(status: ExitStatus) -> Exit {
    match (status.code(), status.signal()) {
        (Some(code), _) => Exit::Code(code),
        (None, Some(signal)) => Exit::Signal(signal),
        (None, None) => Exit::Code(1),
    }
}

/// How long an ended command is waited for: one that can't be ended would
/// hold the run forever.
const REAP_WITHIN: Duration = Duration::from_secs(1);

/// End the commands and all they started; what the bot is told if
/// something goes on.
async fn stop(watched: Watched, children: &mut [Child]) -> Option<String> {
    let left = watched.end(&unwaited(children), KILL_GRACE).await;
    let all = async {
        for c in children.iter_mut() {
            let _ = c.wait().await;
        }
    };
    let _ = timeout(REAP_WITHIN, all).await;
    told(&left)
}

/// A line that says what couldn't be ended, if anything.
fn told(left: &Left) -> Option<String> {
    match left {
        Left::Running(left) if left.is_empty() => None,
        Left::Running(left) => Some(format!(
            "forge: the command was stopped, but this couldn't be ended and still runs: {}\n",
            listed(left)
        )),
        Left::Unknown { why, found } => {
            let such_as = if found.is_empty() {
                String::new()
            } else {
                format!(", such as {}", listed(found))
            };
            Some(format!(
                "forge: the command was stopped, but Forge couldn't look for all it started \
                 ({why}), so something may still run{such_as}\n"
            ))
        }
    }
}

/// Processes by number and name: `41 (helper), 42`.
fn listed(processes: &[Survivor]) -> String {
    let each = processes.iter().map(|one| match &one.name {
        Some(name) => format!("{} ({name})", one.pid),
        None => one.pid.to_string(),
    });
    each.collect::<Vec<_>>().join(", ")
}

/// Start one command. Returns it and, if its output goes down a pipe to the
/// next command, that pipe's reading end.
fn spawn(
    job: &Job<'_>,
    place: usize,
    seg: &Segment,
    capture: &PipeWriter,
    stdin: Option<PipeReader>,
    last: bool,
) -> Result<(Child, Option<PipeReader>), String> {
    // What `env` would start, started here with its variables (spec §8.2).
    let (program, arguments) = seg.command().split_first().ok_or("an empty command")?;
    let io = |e: std::io::Error| format!("{program}: {e}");
    let mut next = None;
    let mut out = if last {
        Target::Pipe(capture.try_clone().map_err(io)?)
    } else {
        let (r, w) = unshared(std::io::pipe).map_err(io)?;
        next = Some(r);
        Target::Pipe(w)
    };
    let mut err = Target::Pipe(capture.try_clone().map_err(io)?);
    let mut input: Stdio = stdin.map_or_else(Stdio::null, Stdio::from);
    let from = job.workspace.starting_at(&job.cwd);
    for r in &seg.redirects {
        match r.kind {
            RedirectKind::In => {
                let (file, _) = from.open_read(&r.target).map_err(|e| e.to_string())?;
                input = file.into();
            }
            RedirectKind::Out | RedirectKind::Append => {
                out = Target::File(open_output(&from, &r.target, r.kind)?);
            }
            RedirectKind::Err | RedirectKind::ErrAppend => {
                err = Target::File(open_output(&from, &r.target, r.kind)?);
            }
            RedirectKind::ErrToOut => err = out.try_clone().map_err(io)?,
        }
    }

    let mut cmd = match job.sandbox {
        Some(_) if !installed(program, job) => return Err(not_found(program)),
        Some(sandbox) => sandbox.command(program),
        None => Command::new(program),
    };
    cmd.args(arguments)
        .current_dir(&job.cwd)
        .env_clear()
        .envs(job.env.iter().map(|(k, v)| (k, v)))
        .envs(seg.variables())
        .env("CI", "1")
        .envs(job.sandbox.map(|s| ("TMPDIR", s.temp())))
        .envs(
            job.granted
                .get(place)
                .into_iter()
                .flatten()
                .map(|(k, v)| (k, v)),
        )
        .stdin(input)
        .stdout(Stdio::from(out))
        .stderr(Stdio::from(err))
        .process_group(0)
        .kill_on_drop(true);
    let child = process::spawn(&mut cmd).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            not_found(program)
        } else {
            io(e)
        }
    })?;
    Ok((child, next))
}

fn not_found(program: &str) -> String {
    format!("command not found: {program}")
}

/// Whether `program` is there to run: started by the sandbox's own program,
/// a missing one would be that program's failure, not the line's.
fn installed(program: &str, job: &Job<'_>) -> bool {
    if program.contains('/') {
        return job.cwd.join(program).exists();
    }
    let path = job.env.iter().find(|(name, _)| name == "PATH");
    let folders = path.map(|(_, path)| std::env::split_paths(path));
    folders
        .into_iter()
        .flatten()
        .any(|folder| job.cwd.join(folder).join(program).exists())
}

/// Open a redirect's file: truncated for `>`, appended to for `>>`.
fn open_output(ws: &Workspace, target: &str, kind: RedirectKind) -> Result<File, String> {
    let opened = ws.open_write(target).map_err(|e| e.to_string())?;
    let file = opened.file;
    let appending = matches!(kind, RedirectKind::Append | RedirectKind::ErrAppend);
    let prepared = if appending {
        crate::platform::realpath::set_append(&file)
    } else {
        file.set_len(0)
    };
    prepared.map_err(|e| format!("{target}: {e}"))?;
    Ok(file)
}

/// The line stops: something was planted that couldn't be taken out, and
/// git may not run there now ([`Plants`]). What was saved before a git
/// write stays, as it was.
async fn stuck(
    writer: &PipeWriter,
    watching: Option<git::Pending>,
    said: &str,
) -> Option<Snapshot> {
    let kept = watching.map(git::Pending::whole);
    if let Some((_, line)) = &kept {
        note(writer, line).await;
    }
    note(writer, &format!("{}\n", said.trim_end())).await;
    kept.map(|(snapshot, _)| snapshot)
}

/// Write a line of Forge's own into the output, in order with what the
/// commands wrote. The pipe may be full: the write waits for room on a
/// blocking thread, so the task reading the pipe keeps running. If the
/// pipe is closed under it, the write fails and the line is lost.
async fn note(capture: &PipeWriter, text: &str) {
    use std::io::Write;
    let Ok(mut w) = capture.try_clone() else {
        return;
    };
    let text = text.to_string();
    let _ = tokio::task::spawn_blocking(move || w.write_all(text.as_bytes())).await;
}

/// The output kept: its start, and a rolling window of its end.
#[derive(Debug, Default)]
struct Captured {
    head: Vec<u8>,
    tail: VecDeque<u8>,
    dropped: u64,
}

impl Captured {
    fn push(&mut self, mut bytes: &[u8]) {
        let room = KEEP_HEAD.saturating_sub(self.head.len());
        let into_head = room.min(bytes.len());
        self.head.extend_from_slice(&bytes[..into_head]);
        bytes = &bytes[into_head..];
        self.tail.extend(bytes);
        let over = self.tail.len().saturating_sub(KEEP_TAIL);
        if over > 0 {
            self.tail.drain(..over);
            self.dropped += over as u64;
        }
    }

    fn text(&self) -> String {
        let mut bytes = self.head.clone();
        if self.dropped > 0 {
            bytes.extend_from_slice(
                format!("\n[… {} bytes of output not kept …]\n", self.dropped).as_bytes(),
            );
        }
        bytes.extend(self.tail.iter());
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

/// Read the output until every writer is gone, or until this is aborted,
/// which closes the pipe.
async fn capture(mut reader: Receiver, captured: Arc<Mutex<Captured>>) {
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match reader.read(&mut buf).await {
            Ok(0) | Err(_) => return,
            Ok(n) => captured
                .lock()
                .expect("captured output lock")
                .push(&buf[..n]),
        }
    }
}

#[cfg(test)]
mod tests;
