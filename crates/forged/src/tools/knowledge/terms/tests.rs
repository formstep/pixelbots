use super::*;
use std::os::unix::fs::symlink;

fn by() -> Proposer {
    Proposer {
        bot: "domain-expert".into(),
        run_id: "r".into(),
        channel: "domain-expert".into(),
        notice_id: "n".into(),
    }
}

fn args(term: &str, meaning: &str, avoid: &[&str], reason: &str) -> ProposeTermArgs {
    ProposeTermArgs {
        term: term.into(),
        meaning: meaning.into(),
        avoid: avoid.iter().map(|w| (*w).to_string()).collect(),
        reason: reason.into(),
    }
}

/// Checked as it's decided, then proposed as it runs.
fn proposed(root: &Path, a: &ProposeTermArgs) -> Outcome {
    match check(a, &Redactor::new(["sk-live-1".to_string()])) {
        Ok(term) => propose(root, term, by()),
        Err(why) => Outcome::refused(why),
    }
}

/// The refusal a proposal gets, or a panic if it was let through.
fn refusal(root: &Path, a: &ProposeTermArgs) -> String {
    let out = proposed(root, a);
    assert!(!out.ok && out.write.is_none(), "let through: {a:?}");
    out.text
}

const GLOSSARY_MD: &str = "# Glossary\n\n| Term | Meaning | Avoid |\n|---|---|---|\n| Card | A unit of work. | ticket |\n";

fn factory(glossary: &str) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    forge_testkit::write(root.path(), GLOSSARY, glossary);
    root
}

/// A term is its row and why: its text is its meaning, and nothing is
/// written.
#[test]
fn a_term_is_its_row_and_why_and_nothing_is_written() {
    let root = factory(GLOSSARY_MD);
    let out = proposed(
        root.path(),
        &args(
            " Order ",
            " What a customer buys. ",
            &["purchase"],
            " you said ",
        ),
    );
    let Some(Write::Proposal(p)) = out.write else {
        panic!("not proposed: {}", out.text);
    };
    let Proposing::Term(ask) = &p.asking else {
        panic!("not a term: {p:?}");
    };
    assert_eq!(
        (ask.term.as_str(), ask.avoid.as_slice(), ask.reason.as_str()),
        ("Order", ["purchase".to_string()].as_slice(), "you said")
    );
    assert_eq!(p.asking.file(), GLOSSARY);
    assert_eq!(p.content, "What a customer buys.");
    let now = std::fs::read_to_string(root.path().join(GLOSSARY)).unwrap();
    assert_eq!(now, GLOSSARY_MD, "it only waits");
}

/// What the row can't hold, a secret, a reason that isn't one line, and
/// a glossary that can't take the row are refused, saying why.
#[test]
fn what_the_glossary_cant_take_is_refused() {
    let root = factory(GLOSSARY_MD);
    let cases = [
        (args("Order", "a\nb", &[], "why"), "holds '\\n'"),
        (args("Order", "x", &["a,b"], "why"), "holds a `,`"),
        (
            args("Order", "sk-live-1", &[], "why"),
            "looks like a secret",
        ),
        (args("sk-live-1", "x", &[], "why"), "looks like a secret"),
        (
            args("Order", "x", &["sk-live-1"], "why"),
            "looks like a secret",
        ),
        (args("Order", "x", &[], ""), "say why"),
        (args("Order", "x", &[], "a\nb"), "on one line"),
        (
            args("Order", "x", &["card"], "why"),
            "the glossary's term `Card`",
        ),
        (
            args("Ticket", "x", &[], "why"),
            "a word the glossary avoids",
        ),
    ];
    for (a, says) in cases {
        let why = refusal(root.path(), &a);
        assert!(why.starts_with("Nothing was proposed: "), "{why}");
        assert!(why.contains(says), "{says}: {why}");
    }
    let no_avoid = factory("| Term | Meaning |\n|---|---|\n| Card | A unit. |\n");
    let why = refusal(no_avoid.path(), &args("Order", "x", &["buy"], "why"));
    assert!(why.contains("no Avoid column"), "{why}");
    // At the most Forge shows, with room for no row.
    let most = usize::try_from(MAX_SHOWN).unwrap();
    let big = factory(&format!(
        "{GLOSSARY_MD}\n{}\n",
        "x".repeat(most - GLOSSARY_MD.len() - 2)
    ));
    let why = refusal(big.path(), &args("Order", "x", &[], "why"));
    assert!(why.contains("the glossary would be larger than"), "{why}");
}

/// A glossary that's a link, or isn't a file, is never read through.
#[test]
fn a_glossary_that_isnt_a_plain_file_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    forge_testkit::write(elsewhere.path(), "GLOSSARY.md", GLOSSARY_MD);
    std::fs::create_dir(root.path().join("knowledge")).unwrap();
    symlink(
        elsewhere.path().join("GLOSSARY.md"),
        root.path().join(GLOSSARY),
    )
    .unwrap();
    let why = refusal(root.path(), &args("Order", "x", &[], "why"));
    assert!(why.contains("a link"), "{why}");
}

/// With no glossary, the row makes one when it's accepted.
#[test]
fn with_no_glossary_a_term_is_proposed() {
    let root = tempfile::tempdir().unwrap();
    let out = proposed(root.path(), &args("Order", "x", &["buy"], "why"));
    assert!(
        matches!(out.write, Some(Write::Proposal(_))),
        "{}",
        out.text
    );
    assert!(!root.path().join("knowledge").exists(), "it only waits");
}
