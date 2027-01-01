//! How this Mac stands with its relay, for `pixelbots phone list`
//! (docs/spec-relay.md §3.4, §4.6, §5.2): since when it's connected or gets
//! no answer, whether another Mac uses its place, and which removed phones
//! the relay still has a door for.
//!
//! It only keeps what the link found out. Nobody is let in or kept out by it.

use forge_phone::link::LinkError;
use forge_phone::relay::{Id, Why};
use forge_proto::PhoneConnection;
use jiff::Timestamp;
use std::collections::BTreeMap;

#[derive(Default)]
pub(super) struct Standing {
    connection: Connection,
    /// When another Mac last took this Mac's place.
    another_mac: Option<Timestamp>,
    /// The doors the relay may have open: those it has heard of, and those it
    /// was told since.
    open: Vec<Id>,
    /// The removed phones that had one of them.
    removed: BTreeMap<u32, Id>,
}

#[derive(Default)]
enum Connection {
    #[default]
    NotYet,
    Here {
        since: Timestamp,
    },
    Away {
        since: Timestamp,
        why: String,
    },
}

impl Standing {
    pub(super) fn connected(&mut self, now: Timestamp) {
        self.connection = Connection::Here { since: now };
    }

    /// The connection is gone, whoever ended it.
    pub(super) fn cut(&mut self) {
        if matches!(self.connection, Connection::Here { .. }) {
            self.connection = Connection::NotYet;
        }
    }

    /// The relay ended it, or doesn't answer.
    pub(super) fn lost(&mut self, why: &LinkError, now: Timestamp) {
        if matches!(why, LinkError::Closed(Why::Replaced)) {
            tracing::warn!("another Mac uses this Mac's place at the relay");
            self.another_mac = Some(now);
        }
        self.away(why.to_string(), now);
    }

    /// There's no connection, for this reason. The time is the first one's,
    /// however often it's tried since.
    pub(super) fn away(&mut self, why: String, now: Timestamp) {
        let since = match self.connection {
            Connection::Away { since, .. } => since,
            Connection::NotYet | Connection::Here { .. } => now,
        };
        self.connection = Connection::Away { since, why };
    }

    /// The relay is being told that these are the doors. On a connection
    /// that's dead and doesn't say so yet, it never hears it.
    pub(super) fn told(&mut self, doors: &[Id]) {
        let new = doors.iter().filter(|door| !self.open.contains(door));
        let new: Vec<Id> = new.copied().collect();
        self.open.extend(new);
    }

    /// The relay has heard that these are the doors, and was told no others
    /// since.
    pub(super) fn heard(&mut self, doors: Vec<Id>) {
        self.removed.retain(|_, door| doors.contains(door));
        self.open = doors;
    }

    /// Phone `number` was removed, and had this door.
    pub(super) fn removed(&mut self, number: u32, door: Id) {
        if self.open.contains(&door) {
            self.removed.insert(number, door);
        }
    }

    /// No phone is paired any more: the next one gets another place, and the
    /// relay closes this one with the connection.
    pub(super) fn leaves_its_place(&mut self) {
        self.another_mac = None;
        self.open.clear();
        self.removed.clear();
    }

    pub(super) fn another_mac(&self) -> Option<Timestamp> {
        self.another_mac
    }

    /// The removed phones the relay is still to hear of. While it's
    /// connected it's being told, and if that fails it's connected no more.
    pub(super) fn untold(&self) -> impl Iterator<Item = u32> {
        let is_here = matches!(self.connection, Connection::Here { .. });
        let removed = self.removed.keys().copied();
        removed.filter(move |_| !is_here)
    }

    pub(super) fn connection(&self) -> PhoneConnection {
        match &self.connection {
            Connection::NotYet => PhoneConnection::Connecting,
            Connection::Here { since } => PhoneConnection::Connected {
                since_ms: since.as_millisecond(),
            },
            Connection::Away { since, why } => PhoneConnection::Away {
                since_ms: since.as_millisecond(),
                why: why.clone(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use forge_phone::relay::Hex;

    const REPLACED: LinkError = LinkError::Closed(Why::Replaced);

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(second).unwrap()
    }

    fn untold(standing: &Standing) -> Vec<u32> {
        standing.untold().collect()
    }

    #[test]
    fn a_relay_that_doesnt_answer_is_away_since_the_first_try() {
        let mut standing = Standing::default();
        assert_eq!(standing.connection(), PhoneConnection::Connecting);
        standing.connected(at(1));
        let here = PhoneConnection::Connected { since_ms: 1000 };
        assert_eq!(standing.connection(), here);
        standing.cut();
        assert_eq!(standing.connection(), PhoneConnection::Connecting);
        standing.lost(&LinkError::Lost, at(5));
        standing.lost(&LinkError::NoRelay(502), at(9));
        let away = PhoneConnection::Away {
            since_ms: 5000,
            why: "no relay answers at this address: HTTP 502".into(),
        };
        standing.cut();
        assert_eq!(standing.connection(), away);
        standing.connected(at(10));
        standing.lost(&LinkError::Lost, at(11));
        let is_new = matches!(standing.connection(), PhoneConnection::Away { since_ms, .. } if since_ms == 11000);
        assert!(is_new);
    }

    /// Each throws the other out in turn, so this one is connected again
    /// half of the time.
    #[test]
    fn another_mac_is_remembered_until_this_one_leaves_its_place() {
        let mut standing = Standing::default();
        standing.lost(&LinkError::Closed(Why::Again), at(1));
        assert_eq!(standing.another_mac(), None, "only one close says so");
        standing.lost(&REPLACED, at(2));
        standing.connected(at(32));
        assert_eq!(standing.another_mac(), Some(at(2)));
        standing.lost(&REPLACED, at(62));
        assert_eq!(standing.another_mac(), Some(at(62)));
        standing.leaves_its_place();
        assert_eq!(standing.another_mac(), None);
    }

    #[test]
    fn a_removed_phone_is_untold_until_the_relay_hears_of_it() {
        let (one, two) = (Hex([1; 16]), Hex([2; 16]));
        let mut standing = Standing::default();
        standing.removed(9, Hex([9; 16]));
        standing.connected(at(1));
        standing.told(&[one, two]);
        standing.cut();
        standing.removed(1, one);
        assert_eq!(untold(&standing), [1], "and not one it never heard of");
        standing.connected(at(2));
        assert_eq!(untold(&standing), [0; 0], "it's being told");
        standing.lost(&LinkError::Lost, at(3));
        assert_eq!(untold(&standing), [1], "that failed");
        standing.connected(at(4));
        standing.told(&[two]);
        standing.lost(&LinkError::Silent, at(5));
        assert_eq!(untold(&standing), [1], "it was told and may not have heard");
        standing.connected(at(6));
        standing.heard(vec![two]);
        standing.lost(&LinkError::Lost, at(7));
        assert_eq!(untold(&standing), [0; 0]);
    }

    /// What it heard of first may be what it was told before the removal.
    #[test]
    fn a_removed_phone_is_untold_while_the_relay_heard_only_of_its_door() {
        let (one, two) = (Hex([1; 16]), Hex([2; 16]));
        let mut standing = Standing::default();
        standing.connected(at(1));
        standing.told(&[one, two]);
        standing.removed(1, one);
        standing.heard(vec![one, two]);
        standing.lost(&LinkError::Lost, at(2));
        assert_eq!(untold(&standing), [1]);
    }
}
