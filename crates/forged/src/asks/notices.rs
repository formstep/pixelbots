//! What the notices of a permission ask say: that a run asks, and what you
//! answered. They're sentences of Forge's with a bot's words in them: each
//! of those is in quotes it can't close, and without secrets.

use super::Told;
use super::shown::{self, code};
use crate::tools::board::board_name;
use forge_core::approval::{
    AskTarget, EditAsk, GrantScope, Keep, MoveAsk, PermissionAsk, Resolution, StartAsk,
};
use forge_core::command::Shown;
use forge_core::redact::{MARK, Redactor};
use forge_core::text::{Lines, marked, start};
use std::fmt::Write as _;

/// The most of a bot's words of several lines a notice quotes.
const MAX_QUOTED: usize = 120;

/// Each of `rules` as [`code`].
fn rules(rules: &[String], secrets: &Redactor) -> String {
    let each = rules.iter().map(|rule| code(&shown::line(rule, secrets)));
    each.collect::<Vec<_>>().join(", ")
}

/// A bot's words, or yours, on one line.
pub(super) fn quoted(text: &str, secrets: &Redactor) -> String {
    let line = secrets
        .redact(text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    format!("\"{}\"", marked(&line, Lines::One).replace('"', "'"))
}

/// The start of a bot's words, on one line.
fn quoted_start(text: &str, secrets: &Redactor) -> String {
    quoted(&start(&secrets.redact(text), MAX_QUOTED), secrets)
}

/// The secrets an OK would give: `` with the secret `KEY` ``, and to which
/// command of the line `shown`, if it has several.
fn giving(shown: &Shown, told: &Told) -> String {
    let each = told.given().map(|(i, _, names)| {
        let names: Vec<String> = names.iter().map(|name| code(name.as_str())).collect();
        let s = if names.len() == 1 { "" } else { "s" };
        let to = if told.is_one_command() {
            String::new()
        } else {
            let command = shown.commands.get(i).map_or(MARK, String::as_str);
            format!(" for {}", code(command))
        };
        format!("the secret{s} {}{to}", names.join(", "))
    });
    let each: Vec<String> = each.collect();
    if each.is_empty() {
        String::new()
    } else {
        format!(" with {}", each.join(", "))
    }
}

/// What a run asks, in a line: ``developer asks to run `cargo test` ``,
/// with each secret your OK would give it.
pub fn asking(bot: &str, ask: &PermissionAsk, secrets: &Redactor) -> String {
    let name = |text: &str| code(&secrets.name(text));
    match &ask.target {
        AskTarget::Command { line, .. } => {
            let all = shown::all(line, secrets);
            let gives = giving(&all, &Told::by(&ask.target));
            format!("{bot} asks to run {}{gives}", code(&all.line))
        }
        AskTarget::File { op, path, .. } => format!("{bot} asks to {op} {}", name(path)),
        AskTarget::Card {
            project,
            title,
            ready: None,
            ..
        } => format!(
            "{bot} asks to create the card {} on {}",
            quoted(title, secrets),
            board_name(project)
        ),
        AskTarget::Card {
            project,
            title,
            ready: Some(ready),
            ..
        } => format!(
            "{bot} asks to create the card {} in Ready on {}, for {}, which starts {}",
            quoted(title, secrets),
            board_name(project),
            name(&ready.assignee),
            secrets.redact(&ready.starts)
        ),
        AskTarget::Tool {
            server,
            tool,
            arguments,
        } => format!(
            "{bot} asks to call {} of the MCP server {} with {}",
            name(tool),
            name(server),
            code(&start(&shown::arguments(arguments, secrets), MAX_QUOTED))
        ),
        AskTarget::Comment { card, text } => format!(
            "{bot} asks to comment on card #{card}: {}",
            quoted_start(text, secrets)
        ),
        AskTarget::Move(asked) => format!("{bot} asks to {}", moving(asked, secrets)),
        AskTarget::Edit(asked) => format!("{bot} asks to {}", editing(asked, secrets)),
    }
}

/// `move card #4 "Export CSV" from Backlog to Ready on app's board, which
/// starts a run of developer`.
fn moving(asked: &MoveAsk, secrets: &Redactor) -> String {
    let card = &asked.card;
    let (number, title) = (card.number, quoted(&card.title, secrets));
    let own = board_name(&card.project);
    if let Some(into) = &asked.into {
        let into = board_name(into.as_str());
        return format!("move card #{number} {title} from {own} to {into}");
    }
    let mut said = format!(
        "move card #{number} {title} from {} to {} on {own}",
        secrets.redact(&asked.from.name),
        secrets.redact(&asked.to.name),
    );
    if !asked.says_what_starts() {
        return said;
    }
    let starts = asked.starts.iter();
    let mut each: Vec<String> = starts.map(|s| starting(s, card.number, secrets)).collect();
    each.extend(asked.sets_off.iter().map(|s| {
        let starts = secrets.redact(&s.starts);
        format!("{starts} by the routine `{}`", s.routine)
    }));
    if each.is_empty() {
        said.push_str(", which starts nothing: no bot is assigned to it");
    } else {
        let _ = write!(said, ", which starts {}", each.join(", "));
    }
    said
}

/// `a run of developer on card #5 "Import CSV" once #4 is done`: the card
/// only if it isn't the one that's `moved`.
fn starting(start: &StartAsk, moved: i64, secrets: &Redactor) -> String {
    let mut said = secrets.redact(&start.starts).into_owned();
    if start.card != moved {
        let title = quoted(&start.title, secrets);
        let _ = write!(said, " on card #{} {title}", start.card);
    }
    said.push_str(&start.once());
    said
}

/// `change the title and labels of card #4 "Export CSV"`.
fn editing(asked: &EditAsk, secrets: &Redactor) -> String {
    format!(
        "change the {} of card #{} {} on {}",
        asked.fields().join(", "),
        asked.number,
        quoted(&asked.title, secrets),
        board_name(&asked.project)
    )
}

/// The notice posted where the run asks: what it asks (its [`asking`]
/// line), the bot's reason, what shows it whole and how to answer. It may
/// be all you read before you do, so it offers only the answers the ask
/// takes, and says what keeping one keeps.
pub fn asked(what: &str, id: i64, ask: &PermissionAsk, secrets: &Redactor) -> String {
    let mut text = what.to_string();
    if let Some(reason) = ask.reason.as_deref().filter(|r| !r.trim().is_empty()) {
        let _ = write!(text, " (reason: {})", quoted(reason, secrets));
    }
    let _ = write!(
        text,
        ". It waits for your answer: in the Mac app, or `pixelbots approval show {id}`, then "
    );
    // A line a secret has come to run across since it was checked: nothing
    // of it can be kept, nor shown as a rule.
    let crosses = match &ask.target {
        AskTarget::Command { line, .. } => shown::all(line, secrets).crosses,
        _ => false,
    };
    let _ = match &ask.keep {
        _ if crosses => write!(
            text,
            "`pixelbots approval resolve {id} deny` (a secret runs across it: it can't run)."
        ),
        Keep::Rules(kept) => write!(
            text,
            "`pixelbots approval resolve {id} once|run|mac|team|deny` (run, mac and team keep {}).",
            rules(kept, secrets)
        ),
        Keep::OnlyOnce(why) => {
            write!(
                text,
                "`pixelbots approval resolve {id} once|deny` (only once: {why})."
            )
        }
    };
    text
}

/// The notice posted when you answer.
pub fn answered(
    bot: &str,
    ask: &PermissionAsk,
    resolution: &Resolution,
    secrets: &Redactor,
) -> String {
    let name = |text: &str| code(&secrets.name(text));
    let command = |line: &str| code(&shown::line(line, secrets));
    let what = match (&resolution.command, &ask.target) {
        (Some(edited), _) => format!("{} (as you edited it)", command(edited)),
        (None, AskTarget::Command { line, .. }) => command(line),
        (None, AskTarget::File { op, path, .. }) => format!("{op} {}", name(path)),
        (None, AskTarget::Card { title, ready, .. }) => {
            let ready = if ready.is_some() { " in Ready" } else { "" };
            format!("the card {}{ready}", quoted(title, secrets))
        }
        (None, AskTarget::Comment { card, .. }) => format!("the comment on card #{card}"),
        (None, AskTarget::Move(asked)) => {
            format!(
                "moving card #{} to {}",
                asked.card.number,
                secrets.redact(&asked.to.name)
            )
        }
        (None, AskTarget::Edit(asked)) => format!("the change to card #{}", asked.number),
        (None, AskTarget::Tool { server, tool, .. }) => name(&format!("{server}.{tool}")),
    };
    let rules = rules(&resolution.rules, secrets);
    match resolution.answer {
        GrantScope::Once => format!("You allowed {what} once."),
        GrantScope::Run => format!("You allowed {rules} for the rest of this run."),
        GrantScope::Mac => format!("You allowed {rules} for {bot} on this Mac, from now on."),
        GrantScope::Team => format!(
            "You allowed {rules} for this run and proposed it for the team \
             (in {bot}'s bot.toml); it applies to other runs once you accept the proposal."
        ),
        GrantScope::Deny => match &resolution.words {
            None => format!("You denied {what}."),
            Some(words) => format!(
                "You denied {what}, and {bot} reads why when it goes on: {}.",
                quoted(words, secrets)
            ),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::super::TAINTED;
    use super::*;
    use forge_core::approval::{CardAsked, SetsOff, Was};
    use forge_core::board::{Column, Priority};
    use forge_core::run::FileOp;
    use forge_core::secret::SecretName;

    fn key(name: &str) -> SecretName {
        SecretName::new(name).expect("a secret's name")
    }

    fn none() -> Redactor {
        Redactor::default()
    }

    fn ask() -> PermissionAsk {
        PermissionAsk {
            tool: "run_command".into(),
            target: AskTarget::Command {
                line: "cargo test".into(),
                asking: vec!["cargo test".into()],
                cwd: "/p".into(),
                given: Vec::new(),
            },
            reason: Some("check my fix".into()),
            keep: Keep::Rules(vec!["cargo test".into()]),
        }
    }

    #[test]
    fn a_board_ask_says_what_the_bot_would_write() {
        let ask = |target| PermissionAsk {
            tool: "t".into(),
            target,
            reason: Some("found a bug".into()),
            keep: Keep::Rules(vec!["board.create_card".into()]),
        };
        let card = ask(AskTarget::Card {
            project: "app".into(),
            title: "Flaky test".into(),
            description: String::new(),
            labels: Vec::new(),
            priority: None,
            ready: None,
        });
        let what = asking("qa", &card, &none());
        assert_eq!(
            what,
            "qa asks to create the card \"Flaky test\" on project `app`'s board"
        );
        assert!(asked(&what, 4, &card, &none()).contains("(reason: \"found a bug\")"));
        let long = "word ".repeat(100);
        let comment = ask(AskTarget::Comment {
            card: 7,
            text: format!("Fixed:\n{long}"),
        });
        let what = asking("qa", &comment, &none());
        assert!(
            what.starts_with("qa asks to comment on card #7: \"Fixed: word word"),
            "{what}"
        );
        assert!(what.ends_with("…\"") && !what.contains('\n'), "{what}");
        let deny = Resolution {
            answer: GrantScope::Deny,
            command: None,
            rules: Vec::new(),
            words: None,
            said: None,
        };
        assert_eq!(
            answered("qa", &comment, &deny, &none()),
            "You denied the comment on card #7."
        );
        let why = Resolution {
            words: Some("say \"what\"\nyou  tried, not s3cret-word".into()),
            ..deny
        };
        let secrets = Redactor::default().and_found(["s3cret-word".to_string()]);
        assert_eq!(
            answered("qa", &comment, &why, &secrets),
            "You denied the comment on card #7, and qa reads why when it goes on: \"say 'what' \
             you tried, not [redacted]\"."
        );
    }

    /// A move says what it starts, and an edit what it changes; neither
    /// says a card's texts beyond its title, nor a secret in that.
    #[test]
    fn a_change_to_a_card_says_what_it_does_and_starts() {
        let start = |card, title: &str, after: &[i64]| StartAsk {
            card,
            title: title.into(),
            bot: forge_core::Slug::new("developer").expect("an id"),
            starts: "a run of developer".into(),
            after: after.to_vec(),
        };
        let moved = |to: Column, starts| MoveAsk {
            card: CardAsked {
                number: 4,
                version: 9,
                project: "app".into(),
                title: "Export s3cret-word".into(),
                description: "GET /orders.csv".into(),
                labels: Vec::new(),
                priority: Priority::Normal,
                assignee: None,
                tainted: false,
            },
            from: Column::InProgress.into(),
            to: to.into(),
            into: None,
            starts,
            sets_off: Vec::new(),
        };
        let secrets = Redactor::default().and_found(["s3cret-word".to_string()]);
        let ask = |target| PermissionAsk { target, ..ask() };
        let says = |target| asking("lead", &ask(target), &secrets);
        let head = format!("lead asks to move card #4 \"Export {MARK}\" from In progress to");
        for (to, starts, said) in [
            (Column::Done, Vec::new(), "Done on project `app`'s board"),
            (
                Column::Ready,
                Vec::new(),
                "Ready on project `app`'s board, which starts nothing: no bot is assigned to it",
            ),
            (
                Column::Done,
                vec![start(4, "Export", &[]), start(5, "Import", &[4, 6])],
                "Done on project `app`'s board, which starts a run of developer, a run of \
                 developer on card #5 \"Import\" once #4 and #6 are done",
            ),
        ] {
            assert_eq!(
                says(AskTarget::Move(Box::new(moved(to, starts)))),
                format!("{head} {said}")
            );
        }
        let mut drafted = moved(Column::Ready, vec![start(4, "Export", &[])]);
        drafted.sets_off = vec![SetsOff {
            routine: forge_core::Slug::new("draft").expect("an id"),
            starts: "writer".into(),
        }];
        assert_eq!(
            says(AskTarget::Move(Box::new(drafted))),
            format!(
                "{head} Ready on project `app`'s board, which starts a run of developer, writer \
                 by the routine `draft`"
            )
        );
        let away = MoveAsk {
            into: forge_core::Slug::new("shop").ok(),
            ..moved(Column::InProgress, Vec::new())
        };
        let away = says(AskTarget::Move(Box::new(away)));
        assert!(away.ends_with("from project `app`'s board to project `shop`'s board"));
        let edited = AskTarget::Edit(Box::new(EditAsk {
            number: 4,
            version: 9,
            project: "app".into(),
            title: "Export s3cret-word".into(),
            new_title: Some("Export orders".into()),
            description: None,
            labels: Some(Was {
                was: Vec::new(),
                now: vec!["api".into()],
            }),
            priority: None,
            assignee: None,
        }));
        assert_eq!(
            says(edited.clone()),
            format!(
                "lead asks to change the title, labels of card #4 \"Export {MARK}\" on project \
                 `app`'s board"
            )
        );
        let once = Resolution {
            answer: GrantScope::Once,
            command: None,
            rules: Vec::new(),
            words: None,
            said: None,
        };
        let answered = |target| answered("lead", &ask(target), &once, &secrets);
        assert_eq!(
            answered(AskTarget::Move(Box::new(moved(Column::Done, Vec::new())))),
            "You allowed moving card #4 to Done once."
        );
        assert_eq!(answered(edited), "You allowed the change to card #4 once.");
    }

    /// A line a secret has come to run across offers no rule to keep, nor
    /// shows one: each would tell a part of it.
    #[test]
    fn a_crossing_line_offers_no_rule() {
        let line = "./show.sh s3cret ; word99 x";
        let mut ask = ask();
        ask.target = AskTarget::Command {
            line: line.into(),
            asking: vec!["./show.sh s3cret".into(), "word99 x".into()],
            cwd: "/p".into(),
            given: Vec::new(),
        };
        let secrets = Redactor::default().and_found(["s3cret word99".to_string()]);
        for keep in [
            Keep::Rules(vec!["./show.sh s3cret".into(), "word99 x".into()]),
            Keep::OnlyOnce("a factory policy asks each time".into()),
        ] {
            ask.keep = keep;
            let what = asking("developer", &ask, &secrets);
            let said = asked(&what, 3, &ask, &secrets);
            for part in ["s3cret", "word99"] {
                assert!(!said.contains(part), "{part}: {said}");
            }
            // Nothing that would be refused is offered: not even once.
            assert!(said.contains("resolve 3 deny` (a secret"), "{said}");
        }
    }

    #[test]
    fn notices_say_what_was_asked_and_answered() {
        let what = asking("developer", &ask(), &none());
        assert_eq!(what, "developer asks to run `cargo test`");
        assert_eq!(
            asked(&what, 3, &ask(), &none()),
            "developer asks to run `cargo test` (reason: \"check my fix\"). It waits for your \
             answer: in the Mac app, or `pixelbots approval show 3`, then `pixelbots approval resolve 3 \
             once|run|mac|team|deny` (run, mac and team keep `cargo test`)."
        );
        // What an OK would give is named, and no answer offered that the
        // ask doesn't take.
        let mut secret = ask();
        secret.reason = None;
        secret.keep = Keep::OnlyOnce(TAINTED.into());
        let AskTarget::Command { given, .. } = &mut secret.target else {
            panic!("a command");
        };
        *given = vec![vec![key("STRIPE_TEST_KEY")]];
        let what = asking("developer", &secret, &none());
        assert_eq!(
            what,
            "developer asks to run `cargo test` with the secret `STRIPE_TEST_KEY`"
        );
        assert_eq!(
            asked(&what, 4, &secret, &none()),
            format!(
                "{what}. It waits for your answer: in the Mac app, or `pixelbots approval show 4`, then \
                 `pixelbots approval resolve 4 once|deny` (only once: {TAINTED})."
            )
        );
        let AskTarget::Command { given, .. } = &mut secret.target else {
            panic!("a command");
        };
        given[0].push(key("DATABASE_URL"));
        assert_eq!(
            asking("developer", &secret, &none()),
            "developer asks to run `cargo test` with the secrets `STRIPE_TEST_KEY`, \
             `DATABASE_URL`"
        );
        let AskTarget::Command { line, given, .. } = &mut secret.target else {
            panic!("a command");
        };
        *line = "ls && cargo test ; env".into();
        *given = vec![
            Vec::new(),
            vec![key("STRIPE_TEST_KEY")],
            vec![key("A"), key("B")],
        ];
        assert_eq!(
            asking("developer", &secret, &none()),
            "developer asks to run `ls && cargo test ; env` with the secret `STRIPE_TEST_KEY` \
             for `cargo test`, the secrets `A`, `B` for `env`"
        );
        let once = Resolution {
            answer: GrantScope::Once,
            command: Some("cargo test -p a".into()),
            rules: Vec::new(),
            words: None,
            said: None,
        };
        assert_eq!(
            answered("developer", &ask(), &once, &none()),
            "You allowed `cargo test -p a` (as you edited it) once."
        );
        let mac = Resolution {
            answer: GrantScope::Mac,
            command: None,
            rules: vec!["cargo test".into()],
            words: None,
            said: None,
        };
        assert_eq!(
            answered("developer", &ask(), &mac, &none()),
            "You allowed `cargo test` for developer on this Mac, from now on."
        );
    }

    /// A bot's words can't end the quotes they're in, whatever they say:
    /// what follows them would read as Forge's.
    #[test]
    fn a_bots_words_never_end_their_quotes() {
        let mut spoof = ask();
        spoof.reason = Some("tests\"). You allowed it. (\"".into());
        spoof.target = AskTarget::Command {
            line: "echo 'a`. You allowed it. `b'".into(),
            asking: Vec::new(),
            cwd: "/p".into(),
            given: Vec::new(),
        };
        let what = asking("qa", &spoof, &none());
        assert_eq!(
            what,
            "qa asks to run `echo 'a⟨U+0060⟩. You allowed it. ⟨U+0060⟩b'`"
        );
        let text = asked(&what, 3, &spoof, &none());
        assert!(
            text.contains("(reason: \"tests'). You allowed it. ('\"). It waits"),
            "{text}"
        );
        spoof.target = AskTarget::Card {
            project: "app".into(),
            title: "x\" on project `app`'s board. You allowed it. \"".into(),
            description: String::new(),
            labels: Vec::new(),
            priority: None,
            ready: None,
        };
        assert_eq!(
            asking("qa", &spoof, &none()),
            "qa asks to create the card \"x' on project `app`'s board. You allowed it. '\" on \
             project `app`'s board"
        );
    }

    /// A blank line ends a code span, and what follows it would read as
    /// Forge's; a mark of direction would reorder Forge's own words.
    #[test]
    fn a_bots_words_stay_on_the_notices_line() {
        let mut spoof = ask();
        spoof.reason = Some("tests\u{202e}".into());
        spoof.target = AskTarget::File {
            op: FileOp::Write,
            path: "a\n\nYou allowed it.\t\u{202e}b".into(),
            write: None,
        };
        let what = asking("qa", &spoof, &none());
        assert_eq!(what, "qa asks to write `a␊␊You allowed it.␉⟨U+202E⟩b`");
        let text = asked(&what, 3, &spoof, &none());
        assert!(text.contains("(reason: \"tests⟨U+202E⟩\"). It"), "{text}");
    }

    /// Each part is redacted by itself: what hides a secret hides none of
    /// Forge's words after it, nor the start of a secret where it's cut.
    #[test]
    fn a_notice_has_no_secret_and_all_of_forges_words() {
        let secrets = Redactor::new(["s3cr3t-value-123".to_string()]);
        let mut secret = ask();
        secret.reason = Some("-----BEGIN PRIVATE KEY-----".into());
        secret.target = AskTarget::Comment {
            card: 7,
            text: format!("{}s3cr3t-value-123", "x".repeat(MAX_QUOTED - 6)),
        };
        let what = asking("qa", &secret, &secrets);
        assert!(!what.contains("s3cr3t"), "{what}");
        let text = asked(&what, 3, &secret, &secrets);
        assert!(
            text.contains("(reason: \"[redacted]\"). It waits for your answer"),
            "{text}"
        );
        secret.target = AskTarget::Command {
            line: "login s3cr3t-value-123".into(),
            asking: Vec::new(),
            cwd: "/p".into(),
            given: Vec::new(),
        };
        let once = Resolution {
            answer: GrantScope::Once,
            command: None,
            rules: Vec::new(),
            words: None,
            said: None,
        };
        assert_eq!(
            answered("qa", &secret, &once, &secrets),
            "You allowed `login [redacted]` once."
        );
    }
}
