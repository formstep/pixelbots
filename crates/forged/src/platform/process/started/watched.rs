//! Looks now and then at commands that run, so that whom they started is
//! known by the time they're stopped, also who left their groups and whose
//! parent has ended since. Whom to signal is `started.rs`'s to choose.

use super::{Forged, Left, Process, Started, end_seen_by, running};
use std::io;
use std::time::Duration;
use tokio::time::Instant;

/// The pauses between looks at commands that run: from the first to the
/// longest. A look takes `ps` some 15 ms, so all of them well under a
/// hundredth of one core.
const WATCHES: (Duration, Duration) = (Duration::from_millis(100), Duration::from_secs(3));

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

#[cfg(test)]
mod tests {
    use super::super::tests::{FORGED, found, listed, no_ps, process};
    use super::*;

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
}
