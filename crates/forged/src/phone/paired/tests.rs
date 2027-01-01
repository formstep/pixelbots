//! Every key here is made for its test and every folder is a temporary one.

use super::*;
use forge_phone::keys::{MacKey, Signs as _};
use forge_phone::relay::Hex;
use std::fs::Permissions;
use std::os::unix::fs::PermissionsExt as _;
use tempfile::TempDir;

const TIME: &str = "2026-12-24T10:20:00Z";

fn relay() -> RelayAddress {
    "relay.example".parse().unwrap()
}

fn key() -> PublicKey {
    MacKey::generate().unwrap().public_key()
}

fn now() -> Timestamp {
    TIME.parse().unwrap()
}

fn phone(door: u8) -> NewPhone {
    NewPhone {
        name: Name::claimed("iPhone 15"),
        key: key(),
        answer_key: Some(key()),
        door: Hex([door; 16]),
    }
}

fn open(dir: &TempDir) -> Paired {
    Paired::open(dir.path()).unwrap()
}

fn add(paired: &mut Paired, new: NewPhone) -> Result<u32, Refused> {
    paired.add(&relay(), new, now())
}

/// A folder with `count` paired phones, numbered from 1.
fn with_phones(count: u8) -> (TempDir, Paired) {
    let dir = tempfile::tempdir().unwrap();
    let mut paired = open(&dir);
    for door in 1..=count {
        assert_eq!(add(&mut paired, phone(door)).unwrap(), u32::from(door));
    }
    (dir, paired)
}

fn file(dir: &TempDir) -> PathBuf {
    dir.path().join(FILE)
}

fn text(dir: &TempDir) -> String {
    std::fs::read_to_string(file(dir)).unwrap()
}

/// `text` as a private file, opened.
fn opened(text: &str) -> Result<Paired, Unusable> {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(file(&dir), text).unwrap();
    std::fs::set_permissions(file(&dir), Permissions::from_mode(0o600)).unwrap();
    let opened = Paired::open(dir.path());
    assert_eq!(std::fs::read_to_string(file(&dir)).unwrap(), text, "kept");
    opened
}

fn numbers(paired: &Paired) -> Vec<u32> {
    paired.phones().iter().map(|p| p.number).collect()
}

#[test]
fn no_file_is_no_phones_and_makes_none() {
    let dir = tempfile::tempdir().unwrap();
    let paired = open(&dir);
    assert!(paired.phones().is_empty());
    assert_eq!(paired.relay(), None);
    assert!(paired.signed_answers());
    assert!(!file(&dir).exists());
}

#[test]
fn what_is_kept_reads_back() {
    let (dir, mut paired) = with_phones(1);
    let mut no_answers = phone(2);
    no_answers.answer_key = None;
    add(&mut paired, no_answers).unwrap();
    let again = open(&dir);
    assert_eq!(again.phones(), paired.phones());
    assert_eq!(again.relay(), Some(&relay()));
    assert!(again.signed_answers());
    assert_eq!(again.phones()[1].answer_key, None);
}

#[test]
fn the_switch_is_kept_and_no_phone_loses_anything_by_it() {
    let (dir, mut paired) = with_phones(2);
    let phones = paired.phones().to_vec();
    for on in [false, false, true] {
        paired.take_signed_answers(on).unwrap();
        for kept in [&paired, &open(&dir)] {
            assert_eq!(kept.signed_answers(), on);
            assert_eq!(kept.phones(), phones);
        }
    }
    // It's there for the next phone, too.
    paired.take_signed_answers(false).unwrap();
    add(&mut paired, phone(3)).unwrap();
    assert!(!open(&dir).signed_answers());
}

#[test]
fn before_a_phone_was_ever_paired_there_is_no_switch() {
    let dir = tempfile::tempdir().unwrap();
    let mut paired = open(&dir);
    for on in [false, true] {
        let refused = paired.take_signed_answers(on).unwrap_err();
        let why = "No phone is paired. Pair one with pixelbots phone pair.";
        assert_eq!(refused.to_string(), why);
    }
    assert!(paired.signed_answers());
    assert!(!file(&dir).exists());
}

/// The file as spec-relay §5.1 shows it.
#[test]
fn the_file_is_as_the_spec_has_it() {
    let (key, answer_key) = (key(), key());
    let base64 = |key: &PublicKey| STANDARD.encode(key.as_der());
    let as_written = format!(
        r#"relay = "forge-relay.example.workers.dev"
signed_answers = false
next = 3

[[phone]]
number = 1
name = "iPhone 15"
key = "{}"
answer_key = "{}"
door = "01010101010101010101010101010101"
paired = 2026-12-24T10:20:00Z
seen = 2026-12-24T18:02:11Z
"#,
        base64(&key),
        base64(&answer_key),
    );
    let paired = opened(&as_written).unwrap();
    assert!(!paired.signed_answers());
    let phone = &paired.phones()[0];
    assert_eq!(
        (phone.key.0, phone.answer_key),
        (key, Some(Key(answer_key)))
    );
    assert_eq!(phone.door, Hex([1; 16]));
    assert_eq!(phone.paired, At(now()));
    assert_eq!(toml::to_string(&paired.held).unwrap(), as_written);
}

/// Without `seen`, a forged that starts again takes a phone for one that
/// never came back.
#[test]
fn that_a_phone_came_in_is_kept_for_that_phone_alone() {
    let (dir, mut paired) = with_phones(2);
    paired.saw(2, now()).unwrap();
    let seen = |paired: &Paired| paired.phones().iter().map(|p| p.seen).collect::<Vec<_>>();
    assert_eq!(seen(&open(&dir)), [None, Some(At(now()))]);
    let refused = paired.saw(3, now()).unwrap_err();
    assert!(matches!(refused, Refused::NotPaired(3)));
    // On the disk or not at all.
    std::fs::remove_file(file(&dir)).unwrap();
    std::fs::create_dir(file(&dir)).unwrap();
    assert!(matches!(paired.saw(1, now()), Err(Refused::Io(_))));
    assert_eq!(seen(&paired), [None, Some(At(now()))]);
}

#[test]
fn a_time_is_kept_to_the_second() {
    let dir = tempfile::tempdir().unwrap();
    let late = "2026-12-24T10:20:00.987Z".parse().unwrap();
    let mut paired = open(&dir);
    paired.add(&relay(), phone(1), late).unwrap();
    assert!(text(&dir).contains("paired = 2026-12-24T10:20:00Z\n"));
}

#[test]
fn the_file_is_private_also_in_place_of_one_that_wasnt() {
    let (dir, mut paired) = with_phones(1);
    let mode = || std::fs::metadata(file(&dir)).unwrap().mode() & 0o777;
    assert_eq!(mode(), 0o600);
    std::fs::set_permissions(file(&dir), Permissions::from_mode(0o644)).unwrap();
    add(&mut paired, phone(2)).unwrap();
    assert_eq!(mode(), 0o600);
}

#[test]
fn a_file_others_may_read_or_write_is_refused() {
    let (dir, _) = with_phones(1);
    for mode in [0o640, 0o620, 0o604, 0o602, 0o644, 0o666] {
        std::fs::set_permissions(file(&dir), Permissions::from_mode(mode)).unwrap();
        let refused = Paired::open(dir.path());
        assert!(matches!(refused, Err(Unusable::NotPrivate)), "{mode:o}");
    }
}

#[test]
fn a_link_a_pipe_or_a_folder_is_refused() {
    let (elsewhere, _) = with_phones(1);
    let dir = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(file(&elsewhere), file(&dir)).unwrap();
    assert!(matches!(Paired::open(dir.path()), Err(Unusable::Io(_))));

    let dir = tempfile::tempdir().unwrap();
    let mode = nix::sys::stat::Mode::from_bits_truncate(0o600);
    nix::unistd::mkfifo(&file(&dir), mode).unwrap();
    let refused = Paired::open(dir.path());
    assert!(matches!(refused, Err(Unusable::NotPrivate)));

    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(file(&dir)).unwrap();
    std::fs::set_permissions(file(&dir), Permissions::from_mode(0o700)).unwrap();
    let refused = Paired::open(dir.path());
    assert!(matches!(refused, Err(Unusable::NotPrivate)));
}

/// A reader that has the old file open goes on with the whole old one, and
/// a link put in its place isn't written through.
#[test]
fn a_change_replaces_the_file_and_never_writes_into_it() {
    let (dir, mut paired) = with_phones(1);
    let before = text(&dir);
    let mut old = File::open(file(&dir)).unwrap();
    add(&mut paired, phone(2)).unwrap();
    let mut read = String::new();
    old.read_to_string(&mut read).unwrap();
    assert_eq!(read, before);

    let theirs = dir.path().join("theirs");
    std::fs::write(&theirs, "theirs").unwrap();
    std::fs::remove_file(file(&dir)).unwrap();
    std::os::unix::fs::symlink(&theirs, file(&dir)).unwrap();
    paired.remove(1).unwrap();
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "theirs");
    assert_eq!(numbers(&open(&dir)), [2]);
}

#[test]
fn a_change_that_cant_be_written_changes_nothing() {
    let (dir, mut paired) = with_phones(1);
    let before = text(&dir);
    std::fs::set_permissions(dir.path(), Permissions::from_mode(0o500)).unwrap();
    let added = add(&mut paired, phone(2));
    let removed = paired.remove(1);
    std::fs::set_permissions(dir.path(), Permissions::from_mode(0o700)).unwrap();
    assert!(matches!(added, Err(Refused::Io(_))));
    assert!(matches!(removed, Err(Refused::Io(_))));
    assert_eq!(numbers(&paired), [1]);
    assert_eq!(text(&dir), before);
    assert_eq!(
        add(&mut paired, phone(2)).unwrap(),
        2,
        "and none was used up"
    );
}

/// The rename itself fails: nothing is left beside the file.
#[test]
fn a_change_that_cant_take_the_files_place_changes_nothing() {
    let (dir, mut paired) = with_phones(1);
    std::fs::remove_file(file(&dir)).unwrap();
    std::fs::create_dir(file(&dir)).unwrap();
    assert!(matches!(paired.remove(1), Err(Refused::Io(_))));
    assert_eq!(numbers(&paired), [1]);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_number_is_never_given_twice() {
    let (dir, mut paired) = with_phones(2);
    paired.remove(2).unwrap();
    assert_eq!(add(&mut paired, phone(3)).unwrap(), 3);
    paired.remove(1).unwrap();
    paired.remove(3).unwrap();
    let mut again = open(&dir);
    assert!(again.phones().is_empty());
    assert_eq!(add(&mut again, phone(4)).unwrap(), 4);
}

#[test]
fn the_last_number_isnt_given_again() {
    let with_next =
        |next: u32| format!("relay = \"relay.example\"\nsigned_answers = true\nnext = {next}\n");
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(file(&dir), with_next(u32::MAX)).unwrap();
    std::fs::set_permissions(file(&dir), Permissions::from_mode(0o600)).unwrap();
    let mut paired = open(&dir);
    let refused = add(&mut paired, phone(1));
    assert!(matches!(refused, Err(Refused::NoNumber)));
    assert_eq!(text(&dir), with_next(u32::MAX));
}

#[test]
fn a_ninth_phone_is_refused_until_one_is_removed() {
    let (dir, mut paired) = with_phones(8);
    let before = text(&dir);
    let refused = add(&mut paired, phone(9)).unwrap_err();
    assert!(matches!(refused, Refused::Full));
    assert_eq!(refused.to_string(), "8 phones are paired; remove one first");
    assert_eq!(text(&dir), before);
    paired.remove(3).unwrap();
    assert_eq!(add(&mut paired, phone(9)).unwrap(), 9);
}

#[test]
fn a_key_or_a_door_of_another_phone_is_refused() {
    let (dir, mut paired) = with_phones(1);
    let before = text(&dir);
    let held = paired.phones()[0].clone();
    let (its_key, its_answers) = (held.key.0, held.answer_key.unwrap().0);
    let good = phone(2);
    for (what, new) in [
        (
            "its key",
            NewPhone {
                key: its_key,
                ..good.clone()
            },
        ),
        (
            "its answer key",
            NewPhone {
                answer_key: Some(its_answers),
                ..good.clone()
            },
        ),
        (
            "its answer key to connect",
            NewPhone {
                key: its_answers,
                ..good.clone()
            },
        ),
        (
            "its door",
            NewPhone {
                door: held.door,
                ..good.clone()
            },
        ),
        (
            "one key for both",
            NewPhone {
                answer_key: Some(good.key),
                ..good.clone()
            },
        ),
    ] {
        assert!(
            matches!(add(&mut paired, new), Err(Refused::Used)),
            "{what}"
        );
    }
    assert_eq!(text(&dir), before);
    assert_eq!(add(&mut paired, good).unwrap(), 2);
}

#[test]
fn another_relay_waits_until_no_phone_is_paired() {
    let (dir, mut paired) = with_phones(1);
    let other: RelayAddress = "other.example".parse().unwrap();
    let refused = paired.add(&other, phone(2), now());
    assert!(matches!(refused, Err(Refused::OtherRelay)));
    assert_eq!(paired.relay(), Some(&relay()));
    paired.remove(1).unwrap();
    assert_eq!(paired.add(&other, phone(2), now()).unwrap(), 2);
    assert_eq!(open(&dir).relay(), Some(&other));
}

#[test]
fn removing_forgets_that_phone_and_no_other() {
    let (dir, mut paired) = with_phones(3);
    assert_eq!(paired.remove(2).unwrap().door, Hex([2; 16]));
    assert_eq!(numbers(&paired), [1, 3]);
    assert_eq!(numbers(&open(&dir)), [1, 3]);
    for number in [0, 2, 4] {
        let refused = paired.remove(number);
        assert!(matches!(refused, Err(Refused::NotPaired(n)) if n == number));
    }
    let nobody = tempfile::tempdir().unwrap();
    let refused = open(&nobody).remove(1);
    assert!(matches!(refused, Err(Refused::NotPaired(1))));
    assert!(!file(&nobody).exists());
}

#[test]
fn a_turned_off_switch_stays_off() {
    let off = "relay = \"relay.example\"\nsigned_answers = false\nnext = 1\n";
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(file(&dir), off).unwrap();
    std::fs::set_permissions(file(&dir), Permissions::from_mode(0o600)).unwrap();
    add(&mut open(&dir), phone(1)).unwrap();
    assert!(!open(&dir).signed_answers());
}

/// Each is the good file with one thing changed, so nothing else refuses it.
#[test]
fn a_file_that_doesnt_read_is_refused_and_left_as_it_is() {
    let (dir, _) = with_phones(1);
    let good = text(&dir);
    opened(&good).unwrap();
    let line = |name: &str| {
        let start = format!("{name} = ");
        let found = good.lines().find(|line| line.starts_with(&start));
        found.unwrap().to_string()
    };
    let change = |from: &str, to: &str| {
        let changed = good.replacen(from, to, 1);
        assert_ne!(changed, good, "{from}");
        changed
    };
    let (key, answer_key) = (line("key"), line("answer_key"));
    let off_the_curve = {
        let mut der = STANDARD.decode(key.split('"').nth(1).unwrap()).unwrap();
        der[90] ^= 1;
        format!("key = \"{}\"", STANDARD.encode(der))
    };
    for (what, text) in [
        ("nothing", String::new()),
        ("no TOML", "[[[".to_string()),
        ("cut off", good[..good.len() / 2].to_string()),
        ("no relay", change(&line("relay"), "")),
        (
            "no relay's address",
            change("relay.example", "https://relay.example"),
        ),
        ("no switch", change("signed_answers = true", "")),
        ("no next", change("next = 2", "")),
        ("a next below 0", change("next = 2", "next = -1")),
        ("a next too large", change("next = 2", "next = 4294967296")),
        (
            "a field it doesn't know",
            change("next = 2", "next = 2\nlater = 1"),
        ),
        (
            "a phone's it doesn't know",
            change("number = 1", "number = 1\nlater = 1"),
        ),
        (
            "a field twice",
            change("number = 1", "number = 1\nnumber = 1"),
        ),
        ("no key", change(&key, "")),
        ("an empty key", change(&key, "key = \"\"")),
        ("no base64", change(&key, "key = \"?\"")),
        ("a key off the curve", change(&key, &off_the_curve)),
        (
            "an empty answer key",
            change(&answer_key, "answer_key = \"\""),
        ),
        ("a short door", change(&line("door"), "door = \"0101\"")),
        (
            "a door in capitals",
            change(&line("door"), &format!("door = \"{}\"", "AB".repeat(16))),
        ),
        ("no name", change(&line("name"), "")),
        ("a name that's a number", change(&line("name"), "name = 15")),
        ("a time in quotes", change(TIME, &format!("\"{TIME}\""))),
        ("a time of no zone", change(TIME, "2026-12-24T10:20:00")),
        (
            "a time in no year TOML can write",
            change(TIME, "0000-01-01T00:00:00+01:00"),
        ),
    ] {
        let refused = opened(&text);
        assert!(matches!(refused, Err(Unusable::Malformed { .. })), "{what}");
    }
}

/// It's only shown, so it never costs you your phones: an update of Forge
/// may hide a character that one before it kept.
#[test]
fn a_stored_name_todays_rules_write_differently_is_cleaned() {
    let (dir, _) = with_phones(1);
    let good = text(&dir);
    let long = "a".repeat(41);
    for (stored, shown) in [
        ("iPhone\u{200b} 15", "iPhone 15"),
        ("iPhone\\u001b[2J", "iPhone[2J"),
        ("", "a phone"),
        (&long, &long[..40]),
    ] {
        let paired = opened(&good.replacen("iPhone 15", stored, 1)).unwrap();
        assert_eq!(paired.phones()[0].name.as_str(), shown, "{stored:?}");
    }
}

#[test]
fn a_file_that_contradicts_itself_is_refused() {
    let (dir, mut paired) = with_phones(2);
    let good = text(&dir);
    let held = paired.phones().to_vec();
    let door = |n: usize| held[n].door.to_string();
    let key = |n: usize| String::from(held[n].key);
    let answers = |n: usize| String::from(held[n].answer_key.unwrap());
    for (why, from, to) in [
        ("two phones have one number", "number = 2", "number = 1"),
        (
            "a phone's number wasn't given out yet",
            "number = 1",
            "number = 0",
        ),
        (
            "a phone's number wasn't given out yet",
            "next = 3",
            "next = 2",
        ),
        (
            "a phone's number wasn't given out yet",
            "next = 3",
            "next = 0",
        ),
        ("a key or a door is there twice", &door(1), &door(0)),
        ("a key or a door is there twice", &key(1), &key(0)),
        ("a key or a door is there twice", &answers(1), &answers(0)),
        ("a key or a door is there twice", &answers(0), &key(0)),
    ] {
        assert!(good.contains(from), "{from}");
        let refused = opened(&good.replace(from, to));
        let Err(Unusable::Inconsistent(said)) = refused else {
            panic!("{why}: {refused:?}");
        };
        assert_eq!(said, why);
    }
    let nobody = "relay = \"relay.example\"\nsigned_answers = true\nnext = 0\n";
    assert!(matches!(opened(nobody), Err(Unusable::Inconsistent(_))));

    // Nine that are right but for their number.
    for door in 3..=8 {
        add(&mut paired, phone(door)).unwrap();
    }
    let mut nine = paired.held.clone().unwrap();
    let mut ninth = nine.phones[0].clone();
    (ninth.number, ninth.door) = (9, Hex([9; 16]));
    (ninth.key, ninth.answer_key) = (Key(self::key()), None);
    nine.phones.push(ninth);
    nine.next = 10;
    let refused = opened(&toml::to_string(&nine).unwrap());
    let Err(Unusable::Inconsistent(said)) = refused else {
        panic!("a ninth phone: {refused:?}");
    };
    assert_eq!(said, "it has more phones than can be paired");
}

/// What goes to the log says where, and never what stands there.
#[test]
fn a_refusal_says_nothing_the_file_holds() {
    let (dir, paired) = with_phones(1);
    let door = paired.phones()[0].door.to_string();
    let broken = text(&dir).replace(&format!("\"{door}\""), &format!("[\"{door}\"]"));
    let refused = opened(&broken).unwrap_err();
    let line = broken.lines().position(|l| l.starts_with("door")).unwrap() + 1;
    let said = refused.to_string();
    assert_eq!(said, format!("phone.toml doesn't read at line {line}"));
    assert!(!format!("{refused:?} {paired:?}").contains(&door));
}

#[test]
fn a_claimed_name_is_cut_and_has_nothing_hidden() {
    for (claimed, kept) in [
        ("iPhone 15", "iPhone 15"),
        ("  Onur's iPhone\n", "Onur's iPhone"),
        ("a\u{1b}[2J\u{202e}b\u{200b}", "a[2Jb"),
        ("", "a phone"),
        (" \n\u{200b}", "a phone"),
    ] {
        assert_eq!(Name::claimed(claimed).as_str(), kept, "{claimed:?}");
    }
    assert_eq!(Name::claimed(&"ä".repeat(41)).as_str(), "ä".repeat(40));
    // Cut in front of a space, it still reads back.
    let cut = Name::claimed(&format!("{} b", "a".repeat(39)));
    assert_eq!(Name::claimed(cut.as_str()), cut);
}
