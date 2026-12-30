//! The connection out to the relay (docs/spec-relay.md §3.4, §5.2): its
//! life, the doors, the channels.
//!
//! One task owns the socket. It's there only while a phone is paired or a
//! pairing open, or somebody starts one. What to do comes from
//! [`State`]; this does it, and waits for no phone: each channel has a task
//! of its own, in `channels`.

use super::awake::Awake;
use super::channels::{Channels, End, Out, Over, TooMuch};
use super::serving::{Served, Service, Within};
use super::starting::{Start, Way, WontStart};
use super::state::{Expected, Look, Shared, State};
use crate::daemon::Daemon;
use crate::platform::notify::Notice;
use forge_phone::link::{FromRelay, LinkError, MacLink, Outbox};
use forge_phone::relay::{FromMac, HEALTH_PATH, Hex, Id, Refusal, RelayAddress, ToMac, Why};
use jiff::Timestamp;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until, timeout};

/// What forged calls itself to a relay.
const END: &str = concat!("forged/", env!("CARGO_PKG_VERSION"));
/// How long a relay may take to say that it's one.
const HEALTH_WITHIN: Duration = Duration::from_secs(10);
/// More bytes than that answer has.
const HEALTH_MOST: usize = 1024;
/// While something is waited for by the wall clock, it's looked at this
/// often: a timer stands still while the Mac sleeps.
const LOOKS_EVERY: Duration = Duration::from_secs(1);
/// How long the phones' channels may take to end once forged stops. What
/// isn't sent by then is cut off.
const GOODBYE_WITHIN: Duration = Duration::from_secs(2);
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
/// are asked for, until forged stops: then it leaves the relay properly.
pub(super) async fn keep(daemon: Arc<Daemon>, shared: Arc<Shared>, service: Service) {
    let mut again = Again::default();
    let mut starting: Option<(Start, Way)> = None;
    let late = service.late;
    let mut awake = Awake::new(Instant::now(), shared.now(), late);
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
            if let Some(slept) = awake.slept(Instant::now(), shared.now()) {
                again.woke(slept);
            }
            let may_connect = !look.doors.is_empty() && !look.is_looked_up;
            tokio::select! {
                () = shared.leaving.cancelled() => return,
                () = shared.changed.notified() => None,
                () = sleep_until(look_again(&shared, look.until)) => None,
                () = sleep_until(awake.next()), if may_connect => None,
                () = sleep_until(again.at), if may_connect => {
                    match shared.with(|state, _| state.way()).await {
                        Ok(way) => way.map(|way| (None, way)),
                        Err(why) => {
                            tracing::warn!("phones can't be served: {why}");
                            let no_way = move |state: &mut State, now| state.has_no_way(&why, now);
                            shared.with(no_way).await;
                            again.failed(None);
                            None
                        }
                    }
                }
            }
        };
        let Some((start, way)) = way else { continue };
        let connected = tokio::select! {
            () = shared.leaving.cancelled() => return,
            connected = MacLink::connect(&way.relay, END, &way.pass, &way.keys.place) => connected,
        };
        let (link, outbox) = match connected {
            Ok(connected) => connected,
            Err(why) => {
                tracing::info!(relay = %way.relay, "no connection to the relay: {why}");
                if let Some(start) = start {
                    let why = refused(&way.relay, start.typed.is_some(), &why);
                    shared.with(move |state, _| state.failed(start, why)).await;
                } else {
                    again.failed(Some(&why));
                    shared.with(move |state, now| state.lost(&why, now)).await;
                }
                continue;
            }
        };
        tracing::info!(relay = %way.relay, "connected to the relay");
        shared.with(State::connected).await;
        let since = Instant::now();
        let link = (link, outbox);
        let (its, whose) = (Arc::clone(&shared), Arc::clone(&daemon));
        let connection = Connection::new(way.clone(), link, its, whose, service.clone());
        if let Some(start) = start {
            shared
                .with(move |state, now| state.begin(start, way, now))
                .await;
        }
        let relay = connection.way.relay.clone();
        let ended = connection.run().await;
        shared.with(|state, _| state.cut()).await;
        // The connection saw for itself.
        awake = Awake::new(Instant::now(), shared.now(), late);
        match ended {
            Ended::Unwanted => {
                tracing::info!(%relay, "left the relay: no phone is paired");
                again = Again::default();
            }
            Ended::Lost(why) => {
                tracing::info!(%relay, "the relay is gone: {why}");
                again.lost(&why, since.elapsed());
                shared.with(move |state, now| state.lost(&why, now)).await;
            }
            Ended::Slept(slept) => {
                tracing::info!(%relay, ?slept, "the Mac slept: connecting again");
                again.woke(slept);
            }
            Ended::Starts(start, way) => starting = Some((start, *way)),
            Ended::Leaving => {
                tracing::info!(%relay, "left the relay: forged is stopping");
                return;
            }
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
    /// Not before this, whatever happens.
    least: Instant,
    /// Tries that failed since a connection lasted.
    failed: u32,
}

impl Default for Again {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            at: now,
            least: now,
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
        self.least = Instant::now() + why.map_or(Duration::ZERO, least);
        self.at = self.least.max(Instant::now() + wait);
    }

    /// The Mac slept that long: at once, as after a connection that lasted.
    /// What has to be waited in any case goes on while it sleeps.
    fn woke(&mut self, slept: Duration) {
        let now = Instant::now();
        self.failed = 0;
        self.least = self.least.checked_sub(slept).unwrap_or(now);
        self.at = self.least.max(now);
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
    /// The Mac did, for that long. The relay may have let go of it since,
    /// and the socket wouldn't say so.
    Slept(Duration),
    /// A pairing is to start by another way. Boxed, as it's much the largest.
    Starts(Start, Box<Way>),
    /// forged stops.
    Leaving,
}

/// A connection to the relay, with the phones that came in by it.
struct Connection {
    way: Way,
    link: MacLink,
    outbox: Outbox,
    channels: Channels,
    /// What the channels' tasks have for the relay.
    queue: mpsc::Receiver<Out>,
    /// Control messages, which go out before that.
    out: VecDeque<FromMac>,
    sending: Option<Out>,
    /// The doors the relay was told to have open.
    doors: Option<Vec<Id>>,
    /// How many control messages it was sent.
    said: u64,
    /// The last doors among them, and which message that was, until the
    /// relay has heard it.
    unheard: Option<(u64, Vec<Id>)>,
    awake: Awake,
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
        service: Service,
    ) -> Self {
        let (link, outbox) = link;
        let (channels, queue) = Channels::new(Arc::clone(&shared), service.reads);
        let awake = Awake::new(Instant::now(), shared.now(), service.late);
        Self {
            way,
            link,
            outbox,
            channels,
            queue,
            out: VecDeque::new(),
            sending: None,
            doors: None,
            said: 0,
            unheard: None,
            awake,
            shared,
            daemon,
            within: service.within,
        }
    }

    /// Serve the phones until it's over. No channel's task goes on then.
    async fn run(mut self) -> Ended {
        let ended = self.go_on().await;
        if matches!(ended, Ended::Leaving) {
            // Whoever isn't done by then is cut off below, as is everybody
            // if the relay goes meanwhile.
            let _ = timeout(GOODBYE_WITHIN, self.goodbye()).await;
        }
        self.channels.end_all().await;
        match ended {
            // Nobody may be there to say goodbye to.
            Ended::Lost(_) | Ended::Slept(_) => {}
            Ended::Unwanted | Ended::Starts(..) | Ended::Leaving => self.link.close().await,
        }
        ended
    }

    async fn go_on(&mut self) -> Ended {
        let mut looks = Instant::now();
        let mut is_wanted = true;
        loop {
            if let Some(slept) = self.awake.slept(Instant::now(), self.shared.now()) {
                return Ended::Slept(slept);
            }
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
                        return Ended::Starts(start, Box::new(way));
                    }
                    let begin = move |state: &mut State, now| state.begin(start, way, now);
                    self.shared.with(begin).await;
                }
            }
            if self.sending.is_none() {
                self.sending = self.out.pop_front().map(Out::Say);
            }
            if !is_wanted && self.sending.is_none() {
                return Ended::Unwanted;
            }
            let heard = tokio::select! {
                () = self.shared.leaving.cancelled() => return Ended::Leaving,
                Some(out) = self.queue.recv(), if self.sending.is_none() => {
                    self.sending = Some(out);
                    continue;
                }
                sent = send(&self.outbox, self.sending.as_ref()) => {
                    if let Err(why) = sent {
                        return Ended::Lost(why);
                    }
                    if let Some(Out::Say(what)) = self.sending.take() {
                        self.said(what).await;
                    }
                    continue;
                }
                () = self.shared.changed.notified() => {
                    looks = Instant::now();
                    continue;
                }
                () = sleep_until(looks.min(self.awake.next())) => continue,
                over = self.channels.ended() => {
                    self.over(&over).await;
                    continue;
                }
                heard = self.link.next() => heard,
            };
            match heard {
                Ok(FromRelay::Control(ToMac::Open { ch, door })) => self.opened(ch, door).await,
                Ok(FromRelay::Control(ToMac::Closed { ch })) => {
                    self.channels.end(ch, End::Left).await;
                }
                Ok(FromRelay::Piece(ch, bytes)) => self.piece(ch, bytes).await,
                Ok(FromRelay::Heard(said)) => self.heard(said).await,
                Err(why) => return Ended::Lost(why),
            }
        }
    }

    /// Send what the channels' tasks still have, until each has ended. They
    /// know that forged stops. Nobody new is let in, and nothing that comes
    /// is read. A phone that's removed meanwhile is cut off as ever: its task
    /// asks no more whether it may go on.
    async fn goodbye(&mut self) -> Result<(), LinkError> {
        loop {
            if self.sending.is_none() {
                self.sending = self.out.pop_front().map(Out::Say);
            }
            if self.sending.is_none() && self.channels.is_empty() {
                match self.queue.try_recv() {
                    Ok(last) => self.sending = Some(last),
                    Err(_) => return Ok(()),
                }
            }
            tokio::select! {
                // A removal comes before the next piece.
                biased;
                () = self.shared.changed.notified() => {
                    let look = self.shared.look().await;
                    tell_you(&self.daemon, &look);
                    self.heed(look).await;
                }
                Some(out) = self.queue.recv(), if self.sending.is_none() => {
                    self.sending = Some(out);
                }
                sent = send(&self.outbox, self.sending.as_ref()) => {
                    sent?;
                    self.sending = None;
                }
                over = self.channels.ended() => self.over(&over).await,
                heard = self.link.next() => drop(heard?),
            }
        }
    }

    /// The link took a control message, which the relay may never get.
    async fn said(&mut self, what: FromMac) {
        self.said += 1;
        if let FromMac::Doors { doors } = what {
            self.unheard = Some((self.said, doors.clone()));
            let told = move |state: &mut State, now| state.told(&doors, now);
            self.shared.with(told).await;
        }
    }

    /// The first `said` control messages reached the relay's end of the
    /// socket, which counts as heard.
    async fn heard(&mut self, said: u64) {
        let doors = self.unheard.take_if(|(which, _)| *which <= said);
        if let Some((_, doors)) = doors {
            self.shared.with(|state, _| state.heard(doors)).await;
        }
    }

    /// Open and close the doors that `look` says, and send its answers.
    async fn heed(&mut self, look: Look) {
        let Look { doors, answers, .. } = look;
        if self.doors.as_ref() != Some(&doors) {
            // The relay closes the sockets that came by the others.
            for ch in self.channels.not_by(&doors) {
                self.channels.end(ch, End::Shut).await;
            }
            self.doors = Some(doors.clone());
            self.out.push_back(FromMac::Doors { doors });
        }
        for (own, answer) in answers {
            self.channels.answer(own, answer);
        }
    }

    async fn opened(&mut self, ch: u32, door: Id) {
        // The newer wins, also if the relay doesn't say that the older went.
        for its in self.channels.before(ch, door) {
            self.end(its, End::Replaced).await;
        }
        let own = self.shared.next_channel();
        let opened = move |state: &mut State, now| state.opened(own, door, now);
        let who = self.shared.with(opened).await;
        let served = who.and_then(|who: Expected| {
            let mac = &self.way.keys.mac;
            let served = Served::new(mac, door, who, self.within, Instant::now());
            served
                .inspect_err(|why| tracing::warn!("no channel for a phone: {why}"))
                .ok()
        });
        match served {
            Some(served) => self.channels.serve(ch, own, served),
            None => self.out.push_back(FromMac::Close { ch }),
        }
    }

    /// End channel `ch` from here.
    async fn end(&mut self, ch: u32, why: End) {
        self.channels.end(ch, why).await;
        self.out.push_back(FromMac::Close { ch });
    }

    /// A channel's task ended by itself.
    async fn over(&mut self, over: &Over) {
        if !over.is_told {
            self.out.push_back(FromMac::Close { ch: over.ch });
        }
        self.channels.forget(over).await;
    }

    async fn piece(&mut self, ch: u32, bytes: Vec<u8>) {
        if let Err(TooMuch) = self.channels.piece(ch, bytes) {
            tracing::warn!("a phone's channel was closed: it sent too much at once");
            self.end(ch, End::TooMuch).await;
        }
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
