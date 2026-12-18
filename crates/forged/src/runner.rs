//! Running a bot's command (spec §8.2).
//!
//! Forge never hands a command to a shell. The parsed command line is run
//! here: each command's argv directly, in the run's workspace, in its own
//! process group, with stdin closed, no terminal, only the environment it is
//! given plus `CI=1`, a time limit and a cap on the output kept. Pipes and
//! redirects are set up by Forge; `&&`, `||` and `;` follow the shell's
//! rules. Stopping a command (time out, cancel) is SIGTERM to its groups,
//! then SIGKILL five seconds later.
//!
//! Permission checks happen before this; redirect targets are checked here
//! against the workspace like any other path.

use crate::git::{self, Snapshot};
use crate::platform::process::signal_group;
use crate::platform::sandbox::Sandbox;
use crate::workspace::{PathError, Workspace};
use forge_core::command::{CommandLine, Op, RedirectKind, Segment, shown_words};
use forge_core::git::{Destructive, GitCommand, RefAtRisk, classify, is_git};
use forge_core::redact::Redactor;
use nix::sys::signal::Signal;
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
}

/// Why a command line didn't start.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("redirect: {0}")]
    Path(#[from] PathError),
    #[error("the output pipe can't be made: {0}")]
    Io(#[from] std::io::Error),
}

/// Check every redirect in a line against the workspace.
pub fn check_line(ws: &Workspace, line: &CommandLine) -> Result<(), PathError> {
    line.segments
        .iter()
        .try_for_each(|seg| check_redirects(ws, seg))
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
    check_line(job.workspace, job.line)?;
    let (reader, writer) = std::io::pipe()?;
    let reader = Receiver::from_owned_fd(OwnedFd::from(reader))?;
    let captured = Arc::new(Mutex::new(Captured::default()));
    let mut reading = tokio::spawn(capture(reader, Arc::clone(&captured)));

    let deadline = Instant::now() + job.timeout;
    let mut groups = Vec::new();
    let mut status = 0;
    let mut ending = None;
    let mut snapshots = Vec::new();
    let mut pending = 0;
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
        let watching = match ready(&job, &segments, &mut pending).await {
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
        if let Some(watching) = watching {
            let (snapshot, notes) = watching.after(&job.env, ran.is_err()).await;
            for line in notes {
                note(&writer, &line).await;
            }
            snapshots.extend(snapshot);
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
    drop(writer);

    // Output ends when every process holding the pipe has exited. One
    // that left its group can hold it forever: then the pipe is closed
    // under it, and its next write fails.
    if timeout(DRAIN_GRACE, &mut reading).await.is_err() {
        for pgid in &groups {
            let _ = signal_group(*pgid, Signal::SIGKILL);
        }
        if timeout(DRAIN_GRACE, &mut reading).await.is_err() {
            reading.abort();
            // Wait for the reader to be dropped, which closes the pipe.
            let _ = reading.await;
        }
    }
    let output = captured.lock().expect("captured output lock").text();
    Ok(Finished {
        ending: ending.unwrap_or(Ending::Exited(status)),
        output,
        snapshots,
    })
}

/// Get a pipeline ready to run: the files its git commands open checked
/// again, since an earlier command of the line can have made a symlink
/// since the line was checked, then, if a git command in it may change the
/// repository, its refs recorded and kept (see `git::Pending`). If either
/// fails, the pipeline doesn't run.
async fn ready(
    job: &Job<'_>,
    segments: &[&Segment],
    pending: &mut usize,
) -> Result<Option<git::Pending>, String> {
    let top = if segments.iter().any(|seg| is_git(seg.command())) {
        git::top(&job.cwd, &job.env).await
    } else {
        None
    };
    let from: Vec<&Path> = std::iter::once(job.cwd.as_path())
        .chain(top.as_deref())
        .collect();
    check_files(segments, job.workspace, &from)?;
    let mut plan = git::Plan::default();
    for seg in segments {
        if !is_git(seg.command()) {
            continue;
        }
        let Ok(command) = classify(seg.command()) else {
            continue;
        };
        if command.only_reads && command.destructive.is_none() {
            continue;
        }
        let shown = shown_words(&seg.words, job.secrets);
        plan.add(shown, loses(job, command).await?);
    }
    if plan.is_empty() {
        return Ok(None);
    }
    *pending += 1;
    let name = format!("{}-{pending}", job.snapshot_prefix);
    git::Pending::before(&job.cwd, &job.env, &plan, &name)
        .await
        .map_err(|e| format!("no snapshot could be saved before `{}` ({e})", plan.shown()))
}

/// What a git command can lose, if anything: as its words say, and for a
/// fetch, as the refspecs in your config make it (`forge_core::git::Fetch`).
async fn loses(
    job: &Job<'_>,
    command: GitCommand,
) -> Result<Option<(Destructive, Vec<RefAtRisk>)>, String> {
    let (mut kind, mut refs) = (command.destructive, command.at_risk);
    if let Some(fetch) = command.fetch {
        let config = git::fetch_config(&job.cwd, &job.env)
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
        let shown = seg.words.join(" ");
        if !git.files.is_empty() && pipeline.len() > 1 {
            return Err(format!(
                "`{shown}` opens files itself, so it runs on its own, not in a pipeline"
            ));
        }
        let checked = |folder: &Path, name: &String| {
            ws.resolve_new(&ws.relative(&folder.join(name)))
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

    let pgids: Vec<u32> = children.iter().filter_map(Child::id).collect();
    let waited = {
        let all = async {
            let mut statuses = Vec::with_capacity(children.len());
            for c in &mut children {
                statuses.push(c.wait().await);
            }
            statuses
        };
        tokio::select! {
            statuses = timeout_at(deadline, all) => statuses.ok(),
            () = job.stop.cancelled() => None,
        }
    };
    let Some(statuses) = waited else {
        stop(&pgids, &mut children).await;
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

fn exit(status: ExitStatus) -> Exit {
    match (status.code(), status.signal()) {
        (Some(code), _) => Exit::Code(code),
        (None, Some(signal)) => Exit::Signal(signal),
        (None, None) => Exit::Code(1),
    }
}

/// SIGTERM the groups, wait up to the grace period, then SIGKILL them.
async fn stop(pgids: &[u32], children: &mut [Child]) {
    for pgid in pgids {
        let _ = signal_group(*pgid, Signal::SIGTERM);
    }
    let all = async {
        for c in children.iter_mut() {
            let _ = c.wait().await;
        }
    };
    if timeout(KILL_GRACE, all).await.is_err() {
        for pgid in pgids {
            let _ = signal_group(*pgid, Signal::SIGKILL);
        }
        for c in children.iter_mut() {
            let _ = c.wait().await;
        }
    }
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
        let (r, w) = std::io::pipe().map_err(io)?;
        next = Some(r);
        Target::Pipe(w)
    };
    let mut err = Target::Pipe(capture.try_clone().map_err(io)?);
    let mut input: Stdio = stdin.map_or_else(Stdio::null, Stdio::from);
    for r in &seg.redirects {
        match r.kind {
            RedirectKind::In => {
                let (file, _) = job
                    .workspace
                    .open_read(&r.target)
                    .map_err(|e| e.to_string())?;
                input = file.into();
            }
            RedirectKind::Out | RedirectKind::Append => {
                out = Target::File(open_output(job.workspace, &r.target, r.kind)?);
            }
            RedirectKind::Err | RedirectKind::ErrAppend => {
                err = Target::File(open_output(job.workspace, &r.target, r.kind)?);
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
    let child = cmd.spawn().map_err(|e| {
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
mod tests {
    use super::*;
    use forge_core::command::parse;

    struct Fixture {
        _dir: tempfile::TempDir,
        root: PathBuf,
        ws: Workspace,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let root = base.join("project");
        for d in ["project/.git", "project/factory", "forge-data", "outside"] {
            std::fs::create_dir_all(base.join(d)).unwrap();
        }
        std::fs::write(root.join("in.txt"), "b\na\nc\n").unwrap();
        let ws = Workspace::new(&root, &root.join("factory"), &base.join("forge-data")).unwrap();
        Fixture {
            _dir: dir,
            root,
            ws,
        }
    }

    fn env() -> Vec<(String, String)> {
        vec![("PATH".into(), "/usr/bin:/bin".into())]
    }

    async fn run_in(f: &Fixture, line: &str, limit: Duration) -> Finished {
        let line = parse(line).unwrap();
        run(Job {
            line: &line,
            workspace: &f.ws,
            cwd: f.root.clone(),
            env: env(),
            sandbox: None,
            timeout: limit,
            stop: CancellationToken::new(),
            snapshot_prefix: "t".into(),
            secrets: &Redactor::default(),
            granted: Vec::new(),
        })
        .await
        .unwrap()
    }

    async fn sh(f: &Fixture, line: &str) -> Finished {
        run_in(f, line, Duration::from_secs(20)).await
    }

    #[tokio::test]
    async fn a_secret_reaches_only_the_command_its_given_to() {
        let f = fixture();
        let given = |line: &str, to: usize| {
            let line = parse(line).unwrap();
            let mut granted = vec![Vec::new(); line.segments.len()];
            granted[to] = vec![("STRIPE_TEST_KEY".to_string(), "sk_test_9".to_string())];
            let ws = &f.ws;
            let cwd = f.root.clone();
            async move {
                run(Job {
                    line: &line,
                    workspace: ws,
                    cwd,
                    env: env(),
                    sandbox: None,
                    timeout: Duration::from_secs(20),
                    stop: CancellationToken::new(),
                    snapshot_prefix: "t".into(),
                    secrets: &Redactor::default(),
                    granted,
                })
                .await
                .unwrap()
                .output
            }
        };
        let seen = |out: &str| out.matches("STRIPE_TEST_KEY=sk_test_9").count();
        assert_eq!(seen(&given("env ; env", 0).await), 1);
        assert_eq!(seen(&given("true && env", 0).await), 0);
        assert_eq!(seen(&given("true && env", 1).await), 1);
        // Down a pipe, the next command gets the output, not the variable.
        assert_eq!(seen(&given("env | grep STRIPE", 0).await), 1);
        assert_eq!(seen(&given("env | grep STRIPE ; env", 1).await), 0);
        // A pipeline that doesn't run still has its place in the line.
        assert_eq!(seen(&given("false && env ; env", 2).await), 1);
        assert_eq!(seen(&given("false && env ; env", 1).await), 0);
        assert_eq!(seen(&sh(&f, "env").await.output), 0);
    }

    #[tokio::test]
    async fn runs_argv_directly_with_only_the_given_environment() {
        let f = fixture();
        let done = sh(&f, "env").await;
        assert_eq!(done.ending, Ending::Exited(0));
        let mut lines: Vec<&str> = done.output.lines().collect();
        lines.sort_unstable();
        assert_eq!(lines, ["CI=1", "PATH=/usr/bin:/bin"]);

        // No shell: `$HOME` and `*` would be refused by the parser, and
        // quoting reaches the program as one word.
        let done = sh(&f, "printf '%s|' 'a b' c").await;
        assert_eq!(done.output, "a b|c|");
        assert_eq!(
            sh(&f, "pwd").await.output.trim(),
            f.root.display().to_string()
        );
    }

    #[tokio::test]
    async fn stdin_is_closed_and_exit_codes_come_back() {
        let f = fixture();
        let done = sh(&f, "cat").await;
        assert_eq!((done.ending, done.output.as_str()), (Ending::Exited(0), ""));
        assert_eq!(sh(&f, "false").await.ending, Ending::Exited(1));
        let missing = sh(&f, "no-such-program-xyz").await;
        assert_eq!(missing.ending, Ending::Exited(127));
        assert!(
            missing
                .output
                .contains("command not found: no-such-program-xyz")
        );
    }

    #[tokio::test]
    async fn operators_follow_the_shells_rules() {
        let f = fixture();
        assert_eq!(sh(&f, "true && echo yes").await.output, "yes\n");
        assert_eq!(sh(&f, "false && echo yes").await.output, "");
        assert_eq!(sh(&f, "false || echo fallback").await.output, "fallback\n");
        assert_eq!(sh(&f, "false && echo no || echo yes").await.output, "yes\n");
        let both = sh(&f, "false ; echo after").await;
        assert_eq!(
            (both.ending, both.output.as_str()),
            (Ending::Exited(0), "after\n")
        );
        assert_eq!(sh(&f, "echo x | false").await.ending, Ending::Exited(1));
    }

    #[tokio::test]
    async fn pipes_and_redirects_inside_the_workspace() {
        let f = fixture();
        assert_eq!(sh(&f, "sort < in.txt | head -n 2").await.output, "a\nb\n");
        sh(&f, "echo one > out/log.txt").await;
        sh(&f, "echo two >> out/log.txt").await;
        assert_eq!(
            std::fs::read_to_string(f.root.join("out/log.txt")).unwrap(),
            "one\ntwo\n"
        );
        let done = sh(&f, "ls no-such-file 2>&1 > err.txt").await;
        assert!(
            done.output.contains("no-such-file"),
            "stderr went to the old stdout"
        );
        let done = sh(&f, "ls no-such-file > both.txt 2>&1").await;
        assert_eq!(done.output, "");
        assert!(
            std::fs::read_to_string(f.root.join("both.txt"))
                .unwrap()
                .contains("no-such-file")
        );
    }

    #[tokio::test]
    async fn redirects_outside_the_workspace_are_refused_before_anything_runs() {
        let f = fixture();
        let outside = f.root.parent().unwrap().join("outside");
        for line in [
            "echo x > .git/config",
            "echo x > .GIT/hooks/pre-commit",
            "echo x > factory/forge.toml",
            "echo x > ../outside/x",
            "touch made.txt ; echo x > /tmp/forge-outside.txt",
            "cat < ../outside/secret",
        ] {
            let parsed = parse(line).unwrap();
            let refused = run(Job {
                line: &parsed,
                workspace: &f.ws,
                cwd: f.root.clone(),
                env: env(),
                sandbox: None,
                timeout: Duration::from_secs(5),
                stop: CancellationToken::new(),
                snapshot_prefix: "t".into(),
                secrets: &Redactor::default(),
                granted: Vec::new(),
            })
            .await;
            assert!(matches!(refused, Err(RunError::Path(_))), "{line}");
        }
        assert!(!f.root.join("made.txt").exists(), "nothing ran");
        assert!(!f.root.join(".git/config").exists());
        assert!(!f.root.join("factory/forge.toml").exists());
        assert!(!outside.join("x").exists());
    }

    #[tokio::test]
    async fn a_command_that_runs_too_long_is_stopped_with_its_children() {
        let f = fixture();
        let started = std::time::Instant::now();
        // `sh` here is a program a bot was allowed to run, not Forge's shell.
        let done = run_in(
            &f,
            "sh -c 'sleep 30 & sleep 30'",
            Duration::from_millis(300),
        )
        .await;
        assert_eq!(done.ending, Ending::TimedOut(Duration::from_millis(300)));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[tokio::test]
    async fn what_a_stopped_command_left_running_is_stopped_too() {
        let f = fixture();
        let done = run_in(
            &f,
            "sh -c 'sleep 30 & echo $! > bg.pid; wait'",
            Duration::from_millis(500),
        )
        .await;
        assert_eq!(done.ending, Ending::TimedOut(Duration::from_millis(500)));
        let pid: i32 = std::fs::read_to_string(f.root.join("bg.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let gone = nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None);
        assert_eq!(
            gone,
            Err(nix::errno::Errno::ESRCH),
            "the background sleep is gone"
        );
    }

    #[tokio::test]
    async fn output_held_open_by_an_escaped_process_is_closed_under_it() {
        let f = fixture();
        // A process in a session of its own, out of reach of the group
        // signals, writing to the output until a write fails.
        let escape = "perl -e 'exit 0 if fork; use POSIX; setsid(); \
                      open(my $p, \">\", \"escaped.pid\"); print $p $$; close($p); \
                      while (1) { syswrite(STDOUT, \"x\") or exit 0; select(undef,undef,undef,0.05) }'";
        let started = std::time::Instant::now();
        let done = run_in(&f, escape, Duration::from_secs(30)).await;
        assert_eq!(done.ending, Ending::Exited(0));
        assert!(
            started.elapsed() < DRAIN_GRACE * 3,
            "{:?}",
            started.elapsed()
        );
        let pid: i32 = std::fs::read_to_string(f.root.join("escaped.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let pid = nix::unistd::Pid::from_raw(pid);
        let gone = (0..40).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            nix::sys::signal::kill(pid, None) == Err(nix::errno::Errno::ESRCH)
        });
        if !gone {
            let _ = nix::sys::signal::kill(pid, Signal::SIGKILL);
        }
        assert!(gone, "its writes fail once the output is closed");
    }

    #[test]
    fn forges_own_lines_wait_for_room_without_blocking_the_reader() {
        // On a runtime with one thread, as forged's tests run it: a write
        // that blocked it would stop the task that empties the pipe.
        let (done, finished) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            let f = fixture();
            // `yes` keeps the output full while Forge writes a line of its
            // own: the snapshot can't be saved here (no repo), so it says so.
            let line = "sh -c 'yes &' ; git reset --hard";
            let _ = done.send(rt.block_on(run_in(&f, line, Duration::from_secs(3))).ending);
        });
        let ending = finished
            .recv_timeout(Duration::from_secs(30))
            .expect("the run ends");
        assert_eq!(ending, Ending::Exited(1), "`git reset --hard` didn't run");
    }

    #[tokio::test]
    async fn a_command_that_ignores_sigterm_gets_sigkill() {
        let f = fixture();
        let started = std::time::Instant::now();
        let done = run_in(
            &f,
            "sh -c 'trap \"\" TERM; sleep 30'",
            Duration::from_millis(200),
        )
        .await;
        assert_eq!(done.ending, Ending::TimedOut(Duration::from_millis(200)));
        let took = started.elapsed();
        assert!(took >= KILL_GRACE, "it got the grace period: {took:?}");
        assert!(took < KILL_GRACE * 3, "{took:?}");
    }

    #[tokio::test]
    async fn a_stopped_run_stops_its_command() {
        let f = fixture();
        let line = parse("sleep 30").unwrap();
        let stop = CancellationToken::new();
        let stopper = stop.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            stopper.cancel();
        });
        let done = run(Job {
            line: &line,
            workspace: &f.ws,
            cwd: f.root.clone(),
            env: env(),
            sandbox: None,
            timeout: Duration::from_secs(60),
            stop,
            snapshot_prefix: "t".into(),
            secrets: &Redactor::default(),
            granted: Vec::new(),
        })
        .await
        .unwrap();
        assert_eq!(done.ending, Ending::Stopped);
    }

    #[test]
    fn output_keeps_its_start_and_end() {
        let mut c = Captured::default();
        c.push(&vec![b'a'; KEEP_HEAD]);
        c.push(&vec![b'b'; KEEP_TAIL + 10]);
        c.push(b"end");
        let text = c.text();
        assert!(text.starts_with('a') && text.ends_with("bend"));
        assert!(text.contains("[… 13 bytes of output not kept …]"));
        assert!(text.len() < KEEP_HEAD + KEEP_TAIL + 100);
    }
}
