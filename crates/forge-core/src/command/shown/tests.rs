use super::*;
use crate::command::parse;

/// What's hidden of a line is a word of a command, never a command, an
/// operator or a program's name, and it's hidden however it's quoted. A
/// value that starts where a program's name does is a command, not hidden.
#[test]
fn a_shown_line_hides_secrets_and_no_command() {
    let secrets = Redactor::new(
        ["./deploy.sh", "it's-a-pass-123", "correct horse battery"].map(String::from),
    )
    .and_found(["; touch pwned", "touch built now"].map(String::from));
    for (line, shown) in [
        // One that holds an operator runs across it.
        ("echo hi ; touch pwned", "echo hi ; [redacted] [redacted]"),
        ("touch built now", "touch built now"),
        ("./deploy.sh > ./deploy.sh", "./deploy.sh > [redacted]"),
        ("sh ./deploy.sh && ls", "sh [redacted] && ls"),
        ("./login \"it's-a-pass-123\"", "./login [redacted]"),
        ("./login \"-p it's-a-pass-123\"", "./login '-p [redacted]'"),
        ("./login -p=\"it's-a-pass-123\"", "./login -p=[redacted]"),
        (
            "PASS=\"it's-a-pass-123\" ./login",
            "PASS=[redacted] ./login",
        ),
        ("./a=./deploy.sh x", "./a=./deploy.sh x"),
        (
            "PASS=correct horse battery ./login",
            "[redacted] [redacted] [redacted] ./login",
        ),
        (
            "./login correct horse battery | cat",
            "./login [redacted] [redacted] [redacted] | cat",
        ),
        // What `env` starts is a program too.
        (
            "env A=1 ./deploy.sh ./deploy.sh",
            "env A=1 ./deploy.sh [redacted]",
        ),
        (
            "env A=1 \"B=it's-a-pass-123\" ./deploy.sh",
            "env A=1 B=[redacted] ./deploy.sh",
        ),
        (
            "env A=./deploy.sh ./deploy.sh",
            "env A=[redacted] ./deploy.sh",
        ),
        // The same letters, written by a bot, are no mark.
        ("echo '[redacted]'", "echo '[redacted]'"),
        ("echo 'a b' 2>&1", "echo 'a b' 2>&1"),
    ] {
        let parsed = parse(line).unwrap();
        assert_eq!(parsed.shown(&secrets), shown, "{line}");
        let across = line.starts_with("PASS=correct") || line.contains(';');
        assert_eq!(parsed.crosses_secret(&secrets), across, "{line}");
    }
}

/// A secret the parser reads as words and operators, as a word and a
/// redirect, or that runs into a program's name, can't be shown without
/// telling a part of it: such a line isn't run, and nothing it covers is
/// shown, a program's name neither.
#[test]
fn a_secret_across_commands_is_never_shown() {
    let secrets = Redactor::new(
        [
            "abc;def12345",
            "hunter2|hunter2",
            "s3cret word99",
            "a>bcdefgh",
            "password",
            "abcdefgh;",
            "a b c d e",
            "ab;cd ef",
            "s3cret wo;rd99",
            "ploy.sh --prod",
        ]
        .map(String::from),
    );
    for (line, shown) in [
        ("./login abc;def12345", "./login [redacted] ; [redacted]"),
        (
            "./login abc;def12345 x",
            "./login [redacted] ; [redacted] x",
        ),
        ("echo hunter2|hunter2", "echo [redacted] | [redacted]"),
        // Spelled out, with spaces put in.
        (
            "./x abc ; d ef12345",
            "./x [redacted] ; [redacted] [redacted]",
        ),
        ("./login s3cret ; word99", "./login [redacted] ; [redacted]"),
        (
            "./login s3cret&&word99 -x",
            "./login [redacted] && [redacted] -x",
        ),
        ("./x a>bcdefgh", "./x [redacted] > [redacted]"),
        (
            "mysql > out -pabc;def12345",
            "mysql > out [redacted] ; [redacted]",
        ),
        ("./x 2>&1 abc;def12345", "./x 2>&1 [redacted] ; [redacted]"),
        ("./login abcdefgh;", "./login [redacted]"),
        (
            "./x -p a>bcdefgh -u me",
            "./x -p [redacted] > [redacted] -u me",
        ),
        // A value of one word, its letters on both sides of a sign.
        ("cat pass > word", "cat [redacted] > [redacted]"),
        // A value whose words are short, or hold a sign themselves.
        ("./x ab ; cde", "./x [redacted] ; [redacted]"),
        (
            "./x a b ; c d e",
            "./x [redacted] [redacted] ; [redacted] [redacted] [redacted]",
        ),
        ("./x ab;cd ef", "./x [redacted] ; [redacted] [redacted]"),
        (
            "./x s3cret ; wo;rd99",
            "./x [redacted] ; [redacted] ; [redacted]",
        ),
        // A file and the word after it, written apart.
        ("./login >s3cret word99", "./login > [redacted] [redacted]"),
        // Into a program's name from inside it.
        ("./deploy.sh --prod", "[redacted] [redacted]"),
    ] {
        let parsed = parse(line).unwrap();
        assert!(parsed.crosses_secret(&secrets), "{line}");
        assert_eq!(parsed.shown(&secrets), shown, "{line}");
    }
    // A match may start inside another: each is looked at.
    let repeats = Redactor::new(["abcdefgh;abcdefgh".to_string()]);
    let line = parse("echo 'abcdefgh;abcdefgh';abcdefgh").unwrap();
    assert!(line.crosses_secret(&repeats));
    assert_eq!(line.shown(&repeats), "echo [redacted] ; [redacted]");
    // Within one command's words, it's hidden word by word and the line
    // runs.
    for (line, shown) in [
        ("./login 'abc;def12345'", "./login [redacted]"),
        (
            "./login s3cret word99 ; ls",
            "./login [redacted] [redacted] ; ls",
        ),
        ("./x 'a>bcdefgh' > out", "./x [redacted] > out"),
        ("./x -p a 2>&1 >bcdefgh", "./x -p a 2>&1 > bcdefgh"),
        ("echo hunter2 ; ls", "echo hunter2 ; ls"),
        ("./x abc def12345", "./x [redacted] [redacted]"),
        // Its parts apart, with other words between, spell nothing.
        ("./x abc ; ls def12345", "./x abc ; ls def12345"),
        ("./x pass -v > word", "./x pass -v > word"),
    ] {
        let parsed = parse(line).unwrap();
        assert!(!parsed.crosses_secret(&secrets), "{line}");
        assert_eq!(parsed.shown(&secrets), shown, "{line}");
    }
}

/// What a line shows, read once, is the same wherever it's shown: the
/// commands and files as the line has them.
#[test]
fn a_line_is_shown_alike_in_each_part() {
    let secrets = Redactor::new(["a>bcdefgh", "s3cret word99"].map(String::from));
    let all = parse("./x a>bcdefgh ; ./y s3cret word99 > log")
        .unwrap()
        .shown_all(&secrets);
    assert!(all.crosses);
    assert_eq!(
        all.line,
        "./x [redacted] > [redacted] ; ./y [redacted] [redacted] > log"
    );
    assert_eq!(
        all.commands,
        ["./x [redacted]", "./y [redacted] [redacted]"]
    );
    assert_eq!(all.files, [vec!["[redacted]"], vec!["log"]]);
}

/// A value that hides every word of an `env` line, `env` and its program
/// too, hides the program it starts: such a line isn't run.
#[test]
fn a_value_over_a_whole_env_line_crosses_it() {
    let found = Redactor::default().and_found(["env PASS=hunter22 ./login".to_string()]);
    let line = parse("env PASS=hunter22 ./login").unwrap();
    assert!(line.crosses_secret(&found));
}

/// A long line and a long value that matches in many places overlapping
/// are read in time linear in both.
#[test]
fn a_long_line_is_read_at_once() {
    let value = "a".repeat(10_000);
    let secrets = Redactor::default().and_found([value]);
    let line = format!("./x {}", vec!["a"; 20_000].join(" "));
    let all = parse(&line).unwrap().shown_all(&secrets);
    assert!(!all.crosses);
    assert!(all.commands[0].starts_with("./x [redacted] [redacted]"));
    assert!(all.commands[0].ends_with("[redacted] [redacted]"));
}

/// However many settings a command has, where its program is is found
/// once: a line of 30 000 of them is read in well under a second.
#[test]
fn a_line_of_many_settings_is_read_at_once() {
    let secrets = Redactor::new(["hunter2secret".to_string()]);
    for first in ["./x", "env"] {
        let line = format!("{first} {} ./y", vec!["a=b"; 30_000].join(" "));
        let line = parse(&line).unwrap();
        let start = std::time::Instant::now();
        let all = line.shown_all(&secrets);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(3),
            "{first}"
        );
        assert!(!all.crosses);
    }
}

/// A redirect said to be after more words than its command has is read at
/// its end, not left out.
#[test]
fn a_redirect_past_the_end_is_read_at_it() {
    let secrets = Redactor::new(["a>bcdefgh".to_string()]);
    let mut line = parse("./x a").unwrap();
    line.segments[0].redirects.push(crate::command::Redirect {
        kind: RedirectKind::Out,
        target: "bcdefgh".into(),
        after: 9,
    });
    assert!(line.crosses_secret(&secrets));
    assert_eq!(line.shown(&secrets), "./x [redacted] > [redacted]");
}

/// A secret that starts before a program and goes on into it would be
/// told by the program's name, which is always shown.
#[test]
fn a_program_inside_a_secret_is_found() {
    let secrets = Redactor::new(["correct horse battery".to_string()])
        .and_found(["./deploy.sh --prod".to_string()]);
    let words = |line: &str| parse(line).unwrap().segments.remove(0).words;
    for line in [
        "env PASS=correct horse battery ./login",
        "env A=1 PASS=correct horse battery",
    ] {
        assert!(hides_program(&words(line), &secrets), "{line}");
    }
    for line in [
        "env PASS='correct horse battery' ./login",
        "env A=1 ./deploy.sh --prod",
        "./deploy.sh --prod",
        "./login correct horse battery",
        "correct horse battery",
    ] {
        assert!(!hides_program(&words(line), &secrets), "{line}");
    }
    // One that starts at the program hides nothing after it, as for a
    // program alone.
    let shown = parse("env A=1 ./deploy.sh --prod").unwrap();
    assert_eq!(shown.shown(&secrets), "env A=1 ./deploy.sh --prod");
    assert!(!shown.crosses_secret(&secrets));
    // One Forge keeps, which no bot chose, is hidden there too, and such a
    // line isn't run: its program would tell a part of it.
    let kept = Redactor::new(["./deploy.sh --prod".to_string()]);
    let line = parse("env A=1 ./deploy.sh --prod").unwrap();
    assert!(line.crosses_secret(&kept));
    assert_eq!(line.shown(&kept), "env A=1 [redacted] [redacted]");
    let refused = parse("env PASS=correct horse battery ./login").unwrap();
    assert!(refused.crosses_secret(&secrets));
    assert_eq!(
        refused.shown(&secrets),
        "env [redacted] [redacted] [redacted] ./login"
    );
}
