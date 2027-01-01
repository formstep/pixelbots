//! `reader.*` (ADR 37, ADR 43): the extension's request for what's next,
//! and pages you read (`pixelbots chrome-extension read`) and steer (`pixelbots chrome-extension steer`)
//! yourself.

use super::Failure;
use crate::daemon::Daemon;
use crate::reader::{Asking, Page, Reach, ReadError, ToDo, Work};
use forge_core::browser::{Act, ChromeCommand, PageUrl, Sites, Step};
use forge_proto::{
    ReaderAsked, ReaderNext, ReaderNextParams, ReaderOutcome, ReaderPage, ReaderReach,
    ReaderReadParams, ReaderSentOn, ReaderStatus, ReaderStep, ReaderStepParams, ReaderStepped,
    ReaderWhat, RpcError, code,
};
use std::collections::BTreeSet;

/// The longest a page's words may be waited on to stay the same, in seconds.
const MAX_SETTLE: u8 = 20;
/// The longest name a tab of yours may have, in bytes.
const MAX_TAB: usize = 100;

pub async fn next(daemon: &Daemon, p: ReaderNextParams) -> Result<ReaderNext, Failure> {
    let done = p.done.map(|done| {
        let outcome = match done.outcome {
            ReaderOutcome::Page(page) => shown(page),
            // Whoever is told ends the sentence.
            ReaderOutcome::Failed(why) => Err(why.trim_end_matches('.').into()),
        };
        (done.id, outcome)
    });
    let asking = Asking {
        profile: p.profile,
        steers: p.acts.is_some(),
        sites: Sites::new(p.sites, p.acts.unwrap_or_default()),
        done,
    };
    let next = daemon.reader.next(asking).await;
    let next = next.map_err(|taken| Failure::conflict(taken.to_string()))?;
    let mut said = ReaderNext::default();
    match next {
        None => {}
        Some(ToDo::Do {
            id,
            work: Work::Read { url, settle },
        }) => {
            let url = url.to_string();
            said.page = Some(ReaderAsked { id, url, settle });
        }
        Some(ToDo::Do {
            id,
            work: Work::Step { tab, what, reach },
        }) => {
            said.step = Some(ReaderStep {
                id,
                tab,
                reach: match reach {
                    Reach::Listed => ReaderReach::Listed,
                    Reach::SwitchedOn => ReaderReach::SwitchedOn,
                },
                what: on_the_wire(what),
            });
        }
        Some(ToDo::Close(tabs)) => said.close = tabs,
    }
    Ok(said)
}

/// The page Chrome showed, or was sent on to.
fn shown(page: ReaderPage) -> Result<Page, String> {
    let Ok(url) = PageUrl::parse(&page.url) else {
        // It isn't said, as it may carry a sign-in: an app's own address does.
        return Err(
            "the page sent Chrome on to an address the Pixelbots extension doesn't open".into(),
        );
    };
    Ok(Page {
        url,
        title: page.title,
        status: page.status,
        text: page.text,
    })
}

/// A step as the extension reads it.
fn on_the_wire(step: Step) -> ReaderWhat {
    match step {
        Step::Goto(url) => ReaderWhat::Goto {
            url: url.to_string(),
        },
        Step::Snapshot => ReaderWhat::Snapshot,
        Step::Act(Act::Click(element)) => ReaderWhat::Click { element: element.0 },
        Step::Act(Act::Fill { target, text }) => ReaderWhat::Fill {
            element: target.0,
            text,
        },
        Step::Act(Act::Press(key)) => ReaderWhat::Press {
            key: key.as_str().into(),
        },
    }
}

pub async fn read(daemon: &Daemon, p: ReaderReadParams) -> Result<ReaderPage, Failure> {
    let url = PageUrl::parse_https(&p.url).map_err(|e| Failure::invalid(e.to_string()))?;
    if p.settle
        .is_some_and(|settle| !(1..=MAX_SETTLE).contains(&settle))
    {
        return Err(Failure::invalid(format!(
            "a page settles for 1 to {MAX_SETTLE} seconds"
        )));
    }
    // Whom it reads for is outside Forge: no run to mark.
    let mut outside = BTreeSet::new();
    let read = daemon.reader.read(&url, p.settle, &mut outside).await;
    let page = read.map_err(|why| wasnt(&why))?;
    Ok(ReaderPage {
        url: page.url.to_string(),
        title: page.title,
        status: page.status,
        text: page.text,
    })
}

/// Why a page of yours wasn't read; where it sent Chrome on to in whole.
fn wasnt(why: &ReadError) -> Failure {
    let data = match why {
        ReadError::SentOn(at) => serde_json::to_value(ReaderSentOn {
            sent_on: at.to_string(),
        })
        .ok(),
        _ => None,
    };
    Failure::from(RpcError {
        data,
        ..RpcError::new(code::CONFLICT, why.to_string())
    })
}

/// A step in a tab of yours. It keeps to the sites you switched on, as a
/// bot's does.
pub async fn step(daemon: &Daemon, p: ReaderStepParams) -> Result<ReaderStepped, Failure> {
    if p.tab.is_empty() || p.tab.len() > MAX_TAB {
        return Err(Failure::invalid(format!(
            "a tab's name has 1 to {MAX_TAB} bytes"
        )));
    }
    let command = ChromeCommand::parse(&p.words).map_err(|e| Failure::invalid(e.to_string()))?;
    // Never a run's: those are named by its id alone.
    let tab = format!("yours:{}", p.tab);
    let ChromeCommand::Step(what) = command else {
        daemon.reader.leave(&tab);
        return Ok(ReaderStepped {
            url: None,
            text: "Closed.".into(),
        });
    };
    // As for `read`.
    let mut outside = BTreeSet::new();
    let reach = match p.reach {
        ReaderReach::Listed => Reach::Listed,
        ReaderReach::SwitchedOn => Reach::SwitchedOn,
    };
    let step = daemon.reader.step(&tab, &what, reach, &mut outside);
    let stepped = step.await.map_err(|why| wasnt(&why))?;
    Ok(ReaderStepped {
        text: stepped.said(&what),
        url: Some(stepped.page.url.to_string()),
    })
}

pub fn status(daemon: &Daemon) -> ReaderStatus {
    let sites = daemon.reader.sites();
    let connected = sites.is_some();
    let sites = sites.unwrap_or_default();
    ReaderStatus {
        connected,
        acts: sites.switched_on(),
        sites: sites.listed().to_vec(),
    }
}
