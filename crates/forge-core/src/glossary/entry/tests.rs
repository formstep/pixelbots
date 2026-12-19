use super::*;

fn entry(term: &str, meaning: &str, avoid: &[&str]) -> Entry {
    let avoid: Vec<String> = avoid.iter().map(|w| (*w).to_string()).collect();
    Entry::new(term, meaning, &avoid).expect("an entry")
}

fn avoided(glossary: &str) -> Vec<(String, String)> {
    avoid_list(glossary)
        .expect("it reads")
        .into_iter()
        .map(|Avoided { word, term }| (word, term))
        .collect()
}

const TEAM: &str = "# Glossary\n\nWords we use.\n\n| Term | Meaning | Avoid | In code |\n|---|---|---|---|\n| Order | What a customer buys. | purchase | `Order` |\n| Card | A unit of work. | ticket, issue | `Card` |\n\nMore text.\n";

/// A new term goes after the last row; the avoid list is the old one and
/// exactly its words; the rest of the file is as it was.
#[test]
fn a_new_term_is_a_row_after_the_last() {
    let written = entry("Refund", "Money given back.", &["chargeback"])
        .into_glossary(TEAM)
        .expect("written");
    assert_eq!(
        written,
        TEAM.replace(
            "| `Card` |\n",
            "| `Card` |\n| Refund | Money given back. | chargeback |  |\n"
        )
    );
    let mut want = avoided(TEAM);
    want.push(("chargeback".into(), "Refund".into()));
    assert_eq!(avoided(&written), want);
}

/// A term already there has its row changed in place, whatever its case:
/// the cells the proposal doesn't say are kept, and its words are the
/// proposal's.
#[test]
fn a_known_term_is_changed_in_place() {
    let written = entry("card", "A piece of work on the board.", &["task"])
        .into_glossary(TEAM)
        .expect("written");
    assert!(
        written.contains("| card | A piece of work on the board. | task | `Card` |\n"),
        "{written}"
    );
    assert!(!written.contains("A unit of work"));
    assert_eq!(
        avoided(&written),
        [
            ("purchase".to_string(), "Order".to_string()),
            ("task".to_string(), "card".to_string()),
        ]
    );
}

/// No file, or none with a table: a table of Term, Meaning and Avoid.
#[test]
fn without_a_table_one_is_made() {
    let none = entry("Order", "What a customer buys.", &["purchase"])
        .into_glossary("")
        .expect("written");
    assert_eq!(
        none,
        "# Glossary\n\n| Term | Meaning | Avoid |\n|---|---|---|\n| Order | What a customer buys. | purchase |\n"
    );
    let prose = entry("Order", "What a customer buys.", &[])
        .into_glossary("# Words\n\nNone yet.\n")
        .expect("written");
    assert!(
        prose.starts_with("# Words\n\nNone yet.\n\n| Term | Meaning | Avoid |"),
        "{prose}"
    );
    assert_eq!(avoided(&none), [("purchase".into(), "Order".into())]);
}

/// A `|` is written escaped, and read back as one cell.
#[test]
fn a_bar_stays_in_its_cell() {
    let written = entry("Pipe", "The `a | b` of a shell.", &["bar"])
        .into_glossary(TEAM)
        .expect("written");
    assert!(written.contains("| Pipe | The `a \\| b` of a shell. | bar |  |"));
    assert!(avoided(&written).contains(&("bar".into(), "Pipe".into())));
}

/// What a glossary's table can't take is refused, saying why.
#[test]
fn what_the_table_cant_take_is_refused() {
    let no_avoid = "| Term | Meaning | In code |\n|---|---|---|\n| Bot | A worker. | `Bot` |\n";
    let refused = |e: Entry, glossary: &str| e.into_glossary(glossary).expect_err("refused");
    assert!(refused(entry("Run", "One go.", &["job"]), no_avoid).contains("no Avoid column"));
    // Without words to avoid, it's a row like any other.
    entry("Run", "One go.", &[])
        .into_glossary(no_avoid)
        .expect("a row like any other");
    let no_meaning = "| Term | Avoid |\n|---|---|\n| Bot | agent |\n";
    assert!(refused(entry("Run", "One go.", &[]), no_meaning).contains("no Meaning column"));
    let twice = "| Term | Meaning | Avoid |\n|---|---|---|\n| Bot | A. | |\n| bot | B. | |\n";
    assert!(refused(entry("Bot", "C.", &[]), twice).contains("two rows for `Bot`"));
    let broken = "| Term | Meaning | Avoid |\n|---|---|---|\n| Bot | A. |\n";
    assert!(
        refused(entry("Run", "One go.", &[]), broken).contains("the glossary can't be read"),
        "said before anything is written"
    );
}

/// A cell on more than one line, with something a person wouldn't see, a
/// `\`, or over its limit is refused, as are a word with a `,`, the term
/// itself and too many words; a word given twice is kept once.
#[test]
fn what_a_bot_gives_is_checked() {
    let new = |term: &str, meaning: &str, avoid: &[&str]| {
        let avoid: Vec<String> = avoid.iter().map(|w| (*w).to_string()).collect();
        Entry::new(term, meaning, &avoid)
    };
    let refusals = [
        (new("", "x", &[]), "term is empty"),
        (new("Order", " ", &[]), "meaning is empty"),
        (new("Or\nder", "x", &[]), "holds '\\n'"),
        (new("Order", "a\u{202e}b", &[]), "wouldn't see"),
        (new("Order", "C:\\orders", &[]), "holds a `\\`"),
        (new(&"x".repeat(MAX_TERM + 1), "x", &[]), "over 80"),
        (new("Order", "x", &["a,b"]), "holds a `,`"),
        (new("Order", "x", &["a|b"]), "holds a `|`"),
        (new("Order", "x", &["order"]), "the term itself"),
        (new("Order", "x", &["a"; MAX_AVOID + 1]), "at most 20"),
        (new("---", "---", &["---"]), "no letter or digit"),
        (new("Order", "---", &[]), "no letter or digit"),
        (new("Order", "x", &["-"]), "no letter or digit"),
        (new("Or`der", "x", &[]), "term holds a backtick"),
        (new("Order", "x", &["`a`b`"]), "avoids holds a backtick"),
    ];
    for (made, why) in refusals {
        let refused = made.expect_err(why);
        assert!(refused.contains(why), "{why}: {refused}");
    }
    let kept = new(" **Order** ", "`x`", &["buy", "Buy", " `sale` "]).expect("an entry");
    assert_eq!(kept.term, "Order");
    assert_eq!(kept.avoid, ["buy", "sale"]);
}

/// A row at odds with another is refused: a word it avoids that's another
/// row's term or avoided for another, or a term avoided for another.
#[test]
fn a_row_at_odds_with_another_is_refused() {
    let refused = |e: Entry| e.into_glossary(TEAM).expect_err("refused");
    assert!(refused(entry("Refund", "x", &["card"])).contains("the glossary's term `Card`"));
    assert!(refused(entry("Refund", "x", &["Ticket"])).contains("avoided already, for `Card`"));
    assert!(
        refused(entry("Purchase", "x", &[])).contains("a word the glossary avoids, for `Order`")
    );
    // Its own row's words are its own to change.
    entry("Card", "x", &["ticket", "issue", "task"])
        .into_glossary(TEAM)
        .expect("its own words");
}

/// A row that wouldn't read back as written is never written: an entry
/// made without [`Entry::new`]'s checks, whose meaning breaks its row in
/// two.
#[test]
fn a_row_that_doesnt_read_back_is_refused() {
    let unchecked = Entry {
        term: "Run".into(),
        meaning: "One\ngo.".into(),
        avoid: Vec::new(),
    };
    let refused = unchecked.into_glossary(TEAM).expect_err("refused");
    assert!(refused.contains("its row can't be read back"), "{refused}");
}

/// A table that can't say which cell is which, or a second table a term
/// could go in, is refused, whatever its columns: a short row would put
/// the term's meaning under another column.
#[test]
fn a_table_that_cant_be_read_cell_by_cell_is_refused() {
    let short = "| Term | Meaning | In code |\n|---|---|---|\n| Bot |\n";
    for term in ["Bot", "Run"] {
        let refused = entry(term, "x", &[])
            .into_glossary(short)
            .expect_err("refused");
        assert!(
            refused.contains("line 3: its row has 1 cells where its table's header has 3"),
            "{refused}"
        );
    }
    let two = format!("{TEAM}\n| Term | Meaning |\n|---|---|\n| Bot | A worker. |\n");
    let refused = entry("Run", "x", &[])
        .into_glossary(&two)
        .expect_err("refused");
    assert!(
        refused.contains("a second table with a Term column"),
        "{refused}"
    );
}

/// forge-dev's own glossary, a Term, Meaning and In code table, takes a
/// term: its domain-expert proposes into it.
#[test]
fn forge_dev_s_glossary_takes_a_term() {
    let ours = include_str!("../../../../../forge-dev/knowledge/GLOSSARY.md");
    let written = entry("Widget", "A thing on a screen.", &[])
        .into_glossary(ours)
        .expect("written");
    assert!(
        written.contains("| Widget | A thing on a screen. |  |"),
        "{written}"
    );
    assert_eq!(written.lines().count(), ours.lines().count() + 1);
}
