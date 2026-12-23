//! The reader (ADR 37): pages read in a Chrome of yours by Forge's own
//! extension, on the sites you let it, and nowhere else.
//!
//! The extension asks: each time it's free it says what the last page said
//! and waits for the next address ([`Reader::next`]). Whoever wants a page
//! read ([`Reader::open`]) waits for a turn, as Chrome reads one page at a
//! time and leaves a site some seconds between two. Chrome itself keeps the
//! extension's tab to your sites; the look here refuses the others before anything
//! opens. Who may read, and what of it a bot sees, isn't decided here.

pub mod host;

use forge_core::browser::PageUrl;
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

/// A page as Chrome showed it.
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
    /// The sites you let it read there.
    pub sites: Vec<String>,
    /// What became of the page it was given: its id, and the page or why
    /// Chrome didn't read it.
    pub done: Option<(u64, Result<Page, String>)>,
}

/// A page for the extension to read.
#[derive(Debug, PartialEq, Eq)]
pub struct ToRead {
    pub id: u64,
    pub url: String,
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
    #[error("`{site}` turned Chrome away, so Forge leaves it alone for {} more min", minutes(.left))]
    Resting { site: String, left: Duration },
    #[error("the page sent Chrome on to `{0}`, which Forge Reader may not read")]
    SentOn(String),
    #[error("Chrome didn't read it: {0}")]
    Failed(String),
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
    /// The page Chrome was given last, by its id, and the site it's on.
    /// Whoever asked for it may be gone.
    given: Option<(u64, String)>,
    visits: HashMap<String, Visits>,
    /// The last page's id.
    pages: u64,
}

/// The Chrome the extension is in.
#[derive(Debug)]
struct Chrome {
    profile: String,
    sites: Vec<String>,
    /// Which of its requests is the last: an older one is answered with
    /// nothing.
    asked: u64,
    /// It's taken to be there until then.
    until: Instant,
}

/// The page whose turn it is.
#[derive(Debug)]
struct Waiting {
    id: u64,
    url: String,
    site: String,
    /// Told as the extension takes it; gone once it has.
    taken: Option<oneshot::Sender<()>>,
    reply: oneshot::Sender<Result<Page, String>>,
}

/// What one of the extension's requests is told.
enum Answer {
    Page(ToRead),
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
            .site(url)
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

impl Chrome {
    fn site(&self, url: &PageUrl) -> Option<&str> {
        self.sites
            .iter()
            .map(String::as_str)
            .find(|site| url.is_on(site))
    }
}

impl Reader {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The sites it may read, if the extension is there.
    pub fn sites(&self) -> Option<Vec<String>> {
        self.state()
            .here(Instant::now())
            .map(|chrome| chrome.sites.clone())
    }

    /// The extension's request: take what the last page said, and wait for
    /// the next page to read. `None` when none came up for a while, or it
    /// asked anew.
    pub async fn next(&self, asking: Asking) -> Result<Option<ToRead>, Taken> {
        let mut changed = self.changed.subscribe();
        let until = Instant::now() + POLL;
        let asked = self.asks(asking, until + AGAIN)?;
        // One it left open, as Chrome had gone, ends.
        self.changed.send_replace(());
        loop {
            changed.borrow_and_update();
            match self.answer(asked) {
                Answer::Page(page) => return Ok(Some(page)),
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
            && let Some((_, site)) = state.given.take_if(|(given, _)| *given == id)
        {
            if let Ok(page) = &said {
                // One site may have sent Chrome on to another, which answered.
                let at = PageUrl::parse(&page.url).ok();
                let chrome = state.chrome.as_ref();
                let landed = at.and_then(|at| Some(chrome?.site(&at)?.to_string()));
                state.answered(&landed.unwrap_or(site), page.status, Instant::now());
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
        let State { chrome, page, .. } = &mut *state;
        let Some(chrome) = chrome.as_mut().filter(|chrome| chrome.asked == asked) else {
            return Answer::AskedAnew;
        };
        let Some(page) = page.as_mut() else {
            return Answer::NoneYet;
        };
        let Some(taken) = page.taken.take() else {
            return Answer::NoneYet;
        };
        // Whoever asked for it may have stopped waiting.
        let _gone = taken.send(());
        let now = Instant::now();
        chrome.until = now + READ + AGAIN;
        let (id, url, site) = (page.id, page.url.clone(), page.site.clone());
        state.opened(&site, now);
        state.given = Some((id, site));
        Answer::Page(ToRead { id, url })
    }

    /// Read a page in your Chrome, when it's its turn.
    pub async fn read(&self, url: &PageUrl) -> Result<Page, ReadError> {
        self.open(url).await?.page().await
    }

    /// Have your Chrome open a page, when it's its turn: once this gives
    /// one, Chrome has the address, and what's said of the page can hold its
    /// own words. Dropped, it gives its turn back.
    pub async fn open(&self, url: &PageUrl) -> Result<Opened<'_>, ReadError> {
        let turn = self.turn.lock().await;
        let (_, when) = self.state().allowed(url, Instant::now())?;
        sleep_until(when).await;
        // You may have taken the site away meanwhile.
        let (site, _) = self.state().allowed(url, Instant::now())?;
        let (taken, opens) = oneshot::channel();
        let (reply, said) = oneshot::channel();
        let waiting = self.wait_for(url, &site, taken, reply);
        // Chrome may still read a page whose run was stopped.
        if !matches!(timeout(READ + AGAIN, opens).await, Ok(Ok(()))) {
            return Err(ReadError::NotThere);
        }
        Ok(Opened {
            waiting,
            said,
            _turn: turn,
        })
    }

    /// Have the extension told of a page of `site`, until what's returned is
    /// dropped.
    fn wait_for(
        &self,
        url: &PageUrl,
        site: &str,
        taken: oneshot::Sender<()>,
        reply: oneshot::Sender<Result<Page, String>>,
    ) -> StopsWaiting<'_> {
        let mut state = self.state();
        state.pages += 1;
        state.page = Some(Waiting {
            id: state.pages,
            url: url.to_string(),
            site: site.to_string(),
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
        if chrome.is_some_and(|chrome| chrome.site(&at).is_some()) {
            Ok(page)
        } else {
            Err(ReadError::SentOn(at.host().into()))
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
