//! A finished card's work coming into the branch it goes back to (spec
//! §10.1): what Forge is doing with it, what came of it once it's in, and
//! why it isn't if it didn't come in.
//!
//! What's done about it is decided here ([`Missed::next`]); doing it is
//! forged's.

use serde::{Deserialize, Serialize};

/// Why a card's work didn't come in. Nothing of yours has changed then, but
/// where [`Trouble::moved`] says so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Cause {
    /// Your branch and the card's changed these files in ways that don't go
    /// together.
    Conflicts {
        files: Vec<String>,
        /// The commit of yours that's merged into the card's branch, for its
        /// bot to solve them there.
        with: String,
        /// Those of `files` that Git marked nothing in, for its bot to
        /// decide.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        unmarked: Vec<Unmarked>,
    },
    /// This check didn't pass.
    Check {
        command: String,
        /// The time it had, if it ran out of that and didn't fail.
        ran_out_ms: Option<u64>,
        /// The end of what it printed: a program's words, never Forge's.
        printed: String,
    },
    /// These files have changes of yours that aren't committed, and it would
    /// write over them.
    InTheWay {
        files: Vec<String>,
    },
    /// The branch it goes back to is gone.
    Gone,
    /// The folder it goes back to isn't linked on this Mac any more.
    Unlinked,
    Other(Trouble),
}

/// A file that conflicts with nothing marked in it: it's there as one side
/// has it, and what the other did shows nowhere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unmarked {
    pub path: String,
    pub clash: Clash,
}

/// What your branch and the card's did to a file that Git couldn't merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Clash {
    /// Both changed or made it, and it's no text: the card's is there.
    BothChanged,
    /// Yours deleted it and the card's changed it: the card's is there.
    YoursDeleted,
    /// The card's deleted it and yours changed it: yours is there.
    CardDeleted,
    /// One gave it a name, or a place, that doesn't go with what the other
    /// did.
    Names,
}

/// Anything else that kept a card's work out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trouble {
    /// What went wrong, in Forge's words alone: `Git refused to merge it`.
    pub said: String,
    /// What you can do about it, if Forge knows.
    #[serde(default)]
    pub to_do: Option<String>,
    /// What a program said about it: never Forge's words.
    #[serde(default)]
    pub printed: Option<String>,
    /// Your branch has moved, and Forge couldn't move it back. That's work
    /// that came in now ([`YourFiles::Behind`]); this is read of a factory
    /// that wrote it before.
    #[serde(default)]
    pub moved: bool,
}

impl Trouble {
    /// How [`Trouble::to_do`] ends where you're asked again.
    pub const OR_AGAIN: &str = ", or try again with `y`.";

    /// What mends it, to say something else after than that you can try
    /// again: `Change it with …`.
    pub fn mends(&self) -> Option<&str> {
        self.to_do.as_deref()?.strip_suffix(Self::OR_AGAIN)
    }
}

impl Cause {
    /// Whether both are the same going wrong again: other files, or other
    /// lines printed, don't make it another.
    pub fn is_again(&self, before: &Self) -> bool {
        match (self, before) {
            (Self::Conflicts { .. }, Self::Conflicts { .. }) => true,
            (Self::Check { command, .. }, Self::Check { command: was, .. }) => command == was,
            _ => false,
        }
    }

    /// Whether the card's bot can do something about it.
    fn is_the_bots(&self) -> bool {
        matches!(self, Self::Conflicts { .. } | Self::Check { .. })
    }
}

/// The last time a card's work didn't come in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Missed {
    pub cause: Cause,
    pub at_ms: i64,
    /// How often it was that in a row, with only its bot's own work in
    /// between.
    pub in_a_row: u32,
}

/// What's done about a card's work that didn't come in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Its bot works on.
    WorksOn,
    /// You're asked.
    AsksYou,
}

impl Missed {
    /// It didn't come in now because of `cause`, after it last didn't as
    /// `before` says.
    pub fn after(before: Option<&Self>, cause: Cause, at_ms: i64) -> Self {
        let again = before.filter(|before| cause.is_again(&before.cause));
        Self {
            in_a_row: again.map_or(0, |before| before.in_a_row) + 1,
            cause,
            at_ms,
        }
    }

    /// Its bot has one try at it. The same again waits for you, and so does
    /// what no bot can do anything about.
    pub fn next(&self) -> Next {
        if self.cause.is_the_bots() && !self.is_twice() {
            Next::WorksOn
        } else {
            Next::AsksYou
        }
    }

    /// Whether its bot had its try and it was the same again.
    pub fn is_twice(&self) -> bool {
        self.cause.is_the_bots() && self.in_a_row > 1
    }
}

/// What became of the files in your checkout as the branch moved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum YourFiles {
    /// It's on the branch, so they moved along.
    Along,
    /// It's on this other branch, so they stayed.
    OnBranch(String),
    /// It's on no branch, so they stayed.
    OnNone,
    /// It's on the branch, and they couldn't move along, and why.
    Behind(String),
}

/// A card's work that's in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Arrived {
    /// The branch it's in, by its short name.
    pub onto: String,
    /// The commit that merged it; `None` if the branch had it already.
    pub merge: Option<String>,
    /// The checks it passed, in their order.
    pub checks: Vec<String>,
    /// Your checkout.
    pub folder: String,
    pub files: YourFiles,
}

/// What Forge says on a card of its work: what came of bringing it in, or
/// that it isn't on the card's branch. A client reads it as it's written
/// here, in the event of the message that says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum News {
    CameIn(Arrived),
    /// It didn't come into the branch `onto`.
    DidntComeIn {
        onto: String,
        why: Cause,
        at_ms: i64,
        /// It was the same the time before.
        again: bool,
        /// How to bring it in after all, in Forge's words, if its card was
        /// in Done as this was said: nothing asks you about that one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to_do: Option<String>,
    },
    /// What a run left in the card's copy can't be committed, and why.
    NotCommitted {
        why: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(command: &str, printed: &str) -> Cause {
        Cause::Check {
            command: command.into(),
            ran_out_ms: None,
            printed: printed.into(),
        }
    }

    fn conflicts(file: &str) -> Cause {
        Cause::Conflicts {
            files: vec![file.into()],
            with: "aaa".into(),
            unmarked: Vec::new(),
        }
    }

    /// Each cause in turn, and what's done about it.
    fn after(causes: &[Cause]) -> Vec<Next> {
        let mut before = None;
        let each = causes.iter().map(|cause| {
            let missed = Missed::after(before.as_ref(), cause.clone(), 5);
            let next = missed.next();
            before = Some(missed);
            next
        });
        each.collect()
    }

    #[test]
    fn a_bot_has_one_try_at_what_went_wrong() {
        use Next::{AsksYou, WorksOn};
        let (test, lint) = (check("cargo test", "1 failed"), check("cargo clippy", ""));
        for (causes, next) in [
            (vec![test.clone(), test.clone()], vec![WorksOn, AsksYou]),
            (
                vec![test.clone(), check("cargo test", "2 failed")],
                vec![WorksOn, AsksYou],
            ),
            (vec![conflicts("a"), conflicts("b")], vec![WorksOn, AsksYou]),
            // Another cause is a try of its own.
            (
                vec![test.clone(), lint, test.clone(), conflicts("a")],
                vec![WorksOn; 4],
            ),
            // The third time is no first.
            (vec![test; 3], vec![WorksOn, AsksYou, AsksYou]),
        ] {
            assert_eq!(after(&causes), next, "{causes:?}");
        }
    }

    /// A file of yours, or a branch that's gone, is no bot's to mend.
    #[test]
    fn what_no_bot_can_mend_asks_you_at_once() {
        let files = vec!["a".into()];
        for cause in [
            Cause::InTheWay { files },
            Cause::Gone,
            Cause::Unlinked,
            Cause::Other(Trouble::default()),
        ] {
            let missed = Missed::after(None, cause, 5);
            assert_eq!((missed.next(), missed.is_twice()), (Next::AsksYou, false));
        }
    }
}
