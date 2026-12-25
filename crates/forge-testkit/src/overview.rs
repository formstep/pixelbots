//! What the factory page and the lead's overview say alike (ADR 41, ADR 48).
//!
//! That's which failed run needs a look, and which sentence of a reply tells
//! what came of it. The TUI and forged each say so by themselves, since
//! neither can see the other's code, and each is tested against these.

/// How long a failed run is looked at.
pub const LOOKED_AT_MS: i64 = 72 * 3_600_000;

/// How long ago what got done lately ended at most.
pub const LATELY_MS: i64 = 24 * 3_600_000;

/// What tells one piece of a bot's work from another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Try {
    pub bot: &'static str,
    pub card: Option<i64>,
    pub routine: Option<&'static str>,
    pub channel: &'static str,
}

const ASKED: Try = Try {
    bot: "developer",
    card: None,
    routine: None,
    channel: "all",
};
const CARD: Try = Try {
    card: Some(61),
    ..ASKED
};
const ROUTINE: Try = Try {
    routine: Some("scan"),
    ..ASKED
};

/// A run that failed, a newer one, and whether the failed one still needs a
/// look.
pub const TRIES: &[(Try, Try, bool)] = &[
    (ASKED, ASKED, false),
    (ASKED, Try { bot: "qa", ..ASKED }, true),
    (
        ASKED,
        Try {
            channel: "@developer",
            ..ASKED
        },
        true,
    ),
    (ASKED, CARD, true),
    (ASKED, ROUTINE, true),
    (CARD, CARD, false),
    (
        CARD,
        Try {
            channel: "@developer",
            ..CARD
        },
        false,
    ),
    (
        CARD,
        Try {
            card: Some(62),
            ..CARD
        },
        true,
    ),
    (CARD, ASKED, true),
    (CARD, Try { bot: "qa", ..CARD }, true),
    (ROUTINE, ROUTINE, false),
    (
        ROUTINE,
        Try {
            routine: Some("draft"),
            ..ROUTINE
        },
        true,
    ),
    (
        ROUTINE,
        Try {
            card: Some(61),
            ..ROUTINE
        },
        true,
    ),
    (ROUTINE, ASKED, true),
];

/// A reply, and its first sentence that says something, without its marks.
pub const FIRST_SENTENCES: &[(&str, Option<&str>)] = &[
    (
        "I saw 13 threads and made one card.\n\n- **#2:** a form.",
        Some("I saw 13 threads and made one card."),
    ),
    ("Hi! I read all five files.", Some("I read all five files.")),
    ("Done.\n\nThe export is in.", Some("The export is in.")),
    ("Done.", Some("Done.")),
    (
        "## Review\n\nTwo findings, e.g. a race. Both small.",
        Some("Two findings, e.g. a race."),
    ),
    ("# All tests pass\n", Some("All tests pass")),
    ("- **Fixed it.** Tests pass.\n- Two", Some("Fixed it.")),
    ("1. One is big. Two isn't.", Some("One is big.")),
    ("> Quoted words. And more.", Some("Quoted words.")),
    ("```\nls -la\n```\nIt lists files", Some("It lists files")),
    (
        "| a | b |\n|---|---|\n| 1 | 2 |\n\nThe table says it.",
        Some("The table says it."),
    ),
    (
        "I ran `cargo test`, twice. It exited with 0.",
        Some("I ran cargo test, twice."),
    ),
    ("", None),
    ("---", None),
    ("```\nls\n```", None),
];
