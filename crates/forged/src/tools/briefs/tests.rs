use super::*;
use std::os::unix::fs::symlink;

fn by() -> Proposer {
    Proposer {
        bot: "product-owner".into(),
        run_id: "r".into(),
        channel: "all".into(),
        notice_id: "n".into(),
    }
}

fn args(name: &str, content: &str, reason: &str) -> ProposeBriefArgs {
    ProposeBriefArgs {
        name: name.into(),
        content: content.into(),
        reason: reason.into(),
    }
}

/// Checked as it's decided, then proposed as it runs.
fn proposed(root: &Path, a: &ProposeBriefArgs) -> Outcome {
    match check(a, &Redactor::new(["sk-live-1".to_string()])) {
        Ok(brief) => propose(root, brief, by()),
        Err(why) => Outcome::refused(why),
    }
}

/// The refusal a proposal gets, or a panic if it was let through.
fn refusal(root: &Path, a: &ProposeBriefArgs) -> String {
    let out = proposed(root, a);
    assert!(!out.ok && out.write.is_none(), "let through: {a:?}");
    out.text
}

const TEXT: &str = "# CSV export\n\nExport the orders as CSV.\n";

#[test]
fn a_brief_is_its_name_its_text_and_why_and_nothing_is_written() {
    let root = tempfile::tempdir().unwrap();
    let out = proposed(root.path(), &args(" csv-export ", TEXT, " you asked "));
    let Some(Write::Proposal(p)) = out.write else {
        panic!("not proposed: {}", out.text);
    };
    let Proposing::Brief(ask) = &p.asking else {
        panic!("not a brief: {p:?}");
    };
    assert_eq!(ask.name, "csv-export");
    assert_eq!(p.asking.file(), "knowledge/briefs/csv-export.md");
    assert_eq!(
        (ask.reason.as_str(), ask.bot.as_str()),
        ("you asked", "product-owner")
    );
    assert_eq!((p.content.as_str(), p.base_sha256.as_str()), (TEXT, ""));
    assert!(!root.path().join("knowledge").exists(), "it only waits");
}

/// A name is a file's name in `knowledge/briefs/`, never a path.
#[test]
fn a_name_that_isnt_a_slug_is_refused() {
    let root = tempfile::tempdir().unwrap();
    for name in [
        "",
        "../x",
        "a/b",
        ".hidden",
        "CSV",
        "csv export",
        "x.md",
        "-x",
    ] {
        let why = refusal(root.path(), &args(name, TEXT, "why"));
        assert!(why.contains("`name` is the file's name"), "{name:?}: {why}");
    }
}

#[test]
fn a_text_that_cant_be_kept_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let big = "x".repeat(MAX_BRIEF + 1);
    for (text, said) in [
        ("  \n", "the text is empty"),
        (big.as_str(), "larger than 64 KB"),
        ("# A\u{202e}B\n", "a character a diff wouldn't show"),
        ("# A\rB\n", "a character a diff wouldn't show"),
        ("Use sk-live-1 here.\n", "looks like a secret"),
    ] {
        let why = refusal(root.path(), &args("csv-export", text, "why"));
        assert!(why.contains(said), "{text:?}: {why}");
    }
}

#[test]
fn a_reason_that_cant_be_shown_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let why = refusal(root.path(), &args("csv-export", TEXT, " "));
    assert!(why.contains("say why, in `reason`"), "{why}");
    for reason in ["one\ntwo", "a\u{200b}b", "for sk-live-1"] {
        let why = refusal(root.path(), &args("csv-export", TEXT, reason));
        assert!(why.contains("say why in plain words"), "{reason:?}: {why}");
    }
}

/// A brief is a new file: one there of the name, or a link of it, is
/// never written over.
#[test]
fn a_name_something_has_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let briefs = root.path().join("knowledge/briefs");
    std::fs::create_dir_all(&briefs).unwrap();
    std::fs::write(briefs.join("csv-export.md"), "ours").unwrap();
    symlink("/nowhere", briefs.join("gone.md")).unwrap();
    std::fs::create_dir(briefs.join("folder.md")).unwrap();
    for name in ["csv-export", "gone", "folder"] {
        let why = refusal(root.path(), &args(name, TEXT, "why"));
        assert!(why.contains("is there already"), "{name}: {why}");
    }
    assert!(
        proposed(root.path(), &args("other", TEXT, "why"))
            .write
            .is_some()
    );
}

/// `knowledge/` and `knowledge/briefs/` are folders or are missing: a link
/// to a folder, even one in the factory, or a file is refused.
#[test]
fn a_brief_goes_in_a_folder_never_through_a_link() {
    let away = tempfile::tempdir().unwrap();
    for (folder, linked) in [
        ("knowledge", true),
        ("knowledge", false),
        ("knowledge/briefs", true),
        ("knowledge/briefs", false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let (r, at) = (root.path(), root.path().join(folder));
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::create_dir(r.join("docs")).unwrap();
        // A link outside for `knowledge`, inside the factory for `briefs`.
        let to = if folder == "knowledge" {
            away.path()
        } else {
            &r.join("docs")
        };
        if linked {
            symlink(to, &at).unwrap();
        } else {
            std::fs::write(&at, "").unwrap();
        }
        let why = refusal(r, &args("csv-export", TEXT, "why"));
        assert!(
            why.contains(&format!("`{folder}` isn't a folder")),
            "{folder}: {why}"
        );
    }
}
