//! Which sentences [`Redactor::told`] tells, and what it hides of them.

use super::*;

fn none() -> Redactor {
    Redactor::default()
}

/// Bold, struck, code or over two lines, a value is one all the same,
/// also where a mark is a letter of its own.
#[test]
fn marks_and_blanks_in_a_secret_dont_hide_it() {
    let r = Redactor::new(
        [
            "tok-4f9a2c7e1b",
            "star*4f9a2c7e",
            "line_4f9a2c7e",
            "wave~4f9a2c7e",
            "tick`4f9a2c7e",
            r"back\4f9a2c7e",
            "two words 4f9a",
        ]
        .map(String::from),
    )
    .and_found(["found-4f9a2c".to_string()]);
    for text in [
        "tok-4f9a2c7e1b",
        "It's tok-**4f9a**2c7e1b.",
        "It's tok-__4f9a__2c7e1b.",
        "It's tok-~~4f9a~~2c7e1b.",
        "It's tok-`4f9a`2c7e1b.",
        r"It's tok-\4f9a2c7e1b.",
        "It's tok-4f9a 2c7e1b.",
        "It's tok-4f9a\n  2c7e1b.",
        "~~It's tok-**4f9a**2c7e1b.~~",
        "It's star***4f9a**2c7e.",
        "It's star4f9a2c7e.",
        "It's line___4f9a__2c7e.",
        "It's wave~**4f9a**2c7e.",
        "It's tick`**4f9a**2c7e.",
        r"It's back\**4f9a**2c7e.",
        "It's two **words**\n4f9a.",
        "It's found-**4f9a**2c.",
    ] {
        assert!(r.holds_marked_secret(text), "{text:?}");
    }
    for text in [
        "",
        "** __ ~~",
        "It's tok-4f9a.",
        "**All** `good`, 4f9a2c7e.",
    ] {
        assert!(!r.holds_marked_secret(text), "{text:?}");
    }
}

/// `ghp_` is known by its underscore, so a key is looked for with those.
#[test]
fn marks_and_a_line_end_in_a_key_dont_hide_it() {
    let (half, rest) = ("a1B2".repeat(5), "c3D4".repeat(5));
    for text in [
        format!("It's ghp_{half}{rest}."),
        format!("It's ghp_**{half}**{rest}."),
        format!("It's ghp_~~{half}~~{rest}."),
        format!("It's ghp_`{half}`{rest}."),
        format!(r"It's ghp_{half}\{rest}."),
        format!("It's ghp_{half}\n{rest}."),
        format!("It's ghp_{half} **{rest}**."),
    ] {
        assert!(none().holds_marked_secret(&text), "{text:?}");
    }
    for text in ["ghp_ is how one **starts**.", "sk-learn is a `library`."] {
        assert!(!none().holds_marked_secret(text), "{text:?}");
    }
}

/// However short its lines are, a key is one over all of them: after its
/// prefix, a word with a capital or a digit is taken for a part of it.
#[test]
fn a_key_over_many_lines_is_known() {
    let body = "a1B2c3D4e5F6".repeat(3);
    let over = |prefix: &str, len: usize| {
        let parts: Vec<&str> = (0..body.len())
            .step_by(len)
            .map(|at| &body[at..body.len().min(at + len)])
            .collect();
        format!("It's {prefix}{}, as you said.", parts.join("\n"))
    };
    for text in [
        over("ghp_", 12),
        over("ghp_", 9),
        over("ghp_\n", 12),
        over("(ghp_", 9),
        over("KEY=ghp_", 4),
        over("sk-", 6),
        over("Bearer ", 7),
        over("ghp_", 9).replace('\n', "** **"),
        over("ghp_", 9).replace('\n', "\u{2800}"),
        over("ghp___", 9),
    ] {
        assert!(none().holds_marked_secret(&text), "{text:?}");
    }
    for text in [
        "sk-learn is a library",
        "sk-learn is a library that works well with others",
        "sk-learn 1 is a library that works with Python 3 and NumPy 2",
        "The ghp_ prefix, then 36 letters: GitHub makes them",
        "ghp_a1B2, ghp_c3D4 and ghp_e5F6 are cut short",
        "task-sk-A1 B2 C3 D4 E5 F6 G7 H8 I9 J10 K11",
        "Bearer of bad news",
    ] {
        assert!(!none().holds_marked_secret(text), "{text:?}");
    }
}

/// Bold with `__` puts letters in a key that end it, or that keep its
/// prefix from starting a word. The one its prefix ends with stays.
#[test]
fn bold_with_underscores_in_a_key_doesnt_hide_it() {
    let (half, rest) = ("a1B2".repeat(5), "c3D4".repeat(5));
    for text in [
        format!("It's ghp___{half}__{rest}."),
        format!("It's ghp_{half}__{rest}__."),
        format!("It's __ghp_{half}__{rest}."),
        format!("It's ghp_{half}__\n{rest}__."),
    ] {
        assert!(none().holds_marked_secret(&text), "{text:?}");
    }
    for text in [
        "`ghp___init__` is a name.",
        "sk-learn's `__init__` is long.",
    ] {
        assert!(!none().holds_marked_secret(text), "{text:?}");
    }
}

/// A bot may write a `.env` file. A value that's nearly all marks and
/// blanks would hide each sentence with the few letters left of it, so
/// it's known only as it's written. No bot chooses what Forge keeps.
#[test]
fn a_found_value_with_few_letters_hides_no_sentence() {
    let found = |value: &str| Redactor::default().and_found([value.to_string()]);
    let ran = "It ran 100 tests, seven more.";
    for value in [
        "0 0 * * *",
        "e*******",
        "s*e*v*e*n",
        "s\u{2800}e\u{2800}v e n",
    ] {
        let r = found(value);
        assert_eq!(r.told(ran, ran), ran, "{value}");
        let written = format!("It's {value}.");
        assert_eq!(r.told(&written, &written), "It's [redacted].");
    }
    let eight = found("ab*cd_ef~gh");
    let bold = "It's abcd**efgh**.";
    assert_eq!(eight.told(bold, bold), MARK);
    let kept = Redactor::new(["s*e*v*e*n".to_string()]);
    assert_eq!(kept.told(ran, ran), MARK);
    // Found in a file too, it's still one Forge keeps.
    let both = kept.and_found(["s*e*v*e*n".to_string()]);
    assert_eq!(both.told(ran, ran), MARK);
}

/// A key's first line may be long enough to be known by itself. Then what
/// goes on after it is more of it, side by side or with words between.
#[test]
fn a_sentence_with_more_of_a_hidden_key_isnt_told() {
    let line = "a1B2c3D4e5F6g7H8i9J0k1L2";
    let sk = format!("sk-{line}");
    let ghp = format!("ghp_{}", "a1B2c3".repeat(5));
    let pem = "-----BEGIN PRIVATE KEY-----";
    for reply in [
        format!("It's {sk}\n{line}\n{line}, as you said."),
        format!("It's {sk} and {line}."),
        format!("It's {ghp}\n{line}."),
        format!("It's {ghp} and then {line}."),
        format!("It's {ghp}\nd4E5f6G7."),
        format!("It's {sk}\n**d4E5**f6G7."),
        format!("It's {sk}\nd4E5__f6G7__."),
        format!("It's Bearer {line}\n{line}."),
        // Signs a token may have in it leave no part of it long.
        format!("It's {sk}\na1B2c/d3E4f+g5H6i."),
        format!("It's Bearer {line}\na1B2c.d3E4f=g5H6i."),
        format!("It's {pem} {line} and {line}."),
        // It can't be told from more of the key.
        format!("It's {sk}, gone since 81141f17."),
    ] {
        assert_eq!(none().told(&reply, &reply), MARK, "{reply:?}");
        // As the sentence is once the reply was cleared.
        let clear = none().redact(&reply);
        assert_eq!(none().told(&clear, &reply), MARK, "{reply:?}");
    }
    // Only words, names and numbers follow it.
    for words in [
        "from Anthropic, for the DOCUMENTATION on 2026-12-29, see #228",
        "in crates/forge-core/src/redact.rs",
        "in docs/spec.md, and/or README.md",
    ] {
        let reply = format!("Since 81141f17 it's {sk} {words}.");
        let told = format!("Since 81141f17 it's [redacted] {words}.");
        assert_eq!(none().told(&reply, &reply), told);
    }
}

/// A commit's hash is hidden for no other reason than a key before it: not
/// for a value, which a bot may have written in a `.env` file.
#[test]
fn a_commits_hash_without_a_key_is_told() {
    let hash = "81141f17c4f0d2b5a6e7980b1c2d3e4f5a6b7c8d";
    let r = none().and_found(["developer".to_string()]);
    for (reply, told) in [
        (format!("It's in {hash}."), format!("It's in {hash}.")),
        (
            format!("The developer has it in {hash}."),
            format!("The [redacted] has it in {hash}."),
        ),
    ] {
        assert_eq!(r.told(&reply, &reply), told);
        assert_eq!(r.told(&r.redact(&reply), &reply), told);
    }
}

/// `Bearer` starts a title as well as a token. With ordinary words after
/// it, in capitals or not, it's told; one that mixes capitals or digits in
/// could be a part of a token.
#[test]
fn a_title_that_starts_with_bearer_is_told() {
    for title in [
        "Bearer Tokens Explained For New Team Members",
        "Bearer Token-Based Authentication Explained",
        "Bearer API Tokens Explained For 2026",
        "BEARER TOKENS EXPLAINED FOR NEW TEAM MEMBERS",
        "Bearer Tokens. Everything You Need To Know",
    ] {
        assert_eq!(none().told(title, title), title);
    }
    for title in [
        "Bearer a1B2c3D4 e5F6g7H8",
        "Bearer Abcdefgh i9J0k1L2",
        "Bearer OAuth2 Tokens Explained",
    ] {
        assert_eq!(none().told(title, title), MARK, "{title}");
    }
}

/// What's spelled out is hidden first, where it stands: only a secret
/// that's left after that takes the sentence with it.
#[test]
fn a_sentence_is_told_with_its_plain_secrets_hidden_in_place() {
    let r = Redactor::new(["tok-4f9a2c7e1b", "correct horse battery"].map(String::from));
    for (sentence, told) in [
        ("**It** works.", "**It** works."),
        ("It's tok-4f9a2c7e1b, ~~all~~.", "It's [redacted], ~~all~~."),
        ("It's tok-**4f9a**2c7e1b, ~~all~~.", MARK),
        ("It's tok-4f9a2c7e1b or tok-4f9a 2c7e1b.", MARK),
        // Drawn as a space, and told as one.
        ("It's correct\u{2800}horse battery.", MARK),
    ] {
        assert_eq!(r.told(sentence, sentence), told, "{sentence:?}");
    }
    let plain = "It works.";
    assert!(matches!(r.told(plain, plain), Cow::Borrowed(_)));
}

/// The first sentence of a reply may be all of a long one, and is read as
/// the factory's lead is told of it. A word is joined to no more words than
/// the shortest key has letters.
#[test]
fn telling_takes_no_longer_for_what_the_sentence_is_made_of() {
    let nearly = format!("ghp_ {}a ", "A ".repeat(29));
    let key = format!("sk-{} Explained ", "a1B2".repeat(6));
    let known = Redactor::new(["aaaaaaaa".to_string()]).and_found(["b_b_b_b_b_b_b_b_".to_string()]);
    let parts = [
        "ghp_ ", "ghp_A ", "sk- ", "Bearer ", "A", "A ", "__", "*", "\u{2800}",
    ];
    for part in parts.into_iter().chain([nearly.as_str(), key.as_str()]) {
        let text = part.repeat((1 << 20) / part.len());
        let (done, is_done) = std::sync::mpsc::channel();
        let known = known.clone();
        std::thread::spawn(move || {
            known.told(&text, &text);
            let _ = done.send(());
        });
        let limit = std::time::Duration::from_secs(20);
        is_done.recv_timeout(limit).expect(part);
    }
}

/// Without its marks and blanks nothing is left of it, and nothing is in
/// every text.
#[test]
fn a_value_of_marks_alone_is_in_no_text() {
    let r = Redactor::new(["********".to_string(), "__ ~~ `` __".to_string()]);
    assert!(!r.holds_marked_secret("It works."));
    assert!(r.holds_marked_secret("It's ********."));
}
