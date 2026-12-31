//! Ending a command that's stopped together with all it started (spec
//! §8.2), also what has a process group or a session of its own, which no
//! signal to the command's group reaches.
//!
//! What it started is found by parents and groups, as `ps` lists them,
//! never by name. A process's number can be another's a moment later, so
//! every signal comes right after a look, and goes only to processes that
//! still have the number and the start time they were found with, and to
//! groups that no stranger leads. If a look fails, only the groups of
//! commands that weren't waited for yet are signalled: their numbers are
//! still theirs. Whom to signal is chosen without signalling
//! ([`Started::chosen`]).
//!
//! What a look can't tell:
//!
//! - Whose a process was that left the commands' groups and whose parent
//!   ended before a look saw it, be it before the first one or between two.
//!   It's left alone, as a stranger's would be. While a command runs there's
//!   a look now and then ([`Watched`]), so most were seen in time.
//! - Whose a group is that has no leader any more. If a command was waited
//!   for, its number was given to a stranger that led a group with it, and
//!   that one has ended too, the rest of its group passes as the command's
//!   and is signalled. All that has to happen within one command line.

use super::{group_runs, groups_end, kill_groups, output, signal_group};
use nix::sys::signal::{Signal, kill};
use nix::unistd::{Pid, getpgrp};
use std::io;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::{Instant, sleep, timeout, timeout_at};

/// How long `ps` may take: it's quick unless the Mac is overloaded.
const LOOK_WITHIN: Duration = Duration::from_secs(5);
/// How long killed processes are looked for before they count as left.
const KILLED_WITHIN: Duration = Duration::from_secs(5);
/// The pauses between looks: from the first to the longest.
const PAUSES: (Duration, Duration) = (Duration::from_millis(20), Duration::from_millis(320));
/// The pauses between looks at commands that run: from the first to the
/// longest. A look takes `ps` some 15 ms, so all of them well under a
/// hundredth of one core.
const WATCHES: (Duration, Duration) = (Duration::from_millis(100), Duration::from_secs(3));
/// The most of a program's name that's told.
const NAME_CHARS: usize = 60;

/// What couldn't be ended.
#[derive(Debug)]
pub enum Left {
    /// These still run; mostly there are none.
    Running(Vec<Survivor>),
    /// Forge couldn't list processes, so it ended the groups of the
    /// commands themselves and can't tell what else goes on.
    Unknown {
        why: io::Error,
        /// Those found before that which may still run.
        found: Vec<Survivor>,
    },
}

/// A process that wasn't ended, as far as Forge can tell.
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
    let started = Started::by(groups, children, Forged::this());
    end_seen_by(running, started, grace).await
}

/// End `started`, with `look` to list the processes that run.
async fn end_seen_by(
    mut look: impl AsyncFnMut() -> io::Result<Vec<Process>>,
    mut started: Started,
    grace: Duration,
) -> Left {
    let children = started.children.clone();
    let children = children.as_slice();
    let Err(why) = started.end(&mut look, grace).await else {
        return Left::Running(named(&started.known).await);
    };
    // A group whose command was waited for may be a stranger's now, and so
    // may the number of a process that was found: neither is signalled.
    for group in children {
        let _ = signal_group(*group, Signal::SIGTERM);
    }
    if timeout(grace, groups_end(children)).await.is_err() {
        kill_groups(children).await;
    }
    started
        .known
        .retain(|p| !children.contains(&p.group) || group_runs(p.group));
    let found = named(&started.known).await;
    Left::Unknown { why, found }
}

/// SIGKILL `child`, which leads a group of its own and wasn't waited for yet,
/// and all it started. Its group is held while the rest is looked for, so
/// what it was at goes no further. If processes can't be listed, its group
/// alone is killed.
pub async fn kill_all_of(child: u32) {
    // Refused only for forged's own group and none at all, as below.
    let _ = signal_group(child, Signal::SIGSTOP);
    let mut started = Started::by(&[child], &[child], Forged::this());
    if started.kill(&mut running).await.is_err() {
        kill_groups(&[child]).await;
    }
}

/// Commands that run, and what they started as far as it was seen: a look
/// now and then finds who left their groups while its parent still says
/// whose it is.
#[derive(Debug)]
pub struct Watched {
    started: Started,
    next: Instant,
    pause: Duration,
}

/// Who ran at a look.
#[derive(Debug)]
pub struct Look(io::Result<Vec<Process>>);

impl Watched {
    /// Commands with the process groups `groups`, just started.
    pub fn new(groups: &[u32]) -> Self {
        let pause = WATCHES.0;
        Self {
            started: Started::by(groups, &[], Forged::this()),
            next: Instant::now() + pause,
            pause,
        }
    }

    /// The next look, once it's time for one. It can be given up midway.
    pub async fn look(&self) -> Look {
        tokio::time::sleep_until(self.next).await;
        Look(running().await)
    }

    /// Keep who was seen. `children` are those of the commands that aren't
    /// waited for even now, so their numbers were theirs at the look too.
    pub fn saw(&mut self, look: Look, children: &[u32]) {
        // One that failed says nothing, and the next may work.
        if let Look(Ok(running)) = look {
            self.started.children = children.to_vec();
            self.started.find(&running);
        }
        self.pause = (self.pause * 2).min(WATCHES.1);
        self.next = Instant::now() + self.pause;
    }

    /// [`end`] them, and whoever else was seen and still runs.
    pub async fn end(mut self, children: &[u32], grace: Duration) -> Left {
        self.started.children = children.to_vec();
        end_seen_by(running, self.started, grace).await
    }
}

/// SIGKILL what's left in `groups`, those of commands that were all waited
/// for, and nothing they started elsewhere. A group that's a stranger's now
/// is left alone; if processes can't be listed, all are.
pub async fn kill_left_in(groups: &[u32]) -> io::Result<()> {
    let running = running().await?;
    let started = Started::by(groups, &[], Forged::this());
    let left = Chosen {
        groups: started.groups_in(&running),
        processes: Vec::new(),
    };
    left.signal(Signal::SIGKILL);
    Ok(())
}

/// This process, which is never signalled, nor its group.
#[derive(Debug, Clone, Copy)]
struct Forged {
    pid: u32,
    group: u32,
}

impl Forged {
    fn this() -> Self {
        Self {
            pid: std::process::id(),
            group: getpgrp().as_raw().unsigned_abs(),
        }
    }

    /// Whether `pid` is never a command's to end. Signalling 0 would be
    /// signalling forged's own group, and 1 is launchd.
    fn spares(self, pid: u32) -> bool {
        pid <= 1 || pid == self.pid
    }

    /// The same of a group.
    fn spares_group(self, group: u32) -> bool {
        self.spares(group) || group == self.group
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

/// `processes` with their names, as far as `ps` tells them in time.
async fn named(processes: &[Process]) -> Vec<Survivor> {
    let deadline = Instant::now() + LOOK_WITHIN;
    let mut all = Vec::with_capacity(processes.len());
    for Process { pid, .. } in processes {
        let name = timeout_at(deadline, name(*pid)).await;
        all.push(Survivor {
            pid: *pid,
            name: name.ok().flatten(),
        });
    }
    all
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
    forged: Forged,
}

impl Started {
    fn by(groups: &[u32], children: &[u32], forged: Forged) -> Self {
        Self {
            children: children.to_vec(),
            groups: groups.to_vec(),
            known: Vec::new(),
            forged,
        }
    }

    /// End them; who is still known after it couldn't be ended.
    async fn end(
        &mut self,
        look: &mut impl AsyncFnMut() -> io::Result<Vec<Process>>,
        grace: Duration,
    ) -> io::Result<()> {
        self.find(&look().await?);
        self.chosen().signal(Signal::SIGTERM);
        if self.ended(look, grace, None).await? {
            return Ok(());
        }
        self.killed(look).await
    }

    /// Kill them now.
    async fn kill(
        &mut self,
        look: &mut impl AsyncFnMut() -> io::Result<Vec<Process>>,
    ) -> io::Result<()> {
        self.find(&look().await?);
        self.killed(look).await
    }

    /// Kill whom the last look found, and wait until they're gone.
    async fn killed(
        &mut self,
        look: &mut impl AsyncFnMut() -> io::Result<Vec<Process>>,
    ) -> io::Result<()> {
        self.chosen().signal(Signal::SIGKILL);
        self.ended(look, KILLED_WITHIN, Some(Signal::SIGKILL))
            .await?;
        Ok(())
    }

    /// Look until none runs any more, for at most `within`; whether none
    /// does. Whoever still runs at a look is sent `again`. SIGTERM isn't
    /// sent again: what a process starts to clean up after itself has the
    /// grace period too.
    async fn ended(
        &mut self,
        look: &mut impl AsyncFnMut() -> io::Result<Vec<Process>>,
        within: Duration,
        again: Option<Signal>,
    ) -> io::Result<bool> {
        let deadline = Instant::now() + within;
        let (mut pause, longest) = PAUSES;
        loop {
            sleep(pause.min(deadline.saturating_duration_since(Instant::now()))).await;
            self.find(&look().await?);
            if self.known.is_empty() {
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            if let Some(signal) = again {
                self.chosen().signal(signal);
            }
            pause = (pause * 2).min(longest);
        }
    }

    /// Find in `running` who of those known still runs, and whom they
    /// started since; never one that forged spares.
    fn find(&mut self, running: &[Process]) {
        let known =
            |p: &&Process| !self.forged.spares(p.pid) && (self.is_child(p) || self.knows(p));
        self.known = running.iter().filter(known).cloned().collect();
        self.groups = self.groups_in(running);
        loop {
            for Process { pid, group, .. } in &self.known {
                let leads = pid == group && !self.forged.spares_group(*group);
                if leads && !self.groups.contains(group) {
                    self.groups.push(*group);
                }
            }
            let found: Vec<Process> = running
                .iter()
                .filter(|p| !self.forged.spares(p.pid) && !self.knows(p) && self.started(p))
                .cloned()
                .collect();
            if found.is_empty() {
                return;
            }
            self.known.extend(found);
        }
    }

    /// Those of their groups that still have someone in `running` and
    /// aren't a stranger's. A number isn't given out while a group has it:
    /// so a group led by a process that isn't known had ended, and its
    /// number was given out again.
    fn groups_in(&self, running: &[Process]) -> Vec<u32> {
        let ours = |group: &u32| {
            !self.forged.spares_group(*group)
                && running.iter().any(|p| p.group == *group)
                && !running.iter().any(|p| p.pid == *group && !self.knows(p))
        };
        self.groups.iter().copied().filter(ours).collect()
    }

    fn is_child(&self, process: &Process) -> bool {
        self.children.contains(&process.pid)
    }

    fn knows(&self, process: &Process) -> bool {
        self.known.iter().any(|known| known.is(process))
    }

    /// Whether `process` is in a group of theirs or a known one's child.
    fn started(&self, process: &Process) -> bool {
        self.groups.contains(&process.group)
            || self.known.iter().any(|known| known.pid == process.parent)
    }

    /// Whom to signal, as the last look found them: each group as a whole,
    /// so that none of it can start another in between, and one by one
    /// those in a group that isn't theirs.
    fn chosen(&self) -> Chosen {
        let alone = self
            .known
            .iter()
            .filter(|p| !self.groups.contains(&p.group));
        Chosen {
            groups: self.groups.clone(),
            processes: alone.map(|p| p.pid).collect(),
        }
    }
}

/// Whom to signal, right after the look that chose them.
#[derive(Debug, PartialEq, Eq)]
struct Chosen {
    groups: Vec<u32>,
    processes: Vec<u32>,
}

impl Chosen {
    fn signal(&self, signal: Signal) {
        for group in &self.groups {
            // Refused only for forged's own group and none at all, which
            // are never chosen.
            let _ = signal_group(*group, signal);
        }
        for pid in &self.processes {
            if let Ok(pid) = i32::try_from(*pid) {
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
    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::process::Child;

    const FORGED: u32 = 10;

    /// Made-up numbers: only looked for in made-up lists, never signalled.
    fn started_by(groups: &[u32], children: &[u32]) -> Started {
        let forged = Forged {
            pid: FORGED,
            group: FORGED,
        };
        Started::by(groups, children, forged)
    }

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
        let mut started = started_by(&[100], &[100]);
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
        started.find(&running);
        assert_eq!(found(&started), [100, 101, 102, 103, 104, 105]);
        assert_eq!(started.groups, [100, 102]);
    }

    #[test]
    fn a_number_given_out_again_is_a_strangers() {
        let mut started = started_by(&[100], &[100]);
        started.find(&listed(&[process(101, 100, 101, "noon")]));
        assert_eq!(found(&started), [100, 101]);
        // 101 has ended, and its number leads a group of yours.
        let yours = [process(101, 1, 101, "one"), process(102, 101, 101, "one")];
        started.find(&listed(&yours));
        assert_eq!(found(&started), [100]);
        assert_eq!(started.groups, [100]);
    }

    #[test]
    fn a_group_of_a_command_that_was_waited_for_can_be_a_strangers() {
        // The pipeline's first command, 90, ended long ago.
        let mut started = started_by(&[90, 100], &[100]);
        let yours = [process(90, 1, 90, "one"), process(91, 90, 90, "one")];
        started.find(&listed(&yours));
        assert_eq!(found(&started), [100]);
        assert_eq!(started.groups, [100]);

        // What it left in its group is still its. This is also the limit of
        // what can be told: had a stranger led a group 90 since and ended,
        // what's left of that group would look the same.
        let mut started = started_by(&[90, 100], &[100]);
        started.find(&listed(&[process(91, 1, 90, "noon")]));
        assert_eq!(found(&started), [91, 100]);
    }

    #[test]
    fn whoever_joins_forgeds_group_is_found_but_the_group_isnt_theirs() {
        let mut started = started_by(&[100], &[100]);
        started.find(&listed(&[process(101, 100, FORGED, "noon")]));
        let chosen = Chosen {
            groups: vec![100],
            processes: vec![101],
        };
        assert_eq!(started.chosen(), chosen);
    }

    #[test]
    fn forged_and_what_isnt_a_commands_are_never_chosen() {
        let none = Chosen {
            groups: Vec::new(),
            processes: Vec::new(),
        };
        let forged = Forged {
            pid: FORGED,
            group: 7,
        };
        // Even if they were taken for the commands' own numbers.
        for number in [0, 1, FORGED, 7] {
            let mut started = Started::by(&[number], &[], forged);
            started.find(&[process(50, 1, number, "boot")]);
            assert_eq!(started.chosen(), none, "group {number}");
        }
        for number in [0, 1, FORGED] {
            let mut started = Started::by(&[], &[number], forged);
            started.find(&[process(number, 0, 50, "boot")]);
            assert_eq!(started.chosen(), none, "process {number}");
        }
    }

    #[test]
    fn forged_is_never_chosen_though_its_parent_or_group_is_a_commands() {
        let forged = Forged {
            pid: FORGED,
            group: 7,
        };
        let mut started = Started::by(&[100], &[100], forged);
        started.find(&[
            process(100, 1, 100, "noon"),
            process(FORGED, 100, 7, "noon"),
            // Leads forged's group, which would be signalled with it.
            process(7, 100, 7, "noon"),
        ]);
        let chosen = Chosen {
            groups: vec![100],
            processes: vec![7],
        };
        assert_eq!(started.chosen(), chosen);
    }

    #[test]
    fn finds_what_was_started_since_and_keeps_whom_its_parent_left() {
        let mut started = started_by(&[100], &[100]);
        started.find(&listed(&[process(101, 100, 101, "noon")]));
        // The command has ended; what it started has started another.
        let running: Vec<Process> = listed(&[
            process(101, 1, 101, "noon"),
            process(102, 101, 102, "later"),
        ])
        .into_iter()
        .filter(|p| p.pid != 100)
        .collect();
        started.find(&running);
        assert_eq!(found(&started), [101, 102]);
    }

    /// The commands 100, watched, with 101 seen in a group of its own.
    fn watched() -> Watched {
        let mut watched = Watched::new(&[100]);
        watched.started.forged = Forged {
            pid: FORGED,
            group: FORGED,
        };
        let look = Look(Ok(listed(&[process(101, 100, 101, "noon")])));
        watched.saw(look, &[100]);
        assert_eq!(found(&watched.started), [100, 101]);
        watched
    }

    #[test]
    fn who_was_seen_stays_a_commands_once_its_parent_ended() {
        let mut watched = watched();
        // 101's parent is gone, and 102 has nothing but 101 to say whose it is.
        let orphans = [
            process(1, 0, 1, "boot"),
            process(101, 1, 101, "noon"),
            process(102, 101, 102, "later"),
            process(500, 1, 500, "boot"),
        ];
        watched.saw(Look(Ok(orphans.to_vec())), &[]);
        assert_eq!(found(&watched.started), [101, 102]);
        assert_eq!(watched.started.groups, [101, 102]);
    }

    #[test]
    fn a_look_that_fails_forgets_nobody() {
        let mut watched = watched();
        watched.saw(Look(Err(no_ps())), &[]);
        assert_eq!(found(&watched.started), [100, 101]);
    }

    /// It was waited for while `ps` ran: a stranger may have its number.
    #[test]
    fn the_number_of_a_command_that_was_waited_for_meanwhile_isnt_taken_as_its() {
        let mut watched = Watched::new(&[100]);
        watched.started.forged = Forged {
            pid: FORGED,
            group: FORGED,
        };
        let look = Look(Ok(listed(&[process(101, 100, 101, "noon")])));
        watched.saw(look, &[]);
        assert_eq!(found(&watched.started), [0; 0]);
        assert_eq!(watched.started.chosen().groups, [0; 0]);
    }

    #[test]
    fn looks_come_less_often_as_a_command_goes_on() {
        let mut watched = Watched::new(&[100]);
        for pause in [200, 400, 800, 1_600, 3_000, 3_000] {
            watched.saw(Look(Err(no_ps())), &[]);
            assert_eq!(watched.pause, Duration::from_millis(pause));
        }
    }

    /// A process a test's command started, killed when the test ends.
    struct Helper(u32);

    impl Helper {
        /// Whether it runs: one that has ended and waits to be reaped, which
        /// could still be signalled, doesn't.
        async fn runs(&self) -> bool {
            running().await.unwrap().iter().any(|p| p.pid == self.0)
        }

        fn pid(&self) -> Pid {
            Pid::from_raw(i32::try_from(self.0).unwrap())
        }
    }

    impl Drop for Helper {
        fn drop(&mut self) {
            let _ = kill(self.pid(), Signal::SIGKILL);
        }
    }

    /// Run `program` in a group of its own, as a bot's command is.
    fn command(program: &str, args: &[&str]) -> Child {
        let mut cmd = Command::new(program);
        cmd.args(args).process_group(0).kill_on_drop(true);
        super::super::spawn(cmd.stdout(Stdio::piped())).unwrap()
    }

    /// [`command`], and what it started, whose number it writes.
    async fn command_with_helper(program: &str, script: &str) -> (Child, Helper) {
        let flag = if program == "perl" { "-e" } else { "-c" };
        let mut command = command(program, &[flag, script]);
        let mut line = String::new();
        let stdout = command.stdout.take().unwrap();
        BufReader::new(stdout).read_line(&mut line).await.unwrap();
        (command, Helper(line.trim().parse().unwrap()))
    }

    /// A command that ended by itself, and what it left in its group.
    async fn ended_with_helper() -> (u32, Helper) {
        let left = "sleep 60 & echo $!";
        let (mut command, helper) = command_with_helper("sh", left).await;
        let group = command.id().unwrap();
        command.wait().await.unwrap();
        assert!(helper.runs().await);
        (group, helper)
    }

    const GRACE: Duration = Duration::from_secs(5);

    fn no_ps() -> io::Error {
        io::Error::other("`ps` failed")
    }

    #[tokio::test]
    async fn if_no_look_works_only_groups_of_commands_not_waited_for_are_ended() {
        let (waited, helper) = ended_with_helper().await;
        let mut child = command("sleep", &["60"]);
        let pid = child.id().unwrap();
        let started = Started::by(&[waited, pid], &[pid], Forged::this());
        let left = end_seen_by(async || Err(no_ps()), started, GRACE).await;
        let Left::Unknown { found, .. } = left else {
            panic!("{left:?}");
        };
        assert_eq!(found, []);
        assert!(!child.wait().await.unwrap().success());
        assert!(helper.runs().await, "its group may be a stranger's by now");
    }

    #[tokio::test]
    async fn if_a_later_look_fails_who_was_found_is_named_and_left_alone() {
        // It doesn't end at the SIGTERM that the first look allows.
        let script = "use POSIX; $| = 1; if (!fork) { setsid(); $SIG{TERM} = \"IGNORE\"; \
                      print \"$$\\n\"; exec(\"sleep\", \"60\") } wait";
        let (mut child, helper) = command_with_helper("perl", script).await;
        let pid = child.id().unwrap();
        let mut looks = 0;
        let look = async || {
            looks += 1;
            if looks == 1 {
                running().await
            } else {
                Err(no_ps())
            }
        };
        let started = Started::by(&[pid], &[pid], Forged::this());
        let left = end_seen_by(look, started, GRACE).await;
        let Left::Unknown { found, .. } = left else {
            panic!("{left:?}");
        };
        let found: Vec<_> = found.iter().map(|s| (s.pid, s.name.is_some())).collect();
        assert_eq!(found, [(helper.0, true)]);
        assert!(!child.wait().await.unwrap().success());
        assert!(helper.runs().await, "no signal without a look");
    }

    #[tokio::test]
    async fn all_a_process_started_is_killed_with_it() {
        // One in a session of its own that takes no notice of SIGTERM.
        let script = "use POSIX; $| = 1; if (!fork) { setsid(); $SIG{TERM} = \"IGNORE\"; \
                      print \"$$\\n\"; exec(\"sleep\", \"60\") } wait";
        let (mut child, helper) = command_with_helper("perl", script).await;
        let mut stranger = command("sleep", &["60"]);
        kill_all_of(child.id().unwrap()).await;
        assert!(!helper.runs().await);
        assert!(!child.wait().await.unwrap().success());
        assert_eq!(stranger.try_wait().unwrap(), None, "it still runs");
        // Its number is free now.
        std::mem::forget(helper);
    }

    #[tokio::test]
    async fn whats_left_in_a_group_is_killed_unless_a_stranger_leads_it() {
        let (group, helper) = ended_with_helper().await;
        // As if its number had been a command's before.
        let mut stranger = command("sleep", &["60"]);
        let reused = stranger.id().unwrap();
        kill_left_in(&[group, reused]).await.unwrap();
        timeout(GRACE, groups_end(&[group])).await.unwrap();
        assert!(!helper.runs().await);
        // Its number is free now, so it isn't killed at the test's end.
        std::mem::forget(helper);
        assert_eq!(stranger.try_wait().unwrap(), None, "it still runs");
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
