//! Ending a command that's stopped together with all it started (spec
//! §8.2), also what has a process group or a session of its own, which no
//! signal to the command's group reaches.
//!
//! What it started is found by parents and groups, as `ps` lists them,
//! never by name. A process's number can be another's a moment later, so
//! every signal comes right after a look, and goes only to those that still
//! have the number and the start time they were found with.
//!
//! One can't be found: a process that left the command's groups and whose
//! parent had ended before Forge first looked. Nothing says any more whose
//! it was, so it's left alone, as a stranger's would be.

use super::{groups_end, kill_groups, output, signal_group};
use nix::sys::signal::{Signal, kill};
use nix::unistd::Pid;
use std::io;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::{Instant, sleep, timeout};

/// How long `ps` may take: it's quick unless the Mac is overloaded.
const LOOK_WITHIN: Duration = Duration::from_secs(5);
/// How long killed processes are looked for before they count as left.
const KILLED_WITHIN: Duration = Duration::from_secs(5);
/// The pauses between looks: from the first to the longest.
const PAUSES: (Duration, Duration) = (Duration::from_millis(20), Duration::from_millis(320));
/// The most of a program's name that's told.
const NAME_CHARS: usize = 60;

/// What couldn't be ended.
#[derive(Debug)]
pub enum Left {
    /// These still run; mostly there are none.
    Running(Vec<Survivor>),
    /// Forge couldn't list processes, so it ended the groups of the
    /// commands themselves and can't tell what else goes on.
    Unknown(io::Error),
}

/// A process that SIGKILL didn't end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Survivor {
    pub pid: u32,
    /// Its program's; `None` if it can't be read.
    pub name: Option<String>,
}

/// End the commands with the process groups `groups` and all they started:
/// SIGTERM, up to `grace` for them to end, then SIGKILL.
///
/// `children` are those of the commands that weren't waited for yet, and
/// mustn't be until this is done: that keeps their numbers theirs.
pub async fn end(groups: &[u32], children: &[u32], grace: Duration) -> Left {
    let mut started = Started::by(groups, children);
    match started.end(grace).await {
        Ok(()) => {
            let mut left = Vec::new();
            for process in &started.known {
                left.push(Survivor {
                    pid: process.pid,
                    name: name(process.pid).await,
                });
            }
            Left::Running(left)
        }
        Err(why) => {
            // A group whose command was waited for may be a stranger's now.
            for group in children {
                let _ = signal_group(*group, Signal::SIGTERM);
            }
            if timeout(grace, groups_end(children)).await.is_err() {
                kill_groups(children).await;
            }
            Left::Unknown(why)
        }
    }
}

/// A process as `ps` listed it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Process {
    pid: u32,
    parent: u32,
    group: u32,
    /// To the second. The same number twice within one would take all the
    /// others being given out in between.
    started: String,
}

impl Process {
    /// Whether both are one process, whatever its parent and group are now.
    fn is(&self, other: &Self) -> bool {
        self.pid == other.pid && self.started == other.started
    }

    /// Read a line of [`running`]'s; `None` for one that has ended and
    /// waits to be reaped.
    fn read(line: &str) -> Option<Self> {
        let mut fields = line.split_whitespace();
        let mut number = || fields.next()?.parse().ok();
        let (pid, parent, group) = (number()?, number()?, number()?);
        if fields.next()?.starts_with('Z') {
            return None;
        }
        let started = fields.collect::<Vec<_>>().join(" ");
        (!started.is_empty()).then_some(Self {
            pid,
            parent,
            group,
            started,
        })
    }
}

/// `ps`, told to write times the same way each time.
fn ps() -> Command {
    let mut cmd = Command::new("/bin/ps");
    cmd.env_clear()
        .env("LC_ALL", "C")
        .env("TZ", "UTC0")
        .stdin(Stdio::null())
        .kill_on_drop(true);
    cmd
}

/// What `cmd` writes to stdout.
async fn said(cmd: &mut Command) -> io::Result<String> {
    let out = timeout(LOOK_WITHIN, output(cmd))
        .await
        .map_err(|_elapsed| io::Error::new(io::ErrorKind::TimedOut, "`ps` didn't answer"))??;
    if !out.status.success() {
        return Err(io::Error::other(format!("`ps` failed ({})", out.status)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Every process that runs now. Without their names, which a bot can
/// choose: one with a line break in it would read as a process of its own.
async fn running() -> io::Result<Vec<Process>> {
    let mut cmd = ps();
    cmd.arg("-ax");
    for field in ["pid=", "ppid=", "pgid=", "stat=", "lstart="] {
        cmd.args(["-o", field]);
    }
    let listed: Vec<Process> = said(&mut cmd)
        .await?
        .lines()
        .filter_map(Process::read)
        .collect();
    if listed.is_empty() {
        return Err(io::Error::other("`ps` listed nothing"));
    }
    Ok(listed)
}

/// The name of the program that `pid` runs, fit for a line of text.
async fn name(pid: u32) -> Option<String> {
    let mut cmd = ps();
    cmd.args(["-ww", "-o", "comm=", "-p", &pid.to_string()]);
    let path = said(&mut cmd).await.ok()?;
    let name = path.trim().rsplit('/').next()?;
    let name: String = name
        .chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .take(NAME_CHARS)
        .collect();
    (!name.is_empty()).then_some(name)
}

/// What some commands started, as far as it has been found and still runs.
#[derive(Debug)]
struct Started {
    /// Numbers that are certainly the commands' own.
    children: Vec<u32>,
    /// The commands' groups, and those led by a process they started.
    groups: Vec<u32>,
    known: Vec<Process>,
}

impl Started {
    fn by(groups: &[u32], children: &[u32]) -> Self {
        Self {
            children: children.to_vec(),
            groups: groups.to_vec(),
            known: Vec::new(),
        }
    }

    /// End them; who is still known after it couldn't be ended.
    async fn end(&mut self, grace: Duration) -> io::Result<()> {
        self.look().await?;
        self.signal(Signal::SIGTERM);
        if self.ended(grace, None).await? {
            return Ok(());
        }
        self.signal(Signal::SIGKILL);
        self.ended(KILLED_WITHIN, Some(Signal::SIGKILL)).await?;
        Ok(())
    }

    /// Look until none runs any more, for at most `within`; whether none
    /// does. Whoever still runs at a look is sent `again`. SIGTERM isn't
    /// sent again: what a process starts to clean up after itself has the
    /// grace period too.
    async fn ended(&mut self, within: Duration, again: Option<Signal>) -> io::Result<bool> {
        let deadline = Instant::now() + within;
        let (mut pause, longest) = PAUSES;
        loop {
            sleep(pause.min(deadline.saturating_duration_since(Instant::now()))).await;
            self.look().await?;
            if self.known.is_empty() {
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            if let Some(signal) = again {
                self.signal(signal);
            }
            pause = (pause * 2).min(longest);
        }
    }

    async fn look(&mut self) -> io::Result<()> {
        self.find(&running().await?, std::process::id());
        Ok(())
    }

    /// Find in `running` who of those known still runs, and whom they
    /// started since; never `forged`, which is this process.
    fn find(&mut self, running: &[Process], forged: u32) {
        let known = |p: &&Process| {
            self.children.contains(&p.pid) || self.known.iter().any(|known| known.is(p))
        };
        self.known = running.iter().filter(known).cloned().collect();
        // A number isn't given out while a group has it. So a group led by
        // a process that isn't known had ended, and is a stranger's now.
        let ours = |group: &u32| {
            running.iter().any(|p| p.group == *group)
                && !running.iter().any(|p| p.pid == *group && !self.knows(p))
        };
        let groups = self.groups.iter().copied().filter(ours).collect();
        self.groups = groups;
        loop {
            for process in &self.known {
                if process.pid == process.group && !self.groups.contains(&process.group) {
                    self.groups.push(process.group);
                }
            }
            let found: Vec<Process> = running
                .iter()
                .filter(|p| p.pid != forged && !self.knows(p) && self.started(p))
                .cloned()
                .collect();
            if found.is_empty() {
                return;
            }
            self.known.extend(found);
        }
    }

    fn knows(&self, process: &Process) -> bool {
        self.known.iter().any(|known| known.is(process))
    }

    /// Whether `process` is in a group of theirs or a known one's child.
    fn started(&self, process: &Process) -> bool {
        self.groups.contains(&process.group)
            || self.known.iter().any(|known| known.pid == process.parent)
    }

    /// Signal them, right after a look: each group as a whole, so that none
    /// of it can start another in between, and one by one those in a group
    /// that isn't theirs.
    fn signal(&self, signal: Signal) {
        for group in &self.groups {
            // The only groups refused are forged's own and none at all.
            let _ = signal_group(*group, signal);
        }
        for process in &self.known {
            if self.groups.contains(&process.group) {
                continue;
            }
            if let Ok(pid) = i32::try_from(process.pid)
                && pid > 1
            {
                // It may have ended since; if it can't be signalled, the
                // next looks find it still running.
                let _ = kill(Pid::from_raw(pid), signal);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORGED: u32 = 10;

    fn process(pid: u32, parent: u32, group: u32, started: &str) -> Process {
        Process {
            pid,
            parent,
            group,
            started: started.into(),
        }
    }

    /// forged, a command of its with number 100, and a program of yours.
    fn listed(more: &[Process]) -> Vec<Process> {
        let mut all = vec![
            process(1, 0, 1, "boot"),
            process(FORGED, 1, FORGED, "boot"),
            process(100, FORGED, 100, "noon"),
            process(500, 1, 500, "boot"),
        ];
        all.extend_from_slice(more);
        all
    }

    fn found(started: &Started) -> Vec<u32> {
        let mut pids: Vec<u32> = started.known.iter().map(|p| p.pid).collect();
        pids.sort_unstable();
        pids
    }

    #[test]
    fn reads_what_ps_lists() {
        let line = "  235  1126  1126 S<   Wed Dec 30 18:00:58 2026    ";
        let read = Process::read(line).unwrap();
        assert_eq!(read, process(235, 1126, 1126, "Wed Dec 30 18:00:58 2026"));
        let ended = "  235  1126  1126 Z+   Wed Dec 30 18:00:58 2026";
        assert_eq!(Process::read(ended), None);
        assert_eq!(Process::read("ps: no such thing"), None);
        assert_eq!(Process::read(""), None);
    }

    #[test]
    fn finds_descendants_in_any_group_and_nobody_else() {
        let mut started = Started::by(&[100], &[100]);
        let running = listed(&[
            // Listed before its parent.
            process(103, 102, 102, "noon"),
            process(101, 100, 100, "noon"),
            process(102, 101, 102, "noon"),
            // In the command's group, its parent gone.
            process(104, 1, 100, "noon"),
            // In a group a descendant leads, its parent gone.
            process(105, 1, 102, "noon"),
            // Another run's, and one that nothing ties to the command.
            process(200, FORGED, 200, "noon"),
            process(201, 200, 200, "noon"),
            process(300, 1, 300, "noon"),
        ]);
        started.find(&running, FORGED);
        assert_eq!(found(&started), [100, 101, 102, 103, 104, 105]);
        assert_eq!(started.groups, [100, 102]);
    }

    #[test]
    fn a_number_given_out_again_is_a_strangers() {
        let mut started = Started::by(&[100], &[100]);
        started.find(&listed(&[process(101, 100, 101, "noon")]), FORGED);
        assert_eq!(found(&started), [100, 101]);
        // 101 has ended, and its number leads a group of yours.
        let yours = [process(101, 1, 101, "one"), process(102, 101, 101, "one")];
        started.find(&listed(&yours), FORGED);
        assert_eq!(found(&started), [100]);
        assert_eq!(started.groups, [100]);
    }

    #[test]
    fn a_group_of_a_command_that_was_waited_for_can_be_a_strangers() {
        // The pipeline's first command, 90, ended long ago.
        let mut started = Started::by(&[90, 100], &[100]);
        let yours = [process(90, 1, 90, "one"), process(91, 90, 90, "one")];
        started.find(&listed(&yours), FORGED);
        assert_eq!(found(&started), [100]);
        assert_eq!(started.groups, [100]);

        // What it left in its group is still its.
        let mut started = Started::by(&[90, 100], &[100]);
        started.find(&listed(&[process(91, 1, 90, "noon")]), FORGED);
        assert_eq!(found(&started), [91, 100]);
    }

    #[test]
    fn whoever_joins_forgeds_group_is_found_but_the_group_isnt_theirs() {
        let mut started = Started::by(&[100], &[100]);
        started.find(&listed(&[process(101, 100, FORGED, "noon")]), FORGED);
        assert_eq!(found(&started), [100, 101]);
        assert_eq!(started.groups, [100]);
    }

    #[test]
    fn finds_what_was_started_since_and_keeps_whom_its_parent_left() {
        let mut started = Started::by(&[100], &[100]);
        started.find(&listed(&[process(101, 100, 101, "noon")]), FORGED);
        // The command has ended; what it started has started another.
        let running: Vec<Process> = listed(&[
            process(101, 1, 101, "noon"),
            process(102, 101, 102, "later"),
        ])
        .into_iter()
        .filter(|p| p.pid != 100)
        .collect();
        started.find(&running, FORGED);
        assert_eq!(found(&started), [101, 102]);
    }

    #[tokio::test]
    async fn lists_this_process_with_its_name() {
        let me = std::process::id();
        let listed = running().await.unwrap();
        let mine = listed.iter().find(|p| p.pid == me).unwrap();
        assert_eq!(mine.parent, std::os::unix::process::parent_id());
        assert!(name(me).await.is_some());
    }
}
