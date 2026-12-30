//! Whether a run is your own request (ADR 15).
//!
//! That's the only run whose bot may start work on a card. [`Requester`]
//! says how a run came to be and what it read, [`Start`] how a call would
//! start work, and [`YourRequest::of`] decides. Whether a card in Ready
//! starts is [`super::starts`]'s.

use crate::authz::Authorization;
use crate::run::RunMode;

/// How a run came to be, as far as its bot starting work on a card goes,
/// from the first that holds: a routine, a workflow, another run, a
/// card, then the message that started it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// A routine started it.
    Routine,
    /// It's a step of a workflow run.
    WorkflowStep,
    /// Another run led to it: a question, or a card that run made.
    Run,
    /// It's a card's own run: a card in Ready started it, or your message
    /// to the card's bot did.
    Card,
    /// A message you typed, in chat or on a card.
    YourMessage,
    /// Anything else: shell output, an approval of a bot's mention.
    NotYourMessage,
}

/// What about a run decides whether its bot may start work on a card
/// (ADR 15): read from the stored run, never from what the bot says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Requester {
    pub authorization: Authorization,
    pub mode: RunMode,
    pub cause: Cause,
    /// It read untrusted content by now (spec §16.1).
    pub tainted: bool,
    /// You said yes to the very call that would start the work, shown the
    /// card and what it starts: not a rule, nor an OK you kept.
    pub approved: bool,
}

impl Requester {
    /// Whether you asked its bot yourself: a message you typed started it,
    /// with nothing between, to do what the message says. A roll call's runs
    /// aren't: your `@all` asked every bot there.
    pub fn you_asked(&self) -> bool {
        self.not_asked().is_none()
    }

    /// Whether what its bot was told is your own words alone: you asked it
    /// yourself, and it read nothing untrusted. The error is why not, as the
    /// bot is told.
    pub fn you_told(&self) -> Result<(), &'static str> {
        match self.not_asked() {
            Some(why) => Err(why),
            None if self.tainted => {
                Err("this run read untrusted content, which could be what asks for it")
            }
            None => Ok(()),
        }
    }

    /// Why you didn't ask its bot yourself; `None` if you did.
    fn not_asked(self) -> Option<&'static str> {
        match self.cause {
            Cause::Routine => Some("a routine started this run"),
            Cause::WorkflowStep => Some("this run is a step of a workflow"),
            Cause::Run => Some("another run led to this one"),
            Cause::Card => Some("this run works on a card"),
            Cause::NotYourMessage => Some("no message the person typed started this run"),
            Cause::YourMessage if self.authorization != Authorization::YouConfirmed => {
                Some("the person didn't start this run with their own message")
            }
            Cause::YourMessage if self.mode != RunMode::Interactive => {
                Some("this run isn't one the person talks to")
            }
            Cause::YourMessage => None,
        }
    }
}

/// How a bot's call would start work, so a refusal says what it can do
/// instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    /// It makes a card in Ready.
    NewCard,
    /// It moves a card into Ready.
    Ready,
    /// It moves a card to Done, which starts the cards that wait for it.
    Done,
}

impl Start {
    /// What only your own request's bot does.
    fn what(self) -> &'static str {
        match self {
            Self::NewCard | Self::Ready => "starts work on a card",
            Self::Done => "moves a card to Done",
        }
    }

    fn instead(self) -> &'static str {
        match self {
            Self::NewCard => "Make it in Backlog with create_card.",
            Self::Ready => {
                "Leave it where it is, and say in your reply that it's ready for the person to \
                 start."
            }
            Self::Done => {
                "Whether it's done is the person's to say: leave it where it is, or in a column \
                 that doesn't count as Done, and say in your reply that it's finished."
            }
        }
    }
}

/// Your own request: the only run whose bot may start work on a card.
///
/// A run a message you typed started, whose card starts work with your
/// authorization (spec §9.3, ADR 15). It read nothing untrusted, or you
/// said yes to this very move of a card into Ready. Made only by
/// [`YourRequest::of`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct YourRequest(());

/// Why a run isn't your own request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotYours {
    /// It can't be, whatever you say: why, as its bot is told.
    Refused(String),
    /// It read untrusted content, which could be what asks for the work: it
    /// is once you say yes to this very move, whatever rule allows it.
    UntilYouSayYes,
}

impl NotYours {
    /// What the bot is told where you can't be asked any more.
    pub fn told(self) -> String {
        match self {
            Self::Refused(why) => why,
            Self::UntilYouSayYes => "This run read untrusted content, so the person has to say \
                                     yes to this very move. Call move_card again to ask them. \
                                     Nothing was written."
                .into(),
        }
    }
}

impl YourRequest {
    /// The run `r`, if it's your own request; else why not, as the bot
    /// that would `start` work is told.
    ///
    /// Untrusted content could be what asks for the work, so a tainted run
    /// starts none, but for one thing: a card that's there goes into Ready
    /// if you say yes to that move. You see which card it is and what it
    /// starts, so what was read can't choose it for you.
    pub fn of(r: &Requester, start: Start) -> Result<Self, NotYours> {
        let why = match r.not_asked() {
            Some(why) => why,
            None if r.tainted => match start {
                Start::Ready if r.approved => return Ok(Self(())),
                Start::Ready => return Err(NotYours::UntilYouSayYes),
                Start::NewCard | Start::Done => {
                    "this run read untrusted content, which could be what asks for the work"
                }
            },
            None => return Ok(Self(())),
        };
        Err(NotYours::Refused(format!(
            "Only a run the person started with their own message {}: {why}. {} Nothing was \
             written.",
            start.what(),
            start.instead()
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A run a message you typed started, that read nothing untrusted.
    const YOURS: Requester = Requester {
        authorization: Authorization::YouConfirmed,
        mode: RunMode::Interactive,
        cause: Cause::YourMessage,
        tainted: false,
        approved: false,
    };

    /// Each way to start work, with what a refusal says to do instead.
    const STARTS: [(Start, &str); 3] = [
        (Start::NewCard, "Make it in Backlog with create_card."),
        (Start::Ready, "ready for the person to start."),
        (
            Start::Done,
            "Whether it's done is the person's to say: leave it where it is",
        ),
    ];

    /// `requester` never starts work so, and is told `why` and what to do
    /// instead.
    fn refuses(requester: Requester, (start, instead): (Start, &str), why: &str) {
        let NotYours::Refused(told) = YourRequest::of(&requester, start).expect_err(why) else {
            panic!("{why}: {start:?} waits for a yes");
        };
        assert!(told.contains(why), "{why}: {told}");
        assert!(told.contains(instead), "{start:?}: {told}");
        assert!(told.ends_with("Nothing was written."), "{told}");
    }

    #[test]
    fn only_your_own_request_starts_work_on_a_card() {
        for (start, _) in STARTS {
            YourRequest::of(&YOURS, start).expect("your own request");
        }
        let never = [
            (
                Requester {
                    authorization: Authorization::StandingPolicy,
                    mode: RunMode::Automated,
                    cause: Cause::Routine,
                    ..YOURS
                },
                "a routine started this run",
            ),
            (
                Requester {
                    authorization: Authorization::Workflow,
                    mode: RunMode::WorkflowStep,
                    cause: Cause::WorkflowStep,
                    ..YOURS
                },
                "this run is a step of a workflow",
            ),
            (
                Requester {
                    cause: Cause::Run,
                    ..YOURS
                },
                "another run led to this one",
            ),
            (
                Requester {
                    cause: Cause::Card,
                    ..YOURS
                },
                "this run works on a card",
            ),
            (
                Requester {
                    cause: Cause::NotYourMessage,
                    ..YOURS
                },
                "no message the person typed started this run",
            ),
            (
                Requester {
                    authorization: Authorization::YouApproved,
                    ..YOURS
                },
                "the person didn't start this run with their own message",
            ),
            (
                Requester {
                    authorization: Authorization::Question,
                    ..YOURS
                },
                "the person didn't start this run with their own message",
            ),
            (
                Requester {
                    mode: RunMode::Question,
                    ..YOURS
                },
                "this run isn't one the person talks to",
            ),
            // Your own message starts it, and it only reads all the same.
            (
                Requester {
                    mode: RunMode::RollCall,
                    ..YOURS
                },
                "this run isn't one the person talks to",
            ),
        ];
        assert!(YOURS.you_asked());
        for (requester, why) in never {
            assert!(!requester.you_asked(), "{why}");
            // Your yes makes none of them your request, tainted or not.
            for (tainted, approved) in [(false, false), (false, true), (true, false), (true, true)]
            {
                let requester = Requester {
                    tainted,
                    approved,
                    ..requester
                };
                assert_eq!(requester.you_told(), Err(why));
                for start in STARTS {
                    refuses(requester, start, why);
                }
            }
        }
    }

    /// What it read could be what asks for the work: only your yes to a move
    /// into Ready starts any.
    #[test]
    fn a_tainted_request_starts_work_only_by_your_yes_to_a_move_into_ready() {
        let tainted = |approved| Requester {
            tainted: true,
            approved,
            ..YOURS
        };
        let [new_card, (ready, _), done] = STARTS;
        for approved in [false, true] {
            for start in [new_card, done] {
                refuses(tainted(approved), start, "this run read untrusted content");
            }
        }
        assert_eq!(
            YourRequest::of(&tainted(false), ready),
            Err(NotYours::UntilYouSayYes)
        );
        YourRequest::of(&tainted(true), ready).expect("your yes");
    }

    /// Your yes was to a move, so it makes nothing it read your words.
    #[test]
    fn a_tainted_request_isnt_told_by_your_words_alone() {
        assert_eq!(YOURS.you_told(), Ok(()));
        for approved in [false, true] {
            let tainted = Requester {
                tainted: true,
                approved,
                ..YOURS
            };
            let why = tainted.you_told().expect_err("tainted");
            assert!(why.contains("read untrusted content"), "{why}");
        }
    }
}
