//! The connection out to the relay (docs/spec-relay.md §3.4, §5.2): its
//! life, the doors, the channels.
//!
//! One task owns the socket. It's there only while a phone is paired or a
//! pairing open, or somebody starts one. What to do comes from
//! [`State`]; this does it.

use super::serving::{Said, Served, Within};
use super::starting::{Start, Way, WontStart};
use super::state::{Expected, Look, Shared, State};
use crate::daemon::Daemon;
use crate::platform::notify::Notice;
use forge_phone::link::{FromRelay, LinkError, MacLink, Outbox};
use forge_phone::relay::{FromMac, HEALTH_PATH, Hex, Id, Refusal, RelayAddress, ToMac, Why};
use jiff::Timestamp;
use std::collections::{BTreeMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{Instant, sleep_until};

/// What forged calls itself to a relay.
const END: &str = concat!("forged/", env!("CARGO_PKG_VERSION"));
/// How long a relay may take to say that it's one.
const HEALTH_WITHIN: Duration = Duration::from_secs(10);
/// More bytes than that answer has.
const HEALTH_MOST: usize = 1024;
/// While something is waited for by the wall clock, it's looked at this
/// often: a timer stands still while the Mac sleeps.
const LOOKS_EVERY: Duration = Duration::from_secs(1);
/// With nothing to wait for. Something else rings first.
const NEVER: Duration = Duration::from_secs(3600);

/// Ask whether a relay is at this address, without telling it anything.
pub(super) async fn is_a_relay(relay: &RelayAddress) -> Result<(), WontStart> {
    let no = |why: String| WontStart::NoAnswer(relay.clone(), why);
    // In the clear on this Mac alone.
    let scheme = if relay.is_here() { "http" } else { "https" };
    let url = format!("{scheme}://{relay}{HEALTH_PATH}");
    let asked = async {
        let http = forge_mcp::http::client(&url)?;
        let mut answer = http.get(&url).send().await?.error_for_status()?;
        let mut said = Vec::new();
        while let Some(more) = answer.chunk().await? {
            said.extend(more);
            if said.len() > HEALTH_MOST {
                break;
            }
        }
        Ok::<_, reqwest::Error>(said)
    };
    let said = tokio::time::timeout(HEALTH_WITHIN, asked).await;
    let said = said
        .map_err(|_late| no("no answer within 10 seconds".into()))?
        .map_err(|why| no(why.without_url().to_string()))?;
    let said: Option<serde_json::Value> = serde_json::from_slice(&said).ok();
    if said.is_some_and(|said| said["relay"] == 1) {
        return Ok(());
    }
    Err(no("something else is there".into()))
}

/// Keep the connection as long as it's needed, and start the pairings that
/// are asked for. It never ends by itself.
pub(super) async fn keep(daemon: Arc<Daemon>, shared: Arc<Shared>, within: Within) {
    let mut again = Again::default();
    let mut starting: Option<(Start, Way)> = None;
    loop {
        let way = if let Some((start, way)) = starting.take() {
            Some((Some(start), way))
        } else {
            let look = shared.look().await;
            tell_you(&daemon, &look);
            if look.is_ready {
                starting = shared.with(|state, _| state.take_ready()).await;
                continue;
            }
            let may_connect = !look.doors.is_empty() && !look.is_looked_up;
            tokio::select! {
                () = shared.changed.notified() => None,
                () = sleep_until(look_again(&shared, look.until)) => None,
                () = sleep_until(again.at), if may_connect => {
                    match shared.with(|state, _| state.way()).await {
                        Ok(way) => way.map(|way| (None, way)),
                        Err(why) => {
                            tracing::warn!("phones can't be served: {why}");
                            again.failed(None);
                            None
                        }
                    }
                }
            }
        };
        let Some((start, way)) = way else { continue };
        let connected = MacLink::connect(&way.relay, END, &way.pass, &way.keys.place).await;
        let (link, outbox) = match connected {
            Ok(connected) => connected,
            Err(why) => {
                tracing::info!(relay = %way.relay, "no connection to the relay: {why}");
                if let Some(start) = start {
                    let why = refused(&way.relay, start.typed.is_some(), &why);
                    shared.with(move |state, _| state.failed(start, why)).await;
                } else {
                    again.failed(Some(&why));
                }
                continue;
            }
        };
        tracing::info!(relay = %way.relay, "connected to the relay");
        let since = Instant::now();
        let link = (link, outbox);
        let (its, whose) = (Arc::clone(&shared), Arc::clone(&daemon));
        let connection = Connection::new(way.clone(), link, its, whose, within);
        if let Some(start) = start {
            shared
                .with(move |state, now| state.begin(start, way, now))
                .await;
        }
        let relay = connection.way.relay.clone();
        let ended = connection.run().await;
        shared.with(|state, _| state.cut()).await;
        match ended {
            Ended::Unwanted => {
                tracing::info!(%relay, "left the relay: no phone is paired");
                again = Again::default();
            }
            Ended::Lost(why) => {
                tracing::info!(%relay, "the relay is gone: {why}");
                again.lost(&why, since.elapsed());
            }
            Ended::Starts(start, way) => starting = Some((start, *way)),
        }
    }
}

/// When to look again, if nothing happens before.
fn look_again(shared: &Shared, until: Option<Timestamp>) -> Instant {
    let left = until.map_or(NEVER, |until| {
        let left = until.duration_since(shared.now());
        Duration::try_from(left).map_or(Duration::ZERO, |left| left.min(LOOKS_EVERY))
    });
    Instant::now() + left
}

/// The Mac says which phone was paired, whoever started it. Not by its name:
/// that's the phone's own words.
fn tell_you(daemon: &Arc<Daemon>, look: &Look) {
    for number in &look.paired {
        let notice = Notice {
            title: "Forge".into(),
            subtitle: String::new(),
            body: format!("A phone was paired with Forge (phone {number})"),
        };
        let notices = daemon.cfg.notices.clone();
        daemon.in_background(async move {
            if let Err(why) = notices.show(notice).await {
                tracing::warn!("a notification wasn't shown: {why}");
            }
        });
    }
}

fn refused(relay: &RelayAddress, is_typed: bool, why: &LinkError) -> WontStart {
    match why {
        LinkError::Refused(Refusal::Pass) if is_typed => WontStart::PassRefused(relay.clone()),
        LinkError::Refused(Refusal::Pass) => WontStart::KeptPassRefused(relay.clone()),
        why => WontStart::NoAnswer(relay.clone(), why.to_string()),
    }
}

/// When to connect again.
#[derive(Debug)]
struct Again {
    at: Instant,
    /// Tries that failed since a connection lasted.
    failed: u32,
}

impl Default for Again {
    fn default() -> Self {
        Self {
            at: Instant::now(),
            failed: 0,
        }
    }
}

impl Again {
    const MOST: Duration = Duration::from_secs(60);

    /// A connection that lasted `held` is gone: at once the first time.
    fn lost(&mut self, why: &LinkError, held: Duration) {
        if held >= Self::MOST {
            self.failed = 0;
        }
        if self.failed == 0 && least(why).is_zero() {
            self.failed = 1;
            self.at = Instant::now();
        } else {
            self.failed(Some(why));
        }
    }

    fn failed(&mut self, why: Option<&LinkError>) {
        let wait = Duration::from_secs(1 << self.failed.min(6)).min(Self::MOST);
        self.failed = self.failed.saturating_add(1);
        // 20 % more or less, so that many Macs don't come at once.
        let chance = Hex::<1>::generate().map_or(0.5, |byte| f64::from(byte.0[0]) / 255.0);
        let wait = wait.mul_f64(0.8 + 0.4 * chance);
        self.at = Instant::now() + wait.max(why.map_or(Duration::ZERO, least));
    }
}

/// The least to wait after that, whatever was before.
fn least(why: &LinkError) -> Duration {
    match why {
        // Another Mac has this Mac's place: they'd throw each other out.
        LinkError::Closed(Why::Replaced) => Duration::from_secs(30),
        LinkError::Closed(Why::TooMany) | LinkError::Refused(Refusal::SlowDown) => {
            Duration::from_secs(60)
        }
        _ => Duration::ZERO,
    }
}

/// Why a connection isn't there any more.
enum Ended {
    Unwanted,
    Lost(LinkError),
    /// A pairing is to start by another way. Boxed, as it's much the largest.
    Starts(Start, Box<Way>),
}

/// What goes to the relay next.
enum Out {
    Say(FromMac),
    Piece(u32, Vec<u8>),
}

/// A connection to the relay, with the phones that came in by it.
struct Connection {
    way: Way,
    link: MacLink,
    outbox: Outbox,
    served: BTreeMap<u32, Served>,
    /// Goes out before what the channels hold: control messages, and the
    /// last words of channels that are gone.
    out: VecDeque<Out>,
    sending: Option<Out>,
    /// The doors the relay was told to have open.
    doors: Option<Vec<Id>>,
    shared: Arc<Shared>,
    daemon: Arc<Daemon>,
    within: Within,
}

impl Connection {
    /// The `link` that was made by `way`, with nobody in yet.
    fn new(
        way: Way,
        link: (MacLink, Outbox),
        shared: Arc<Shared>,
        daemon: Arc<Daemon>,
        within: Within,
    ) -> Self {
        let (link, outbox) = link;
        Self {
            way,
            link,
            outbox,
            served: BTreeMap::new(),
            out: VecDeque::new(),
            sending: None,
            doors: None,
            shared,
            daemon,
            within,
        }
    }

    async fn run(mut self) -> Ended {
        let mut looks = Instant::now();
        let mut is_wanted = true;
        loop {
            if Instant::now() >= looks || !is_wanted {
                let look = self.shared.look().await;
                looks = look_again(&self.shared, look.until);
                is_wanted = look.starts || !look.doors.is_empty();
                tell_you(&self.daemon, &look);
                let is_ready = look.is_ready;
                self.heed(look).await;
                let ready = |state: &mut State, _| state.take_ready();
                if is_ready && let Some((start, way)) = self.shared.with(ready).await {
                    if way != self.way {
                        self.link.close().await;
                        return Ended::Starts(start, Box::new(way));
                    }
                    let begin = move |state: &mut State, now| state.begin(start, way, now);
                    self.shared.with(begin).await;
                }
            }
            self.give_up_late().await;
            if self.sending.is_none() {
                self.sending = self.next_out();
            }
            if !is_wanted && self.sending.is_none() {
                self.link.close().await;
                return Ended::Unwanted;
            }
            let deadlines = self.served.values().filter_map(Served::until);
            let due = deadlines.chain([looks]).min().unwrap_or(looks);
            let heard = tokio::select! {
                sent = send(&self.outbox, self.sending.as_ref()) => {
                    if let Err(why) = sent {
                        return Ended::Lost(why);
                    }
                    let sent = self.sending.take();
                    if matches!(sent, Some(Out::Say(FromMac::Doors { .. }))) {
                        self.shared.with(State::doors_are_open).await;
                    }
                    continue;
                }
                () = self.shared.changed.notified() => {
                    looks = Instant::now();
                    continue;
                }
                () = sleep_until(due) => continue,
                heard = self.link.next() => heard,
            };
            match heard {
                Ok(FromRelay::Control(ToMac::Open { ch, door })) => self.opened(ch, door).await,
                Ok(FromRelay::Control(ToMac::Closed { ch })) => self.closed(ch).await,
                Ok(FromRelay::Piece(ch, bytes)) => self.piece(ch, &bytes).await,
                Err(why) => return Ended::Lost(why),
            }
        }
    }

    /// Open and close the doors that `look` says, and send its answers.
    async fn heed(&mut self, look: Look) {
        let Look { doors, answers, .. } = look;
        if self.doors.as_ref() != Some(&doors) {
            // The relay closes the sockets that came by the others.
            self.served.retain(|_, served| doors.contains(&served.door));
            self.doors = Some(doors.clone());
            self.out.push_back(Out::Say(FromMac::Doors { doors }));
        }
        for (ch, answer) in answers {
            if let Some(served) = self.served.get_mut(&ch)
                && let Err(why) = served.last_answer(&answer)
            {
                tracing::info!("a pairing's answer wasn't sent: {why}");
                self.end(ch).await;
            }
        }
    }

    fn next_out(&mut self) -> Option<Out> {
        self.out.pop_front().or_else(|| {
            let mut channels = self.served.iter_mut();
            channels.find_map(|(ch, served)| Some(Out::Piece(*ch, served.next_piece()?)))
        })
    }

    async fn give_up_late(&mut self) {
        let now = Instant::now();
        let late = self.served.iter().filter(|(_, served)| served.is_late(now));
        let late: Vec<u32> = late.map(|(ch, _)| *ch).collect();
        for ch in late {
            let number = self.served.get(&ch).and_then(Served::number);
            tracing::info!(
                number,
                "a phone's channel was closed: it said nothing in time"
            );
            self.end(ch).await;
        }
    }

    async fn opened(&mut self, ch: u32, door: Id) {
        // The newer wins, also if the relay doesn't say that the older went.
        let same = |served: &Served| served.door == door;
        let older = self.served.iter().filter(|(its, s)| same(s) || **its == ch);
        let older: Vec<u32> = older.map(|(its, _)| *its).collect();
        for its in older {
            self.end(its).await;
        }
        let opened = move |state: &mut State, now| state.opened(ch, door, now);
        let who = self.shared.with(opened).await;
        let served = who.and_then(|who: Expected| {
            let mac = &self.way.keys.mac;
            let served = Served::new(mac, door, who, self.within, Instant::now());
            served
                .inspect_err(|why| tracing::warn!("no channel for a phone: {why}"))
                .ok()
        });
        match served {
            Some(served) => drop(self.served.insert(ch, served)),
            None => self.out.push_back(Out::Say(FromMac::Close { ch })),
        }
    }

    /// The relay says that channel `ch` is gone.
    async fn closed(&mut self, ch: u32) {
        if let Some(served) = self.served.remove(&ch) {
            left(&self.shared, ch, served).await;
        }
    }

    /// End channel `ch` from here, with its last words.
    async fn end(&mut self, ch: u32) {
        let Some(mut served) = self.served.remove(&ch) else {
            return;
        };
        while let Some(piece) = served.next_piece() {
            self.out.push_back(Out::Piece(ch, piece));
        }
        self.out.push_back(Out::Say(FromMac::Close { ch }));
        left(&self.shared, ch, served).await;
    }

    async fn piece(&mut self, ch: u32, bytes: &[u8]) {
        let Some(served) = self.served.get_mut(&ch) else {
            return;
        };
        let is_new = served.received(bytes, Instant::now());
        if is_new && let Some(number) = served.number() {
            let came_in = move |state: &mut State, now| state.came_in(number, now);
            if !self.shared.with(came_in).await {
                return self.end(ch).await;
            }
            tracing::info!(number, "a phone connected");
        }
        while let Some(served) = self.served.get_mut(&ch) {
            let line = match served.next_line() {
                Ok(Some(line)) => line,
                Ok(None) => return,
                Err(why) => {
                    if served.proven().is_none() {
                        let number = served.number();
                        tracing::info!(number, "a phone's handshake failed: {why}");
                    }
                    return self.end(ch).await;
                }
            };
            if let Err(why) = self.line(ch, line).await {
                // Too much waits: a line is never left out instead.
                tracing::warn!("a phone's channel was dropped: {why}");
                if let Some(served) = self.served.remove(&ch) {
                    self.out.push_back(Out::Say(FromMac::Close { ch }));
                    left(&self.shared, ch, served).await;
                }
            }
        }
    }

    async fn line(&mut self, ch: u32, line: String) -> Result<(), forge_phone::Error> {
        let Some(served) = self.served.get_mut(&ch) else {
            return Ok(());
        };
        let Some(number) = served.number() else {
            if let Some(key) = served.proven() {
                served.has_asked();
                let said = move |state: &mut State, now| state.line(ch, &line, key, now);
                self.shared.with(said).await;
            }
            return Ok(());
        };
        if let Said::Hello(id, hello) = served.line(&line, Instant::now())? {
            let answer = self.shared.with(move |state, _| state.hello(number)).await;
            served.welcome(id, &hello, &answer, Instant::now())?;
        }
        Ok(())
    }
}

/// What was served on channel `ch` isn't any more.
async fn left(shared: &Arc<Shared>, ch: u32, served: Served) {
    match served.number() {
        Some(number) if served.proven().is_some() => tracing::info!(number, "a phone left"),
        Some(_) => {}
        None => shared.with(move |state, _| state.closed(ch)).await,
    }
}

/// Queue `what` for the relay; with nothing to send, it never ends.
async fn send(outbox: &Outbox, what: Option<&Out>) -> Result<(), LinkError> {
    match what {
        Some(Out::Say(what)) => outbox.say(what).await,
        Some(Out::Piece(ch, piece)) => outbox.piece(*ch, piece).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests;
