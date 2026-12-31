use super::*;
use crate::tools::files::tests::{Fixture, fixture};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\x05\0\0\0\x02\xd0rest";
const JPEG: &[u8] = b"\xff\xd8\xff\xe0\0\x04ab\xff\xc0\0\x0b\x08\x02\xd0\x05\0rest";
const TOKEN: &str = "tok-4f9a2c7e1b";

fn args(value: Value) -> ShowResultArgs {
    serde_json::from_value(value).expect("arguments")
}

fn show(f: &Fixture, value: Value) -> Result<NewResult, String> {
    let secrets = Redactor::new([TOKEN.to_string()]);
    checked(Some(&f.ws), "r".into(), &args(value), &secrets)
}

fn with_pictures() -> Fixture {
    let f = fixture();
    std::fs::write(f.root.join("before.png"), PNG).unwrap();
    std::fs::write(f.root.join("after.jpg"), JPEG).unwrap();
    f
}

#[test]
fn pictures_are_kept_as_they_are_on_disk() {
    let f = with_pictures();
    let shown = show(
        &f,
        json!({
            "words": " The export opens in Excel ",
            "before": "before.png",
            "after": "after.jpg",
            "tried": [{ "words": "Opens in Excel", "worked": true }],
        }),
    )
    .expect("shown");
    assert_eq!(shown.words, "The export opens in Excel");
    assert_eq!(shown.before.expect("before").bytes, PNG);
    assert_eq!(shown.after.expect("after").mime_type, "image/jpeg");
    assert!(shown.tried[0].worked);
}

#[test]
fn what_was_tried_is_enough_without_a_picture() {
    let f = fixture();
    let tried = json!({ "words": "Faster", "tried": [{ "words": "Ran it", "worked": false }] });
    assert_eq!(show(&f, tried).expect("shown").after, None);
}

/// A picture is read as `read_file` reads: from the project folder alone,
/// and nothing that isn't a picture is taken for one.
#[test]
fn no_other_file_is_taken_for_a_picture() {
    let f = with_pictures();
    std::fs::write(f.root.parent().unwrap().join("outside/x.png"), PNG).unwrap();
    std::fs::write(f.root.join(".git/x.png"), PNG).unwrap();
    std::fs::write(f.root.join("factory/.env"), PNG).unwrap();
    std::os::unix::fs::symlink("../outside/x.png", f.root.join("link.png")).unwrap();
    std::fs::write(f.root.join("notes.png"), "not a picture").unwrap();
    std::fs::write(f.root.join("page.svg"), "<svg/>").unwrap();
    std::fs::create_dir(f.root.join("folder.png")).unwrap();
    let mut big = PNG.to_vec();
    big.resize(MAX_PICTURE + 1, 0);
    std::fs::write(f.root.join("big.png"), big).unwrap();
    // A flat one of 40,000 by 40,000 is a small file.
    let mut huge = PNG.to_vec();
    huge[16..24].copy_from_slice(&[0, 0, 0x9c, 0x40, 0, 0, 0x9c, 0x40]);
    std::fs::write(f.root.join("huge.png"), huge).unwrap();
    std::fs::write(f.root.join("cut.png"), &PNG[..20]).unwrap();
    let keys = [PNG, b"\nKEY=", TOKEN.as_bytes(), b"\n"].concat();
    std::fs::write(f.root.join("keys.png"), keys).unwrap();
    for path in [
        "huge.png",
        "cut.png",
        "keys.png",
        "../outside/x.png",
        "link.png",
        ".git/x.png",
        "factory/.env",
        "notes.png",
        "page.svg",
        "src/lib.rs",
        "folder.png",
        "gone.png",
        "big.png",
        "",
    ] {
        let after = show(&f, json!({ "words": "Now", "after": path }));
        assert!(after.is_err(), "{path}: {after:?}");
        let both = json!({ "words": "Now", "before": path, "after": "before.png" });
        assert!(show(&f, both).is_err(), "{path} as the one before");
    }
}

#[test]
fn a_run_without_a_folder_shows_no_picture() {
    let secrets = Redactor::default();
    let shown = args(json!({ "words": "Now", "after": "a.png" }));
    let why = checked(None, "r".into(), &shown, &secrets).expect_err("refused");
    assert!(why.contains("no project folder"), "{why}");
}

#[test]
fn words_you_cant_read_whole_are_refused() {
    let f = with_pictures();
    let long = "a".repeat(MAX_WORDS + 1);
    let secret = format!("The key is {TOKEN}");
    for words in ["", "  ", "two\nlines", "a\u{202e}b", &long, &secret] {
        let shown = show(&f, json!({ "words": words, "after": "after.jpg" }));
        assert!(shown.is_err(), "{words:?}");
        let tried = json!({ "words": "Now", "tried": [{ "words": words, "worked": true }] });
        assert!(show(&f, tried).is_err(), "{words:?} as what was tried");
    }
}

#[test]
fn a_result_that_shows_nothing_is_refused() {
    let f = with_pictures();
    let many = vec![json!({ "words": "Ran it", "worked": true }); MAX_TRIED + 1];
    for value in [
        json!({ "words": "Now" }),
        json!({ "words": "Now", "before": "before.png" }),
        json!({ "words": "Now", "tried": many }),
    ] {
        assert!(show(&f, value.clone()).is_err(), "{value}");
    }
}
