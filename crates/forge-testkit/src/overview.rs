//! What the factory page and the lead's overview say alike (ADR 41, ADR 48).
//!
//! That's which failed run needs a look, and which sentence of a reply tells
//! what came of it. The TUI and forged each say the first by themselves,
//! since neither can see the other's code, and each is tested against these.
//! The second forge-text says for both, and the iPhone app by itself.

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
    pub kind: Kind,
}

/// What kind of run it is. The last two are the lead's that nobody asked
/// for: no work anyone waits for, and no other try at any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// It does what it's asked, or its card's or routine's work.
    Work,
    /// It answers your `@all`.
    YourRollCall,
    /// It reports changed work.
    Report,
    /// It passes findings on.
    PassesOn,
}

const ASKED: Try = Try {
    bot: "developer",
    card: None,
    routine: None,
    channel: "all",
    kind: Kind::Work,
};
const CARD: Try = Try {
    card: Some(61),
    ..ASKED
};
const ROUTINE: Try = Try {
    routine: Some("scan"),
    ..ASKED
};
const YOUR_ROLL_CALL: Try = Try {
    kind: Kind::YourRollCall,
    ..ASKED
};
const REPORT: Try = Try {
    kind: Kind::Report,
    ..ASKED
};
const PASSES_ON: Try = Try {
    kind: Kind::PassesOn,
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
    (ASKED, YOUR_ROLL_CALL, false),
    (YOUR_ROLL_CALL, Try { bot: "qa", ..ASKED }, true),
    // A run nobody asked for is no other try, and its own failure is none
    // to look at.
    (ASKED, REPORT, true),
    (REPORT, Try { bot: "qa", ..ASKED }, false),
    (ASKED, PASSES_ON, true),
    (PASSES_ON, Try { bot: "qa", ..ASKED }, false),
    // It has the routine of the run it's of.
    (
        ROUTINE,
        Try {
            kind: Kind::PassesOn,
            ..ROUTINE
        },
        true,
    ),
];

/// A reply, and its first sentence, without its marks but for `~~`.
/// forge-text, which the terminal and forged ask, and the iPhone app are both
/// held to these.
///
/// - A sentence ends at a stop before a blank and what may start another, or
///   where its paragraph, list item or quote does. A line's end is a blank.
/// - It never ends within struck, bold or italic words, a heading, code or a
///   link's words.
/// - One of a single word, as `Yes.` is, stays with those after it, up to
///   the first that's longer: it may be the answer.
/// - Headings, tables and code blocks are passed over. A reply with no other
///   words has its first heading's.
pub const FIRST_SENTENCES: &[(&str, Option<&str>)] = &[
    (
        "I saw 13 threads and made one card.\n\n- **#2:** a form.",
        Some("I saw 13 threads and made one card."),
    ),
    // A word alone stays with what's after it.
    (
        "Yes. It touches the export. No more.",
        Some("Yes. It touches the export."),
    ),
    (
        "Yes.\nIt touches the export.",
        Some("Yes. It touches the export."),
    ),
    (
        "Done.\n\nThe export is in.",
        Some("Done. The export is in."),
    ),
    (
        "Hi! Yes. It touches the export. No more.",
        Some("Hi! Yes. It touches the export."),
    ),
    (
        "Checked:\n\n```\nls\n```\n\nIt lists files. All of them.",
        Some("Checked: It lists files."),
    ),
    (
        "👍\n\nIt touches the export.",
        Some("👍 It touches the export."),
    ),
    ("~~Yes.~~ No, it can't.", Some("~~Yes.~~ No, it can't.")),
    ("Yes. Done.", Some("Yes. Done.")),
    ("Done.", Some("Done.")),
    // A line's end inside a sentence doesn't end it.
    (
        "Semicolons,\nnot commas. Really.",
        Some("Semicolons, not commas."),
    ),
    (
        "The export is in,\nand it's **tested.** Ship it.",
        Some("The export is in, and it's tested."),
    ),
    (
        "It ran, e.g.\ntwice. Then it didn't.",
        Some("It ran, e.g. twice."),
    ),
    (
        "- Fixed the race,\n  as asked. Tests pass.\n- Two",
        Some("Fixed the race, as asked."),
    ),
    (
        "> Quoted words,\n> and more. The rest.",
        Some("Quoted words, and more."),
    ),
    ("> Quoted words\nand mine.", Some("Quoted words")),
    (
        "Two things are left\n- One\n- Two",
        Some("Two things are left"),
    ),
    (
        "Two things are left\n## Next\nOne",
        Some("Two things are left"),
    ),
    // Nor does a stop inside struck words, or others that are marked.
    ("~~Ship today~~", Some("~~Ship today~~")),
    ("~~Ship today.~~ Ship tomorrow.", Some("~~Ship today.~~")),
    (
        "~~Ship today. Not tomorrow.~~ Wait for review.",
        Some("~~Ship today. Not tomorrow.~~"),
    ),
    (
        "~~Ship **today.** Not tomorrow.~~ Wait for review.",
        Some("~~Ship today. Not tomorrow.~~"),
    ),
    (
        "~~Read [the plan.](/plan) Not `the spec`. Ship.~~ Wait for review.",
        Some("~~Read the plan. Not the spec. Ship.~~"),
    ),
    ("**~~Ship today~~**", Some("~~Ship today~~")),
    ("- [x] ~~Ship today~~", Some("~~Ship today~~")),
    (
        "It's 2 ~~ 3 here. Or `~~`. Then ship.",
        Some("It's 2 ~~ 3 here."),
    ),
    (
        "**All good. Nothing broke.** It took a day.",
        Some("All good. Nothing broke."),
    ),
    (
        "**See [the plan.](/plan) Then ship.** It took a day.",
        Some("See the plan. Then ship."),
    ),
    ("It's in. **Two things** are left.", Some("It's in.")),
    (
        "I ran `cargo test. All` in `core.rs`, twice. It exited with 0.",
        Some("I ran cargo test. All in core.rs, twice."),
    ),
    // One may end with a link's words. Where it points isn't said.
    ("See [the plan.](/plan) Then ship.", Some("See the plan.")),
    (
        "Read [the plan. Not the spec.](/plan) Then ship.",
        Some("Read the plan. Not the spec."),
    ),
    ("[Fix [P1] first.](/x) Then ship.", Some("Fix [P1] first.")),
    (
        "- [x] Fixed [the race](http://x.y)\n- Two",
        Some("Fixed the race"),
    ),
    // What isn't said first.
    ("#61 is done. Next is #62.", Some("#61 is done.")),
    ("# Yes\n## It works", Some("Yes")),
    (
        "## Review\n\nTwo findings, e.g. a race. Both small.",
        Some("Two findings, e.g. a race."),
    ),
    ("# All tests pass\n", Some("All tests pass")),
    (
        "# All good. Nothing broke.",
        Some("All good. Nothing broke."),
    ),
    ("- **Fixed it.** Tests pass.\n- Two", Some("Fixed it.")),
    ("1. One is big. Two isn't.", Some("One is big.")),
    ("> Quoted words. And more.", Some("Quoted words.")),
    ("```\nls -la\n```\nIt lists files", Some("It lists files")),
    (
        "| a | b |\n|---|---|\n| 1 | 2 |\n\nThe table says it.",
        Some("The table says it."),
    ),
    (
        "Suite | Tests\n---|---\nunit | 214\n\nThe table says it.",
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
