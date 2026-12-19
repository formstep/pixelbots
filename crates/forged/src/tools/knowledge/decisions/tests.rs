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

fn args(name: &str, content: &str) -> ProposeAdrArgs {
    ProposeAdrArgs {
        name: name.into(),
        content: content.into(),
        reason: "decided with you".into(),
    }
}

/// Checked as it's decided, then proposed as it runs.
fn proposed(root: &Path, a: &ProposeAdrArgs) -> Outcome {
    match check(a, &Redactor::new(["sk-live-1".to_string()])) {
        Ok(decision) => propose(root, decision, by()),
        Err(why) => Outcome::refused(why),
    }
}

fn refusal(root: &Path, a: &ProposeAdrArgs) -> String {
    let out = proposed(root, a);
    assert!(!out.ok && out.write.is_none(), "let through: {a:?}");
    out.text
}

const TEXT: &str = "# Store events in SQLite\n\nOne file, one writer.\n";

fn factory(files: &[&str]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    for file in files {
        forge_testkit::write(
            root.path(),
            &format!("knowledge/adr/{file}"),
            "# A decision\n",
        );
    }
    root
}

/// A decision is its name, its text and why; its number comes when it's
/// accepted, and nothing is written.
#[test]
fn a_decision_waits_unnumbered_and_nothing_is_written() {
    let root = factory(&["0001-first.md"]);
    let out = proposed(root.path(), &args(" store-events ", TEXT));
    let Some(Write::Proposal(p)) = out.write else {
        panic!("not proposed: {}", out.text);
    };
    let Proposing::Decision(ask) = &p.asking else {
        panic!("not a decision: {p:?}");
    };
    assert_eq!(ask.name, "store-events");
    assert_eq!(p.asking.file(), "knowledge/adr/NNNN-store-events.md");
    assert_eq!(p.content, TEXT);
    assert_eq!(
        files(root.path()).unwrap(),
        ["0001-first.md"],
        "it only waits"
    );
}

/// A name a decision has, whatever its number, a name that isn't a slug,
/// a text that can't be kept and a folder that isn't one are refused.
#[test]
fn what_cant_be_made_is_refused() {
    let root = factory(&["0004-store-events.md"]);
    let why = refusal(root.path(), &args("store-events", TEXT));
    assert!(
        why.contains("a decision `store-events` is there already"),
        "{why}"
    );
    assert!(why.contains("knowledge/adr/0004-store-events.md"), "{why}");
    for name in ["", "../x", "0005-x", "x.md", "A"] {
        let why = refusal(root.path(), &args(name, TEXT));
        assert!(why.contains("`name` is the file's name"), "{name:?}: {why}");
    }
    assert!(refusal(root.path(), &args("x", "sk-live-1")).contains("looks like a secret"));
    assert!(refusal(root.path(), &args("x", " ")).contains("empty"));
    let file = tempfile::tempdir().unwrap();
    forge_testkit::write(file.path(), "knowledge/adr", "not a folder");
    assert!(refusal(file.path(), &args("x", TEXT)).contains("`knowledge/adr` isn't a folder"));
    let linked = tempfile::tempdir().unwrap();
    std::fs::create_dir(linked.path().join("knowledge")).unwrap();
    symlink(
        root.path().join("knowledge/adr"),
        linked.path().join("knowledge/adr"),
    )
    .unwrap();
    assert!(refusal(linked.path(), &args("x", TEXT)).contains("isn't a folder"));
}

/// The next number is one after the highest, whatever else is there.
#[test]
fn the_next_number_is_one_after_the_highest() {
    let none = tempfile::tempdir().unwrap();
    assert_eq!(next(none.path()), Ok(1));
    let root = factory(&[
        "0001-a.md",
        "0023-b.md",
        "README.md",
        "x-0099.md",
        "0007-c.md",
    ]);
    assert_eq!(next(root.path()), Ok(24));
    let full = factory(&[&format!("{}-z.md", u32::MAX)]);
    assert!(next(full.path()).unwrap_err().contains("run out"));
    assert_eq!(
        named(root.path(), &Slug::new("b").unwrap()),
        Ok(Some("0023-b.md".into()))
    );
}
