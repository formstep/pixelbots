//! The reader (ADR 37): pages read in a Chrome of yours by Forge's own
//! extension, on the sites you let it, and nowhere else; and steps taken in
//! tabs that stay open ([`steps`], ADR 43).
//!
//! The extension asks: each time it's free it says what the last page said
//! and waits for what's next ([`Reader::next`]). Whoever wants a page
//! read ([`Reader::open`]) waits for a turn, as Chrome does one thing at a
//! time and leaves a site some seconds between two pages. Chrome itself keeps the
//! extension's tabs to your sites; the look here refuses the others before anything
//! opens. Who may read, and what of it a bot sees, isn't decided here.

pub mod host;
mod sites;
mod steps;

pub use sites::Sites;
pub use steps::{Reach, Stepped};

use forge_core::browser::{PageUrl, Step};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, sleep_until, timeout};

/// How long the extension waits for an address before it's told there's
/// none and asks again.
const POLL: Duration = Duration::from_secs(25);
/// How long Chrome may take over a page once it has it.
const READ: Duration = Duration::from_secs(60);
/// How long the extension may take to ask again.
const AGAIN: Duration = Duration::from_secs(5);
/// How long a site is left alone between two pages.
const PACE: Duration = Duration::from_secs(8);
/// How long a site that turned Chrome away is left alone.
const REST: Duration = Duration::from_secs(30 * 60);
/// How many 403s in a row turn Chrome away: one may be about its page only.
/// A 429 does at once.
const TURNED_AWAY: u32 = 2;

/// A page as Chrome showed it, or as a step left it: its text is then what
/// the step has to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub url: String,
    pub title: String,
    pub status: Option<u16>,
    pub text: String,
}

/// What the extension says as it asks for the next page.
#[derive(Debug)]
pub struct Asking {
    /// The Chrome profile it's in.
    pub profile: String,
    /// The sites you let it read there, and act on.
    pub sites: Sites,
    /// What became of the page it was given: its id, and the page or why
    /// Chrome didn't read it.
    pub done: Option<(u64, Result<Page, String>)>,
}

/// What the extension does next.
#[derive(Debug, PartialEq, Eq)]
pub enum ToDo {
    /// Read a page in a tab of its own.
    Read {
        id: u64,
        url: String,
        /// How many seconds its words must stay the same first.
        settle: Option<u8>,
    },
    /// Take a step in the tab of that name.
    Step { id: u64, tab: String, what: Step },
    /// Close the tabs of those names. It isn't answered.
    Close(Vec<String>),
}

/// Another Chrome profile is the reader.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error(
    "another Chrome profile is the reader now; remove Forge Reader from the one that shouldn't be"
)]
pub struct Taken;

/// Why a page wasn't opened, or wasn't read once it was.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    #[error(
        "Forge Reader isn't connected: Chrome must be open with the profile it's in \
         (`forge reader status`; `forge reader install` sets it up)"
    )]
    NotThere,
    #[error(
        "`{0}` isn't a site Forge Reader may read; only the person using Forge adds one, in the \
         extension's settings in Chrome"
    )]
    NotAllowed(String),
    #[error(
        "bots may read `{0}` but not click or type there; only the person using Forge switches \
         that on, in Forge Reader's settings in Chrome"
    )]
    NotSwitchedOn(String),
    #[error(
        "`{0}` isn't switched on in Forge Reader's settings any more; run it again to ask about it"
    )]
    SwitchedOff(String),
    #[error(
        "the Forge Reader in Chrome is an older one that can't do that: run `forge reader \
         install`, then reload it on chrome://extensions"
    )]
    TooOld,
    #[error("there's no page open in Chrome; open one with `forge browser chrome goto <address>`")]
    NoTab,
    #[error("`{site}` turned Chrome away, so Forge leaves it alone for {} more min", minutes(.left))]
    Resting { site: String, left: Duration },
    /// Only its site is said: the address may carry a sign-in.
    #[error("the page sent Chrome on to `{}`, which Forge Reader may not read", .0.host())]
    SentOn(PageUrl),
    #[error("Chrome didn't read it: {0}")]
    Failed(String),
    /// A step the extension, or the page, wouldn't take.
    #[error("{0}")]
    NotDone(String),
    #[error("Chrome didn't answer within {} s", READ.as_secs())]
    NoAnswer,
}

fn minutes(left: &Duration) -> u64 {
    left.as_secs().div_ceil(60)
}

#[derive(Debug, Default)]
pub struct Reader {
    state: Mutex<State>,
    /// Told when a page waits to be read, or the extension asks anew.
    changed: watch::Sender<()>,
    /// Whose page Chrome reads now; the others wait in line.
    turn: tokio::sync::Mutex<()>,
}

#[derive(Debug, Default)]
struct State {
    chrome: Option<Chrome>,
    page: Option<Waiting>,
    /// What Chrome was given last. Whoever asked for it may be gone.
    given: Option<Given>,
    visits: HashMap<String, Visits>,
    /// The tabs that stay open, by name, and the page each is on.
    tabs: HashMap<String, PageUrl>,
    /// The ones to close.
    closing: Vec<String>,
    /// The last page's id.
    pages: u64,
}

/// The Chrome the extension is in.
#[derive(Debug)]
struct Chrome {
    profile: String,
    sites: Sites,
    /// Which of its requests is the last: an older one is answered with
    /// nothing.
    asked: u64,
    /// It's taken to be there until then.
    until: Instant,
}

/// What Chrome is asked for.
#[derive(Debug, Clone)]
enum Work {
    Read { url: PageUrl, settle: Option<u8> },
    Step { tab: String, what: Step },
}

impl Work {
    /// Whether it opens an address: a site is left alone for a while
    /// between two.
    fn opens(&self) -> bool {
        matches!(
            self,
            Self::Read { .. }
                | Self::Step {
                    what: Step::Goto(_),
                    ..
                }
        )
    }
}

/// What Chrome was given.
#[derive(Debug)]
struct Given {
    id: u64,
    /// The site it's on.
    site: String,
    /// The tab it's a step in, unless that was closed meanwhile.
    tab: Option<String>,
}

/// The page or the step whose turn it is.
#[derive(Debug)]
struct Waiting {
    id: u64,
    work: Work,
    site: String,
    /// Told as the extension takes it, with the page its tab is on then, if
    /// it's a step in one; gone once it has.
    taken: Option<oneshot::Sender<Option<PageUrl>>>,
    reply: oneshot::Sender<Result<Page, String>>,
}

/// What one of the extension's requests is told.
enum Answer {
    Do(ToDo),
    NoneYet,
    /// Nothing: a later one gets the pages.
    AskedAnew,
}

/// How a site's pages went.
#[derive(Debug)]
struct Visits {
    /// None is opened before then.
    next: Instant,
    /// How many it refused in a row.
    refused: u32,
}

impl State {
    /// The site `url` is on, and when it may be opened.
    fn allowed(&self, url: &PageUrl, now: Instant) -> Result<(String, Instant), ReadError> {
        let chrome = self.here(now).ok_or(ReadError::NotThere)?;
        let site = chrome
            .sites
            .of(url)
            .ok_or_else(|| ReadError::NotAllowed(url.host().into()))?;
        match self.visits.get(site) {
            Some(visits) if visits.refused >= TURNED_AWAY && visits.next > now => {
                Err(ReadError::Resting {
                    site: site.into(),
                    left: visits.next - now,
                })
            }
            Some(visits) => Ok((site.into(), visits.next.max(now))),
            None => Ok((site.into(), now)),
        }
    }

    fn here(&self, now: Instant) -> Option<&Chrome> {
        self.chrome.as_ref().filter(|chrome| chrome.until > now)
    }

    /// A page of `site` is opened.
    fn opened(&mut self, site: &str, now: Instant) {
        let visits = self.visits(site, now);
        // It's opened again only once its rest is over.
        if visits.refused >= TURNED_AWAY {
            visits.refused = 0;
        }
        visits.next = now + PACE;
    }

    /// `site` answered with `status`, if that's known.
    fn answered(&mut self, site: &str, status: Option<u16>, now: Instant) {
        let visits = self.visits(site, now);
        visits.refused = match status {
            Some(429) => TURNED_AWAY,
            Some(403) => visits.refused + 1,
            Some(_) => 0,
            None => visits.refused,
        };
        let turned_away = visits.refused >= TURNED_AWAY;
        visits.next = now + if turned_away { REST } else { PACE };
    }

    fn visits(&mut self, site: &str, now: Instant) -> &mut Visits {
        self.visits.entry(site.into()).or_insert(Visits {
            next: now,
            refused: 0,
        })
    }
}

impl Reader {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The sites it may read, and act on, if the extension is there.
    pub fn sites(&self) -> Option<Sites> {
        self.state()
            .here(Instant::now())
            .map(|chrome| chrome.sites.clone())
    }

    /// The extension's request: take what the last page said, and wait for
    /// what's next. `None` when nothing came up for a while, or it asked
    /// anew.
    pub async fn next(&self, asking: Asking) -> Result<Option<ToDo>, Taken> {
        let mut changed = self.changed.subscribe();
        let until = Instant::now() + POLL;
        let asked = self.asks(asking, until + AGAIN)?;
        // One it left open, as Chrome had gone, ends.
        self.changed.send_replace(());
        loop {
            changed.borrow_and_update();
            match self.answer(asked) {
                Answer::Do(next) => return Ok(Some(next)),
                Answer::AskedAnew => return Ok(None),
                Answer::NoneYet => {}
            }
            tokio::select! {
                _ = changed.changed() => {}
                () = sleep_until(until) => return Ok(None),
            }
        }
    }

    /// Note who asks, and what the last page said; the request's number.
    fn asks(&self, asking: Asking, until: Instant) -> Result<u64, Taken> {
        let mut state = self.state();
        let here = state.here(Instant::now());
        if here.is_some_and(|chrome| chrome.profile != asking.profile) {
            return Err(Taken);
        }
        let asked = state.chrome.as_ref().map_or(0, |chrome| chrome.asked) + 1;
        state.chrome = Some(Chrome {
            profile: asking.profile,
            sites: asking.sites,
            asked,
            until,
        });
        if let Some((id, said)) = asking.done
            && let Some(given) = state.given.take_if(|given| given.id == id)
        {
            if let Ok(page) = &said {
                // One site may have sent Chrome on to another, which answered.
                let at = PageUrl::parse(&page.url).ok();
                let chrome = state.chrome.as_ref();
                let landed = at.and_then(|at| Some((chrome?.sites.of(&at)?.to_string(), at)));
                let (site, at) = landed.map_or((given.site, None), |(site, at)| (site, Some(at)));
                // A step that loaded no page says nothing of its site.
                if given.tab.is_none() || page.status.is_some() {
                    state.answered(&site, page.status, Instant::now());
                }
                if let Some(tab) = given.tab {
                    state.tab_is_on(tab, at);
                }
            }
            if let Some(page) = state.page.take_if(|page| page.id == id) {
                // Whoever asked for it may have stopped waiting.
                let _gone = page.reply.send(said);
            }
        }
        Ok(asked)
    }

    /// What there is for the extension's request `asked` now.
    fn answer(&self, asked: u64) -> Answer {
        let mut state = self.state();
        let State {
            chrome,
            page,
            tabs,
            closing,
            ..
        } = &mut *state;
        let Some(chrome) = chrome.as_mut().filter(|chrome| chrome.asked == asked) else {
            return Answer::AskedAnew;
        };
        if !closing.is_empty() {
            return Answer::Do(ToDo::Close(std::mem::take(closing)));
        }
        let Some(page) = page.as_mut() else {
            return Answer::NoneYet;
        };
        let Some(taken) = page.taken.take() else {
            return Answer::NoneYet;
        };
        let on = match &page.work {
            Work::Read { .. } => None,
            Work::Step { tab, .. } => tabs.get(tab).cloned(),
        };
        // Whoever asked for it may have stopped waiting.
        let _gone = taken.send(on);
        let now = Instant::now();
        chrome.until = now + READ + AGAIN;
        let (id, work, site) = (page.id, page.work.clone(), page.site.clone());
        if work.opens() {
            state.opened(&site, now);
        }
        let (tab, next) = match work {
            Work::Read { url, settle } => {
                let url = url.to_string();
                (None, ToDo::Read { id, url, settle })
            }
            Work::Step { tab, what } => (Some(tab.clone()), ToDo::Step { id, tab, what }),
        };
        state.given = Some(Given { id, site, tab });
        Answer::Do(next)
    }

    /// Read a page in your Chrome, when it's its turn, once its words have
    /// stayed the same for `settle` seconds.
    pub async fn read(&self, url: &PageUrl, settle: Option<u8>) -> Result<Page, ReadError> {
        self.open(url, settle).await?.page().await
    }

    /// Have your Chrome open a page, when it's its turn: once this gives
    /// one, Chrome has the address, and what's said of the page can hold its
    /// own words. Dropped, it gives its turn back.
    pub async fn open(&self, url: &PageUrl, settle: Option<u8>) -> Result<Opened<'_>, ReadError> {
        let work = Work::Read {
            url: url.clone(),
            settle,
        };
        let may = |state: &State, now| {
            let allowed = state.allowed(url, now)?;
            // One from before would read it too early, and not say so.
            let waits = settle.is_none() || state.here(now).is_some_and(|c| c.sites.can_act());
            if waits {
                Ok(allowed)
            } else {
                Err(ReadError::TooOld)
            }
        };
        self.give(work, may).await
    }

    /// Give Chrome some `work` when it's its turn, if it `may` be done: on
    /// which site, and when.
    async fn give(
        &self,
        work: Work,
        may: impl Fn(&State, Instant) -> Result<(String, Instant), ReadError>,
    ) -> Result<Opened<'_>, ReadError> {
        let turn = self.turn.lock().await;
        let (_, when) = may(&self.state(), Instant::now())?;
        sleep_until(when).await;
        // You may have taken the site away meanwhile.
        let (site, _) = may(&self.state(), Instant::now())?;
        let (taken, opens) = oneshot::channel();
        let (reply, said) = oneshot::channel();
        let waiting = self.wait_for(work, site, taken, reply);
        // Chrome may still read a page whose run was stopped.
        let Ok(Ok(on)) = timeout(READ + AGAIN, opens).await else {
            return Err(ReadError::NotThere);
        };
        Ok(Opened {
            on,
            waiting,
            said,
            _turn: turn,
        })
    }

    /// Have the extension told of some work on `site`, until what's returned
    /// is dropped.
    fn wait_for(
        &self,
        work: Work,
        site: String,
        taken: oneshot::Sender<Option<PageUrl>>,
        reply: oneshot::Sender<Result<Page, String>>,
    ) -> StopsWaiting<'_> {
        let mut state = self.state();
        state.pages += 1;
        state.page = Some(Waiting {
            id: state.pages,
            work,
            site,
            taken: Some(taken),
            reply,
        });
        drop(state);
        self.changed.send_replace(());
        StopsWaiting(self)
    }
}

/// A page Chrome has the address of. Dropped, nobody waits for it.
#[derive(Debug)]
pub struct Opened<'a> {
    /// The page its tab was on as Chrome took it, if it's a step in one.
    on: Option<PageUrl>,
    waiting: StopsWaiting<'a>,
    said: oneshot::Receiver<Result<Page, String>>,
    _turn: tokio::sync::MutexGuard<'a, ()>,
}

impl Opened<'_> {
    /// What Chrome says of it, on a site of yours.
    pub async fn page(self) -> Result<Page, ReadError> {
        let page = match timeout(READ, self.said).await {
            Ok(Ok(Ok(page))) => page,
            Ok(Ok(Err(why))) => return Err(ReadError::Failed(why)),
            Ok(Err(_)) | Err(_) => return Err(ReadError::NoAnswer),
        };
        let at = PageUrl::parse(&page.url).map_err(|e| ReadError::Failed(e.to_string()))?;
        let state = self.waiting.0.state();
        let chrome = state.chrome.as_ref();
        if chrome.is_some_and(|chrome| chrome.sites.of(&at).is_some()) {
            Ok(page)
        } else {
            Err(ReadError::SentOn(at))
        }
    }
}

/// Takes the page back when nobody waits for it any more.
#[derive(Debug)]
struct StopsWaiting<'a>(&'a Reader);

impl Drop for StopsWaiting<'_> {
    fn drop(&mut self) {
        self.0.state().page = None;
    }
}

#[cfg(test)]
mod tests;
