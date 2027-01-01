//! `forge phone …`: pair a phone with this Mac, list those that are, remove
//! one, and say what they may answer (docs/spec-relay.md §5.9).

mod paired;
mod qr;

use crate::out::size;
use clap::{Subcommand, ValueEnum};
use forge::Client;
use forge::columns::wide;
use forge::pairing::{Person, pair};
use forge::text::clean;
use forge_proto::PhonePairAsks;
use nix::sys::termios::{FlushArg, tcflush};
use std::io::{self, BufRead, IsTerminal, Write};

#[derive(Subcommand)]
pub enum PhoneCommand {
    /// Pair a phone: scan the code with the Pixelbots app, and compare the
    /// digits it shows with the ones here. When the output isn't a
    /// terminal, only the code is printed there.
    Pair {
        /// The address of your Pixelbots Relay; the one your paired phones use
        /// if you leave it out.
        #[arg(long)]
        relay: Option<String>,
    },
    /// The phones paired with this Mac, and its connection to their relay.
    List,
    /// Remove a phone for good: it's shut out at once, also while the relay
    /// can't be reached.
    Remove {
        /// Its number in `pixelbots phone list`.
        number: u32,
    },
    /// Whether phones may answer permission, budget, run start and gate
    /// asks, each after Face ID. Mentions and questions they always may.
    Answers {
        #[arg(value_enum)]
        switch: Switch,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Switch {
    On,
    Off,
}

pub async fn phone(client: &Client, command: PhoneCommand) -> anyhow::Result<()> {
    match command {
        PhoneCommand::Pair { relay } => pair_one(client, relay).await,
        PhoneCommand::List => paired::list(client).await,
        PhoneCommand::Remove { number } => paired::remove(client, number).await,
        PhoneCommand::Answers { switch } => paired::answers(client, switch).await,
    }
}

async fn pair_one(client: &Client, relay: Option<String>) -> anyhow::Result<()> {
    let mut you = You {
        reads: io::stdin().is_terminal(),
        sees: io::stdout().is_terminal(),
    };
    let number = pair(client, relay, &mut you).await?;
    you.say(&outcome(number));
    Ok(())
}

/// Whoever ran the command.
struct You {
    /// Input is a terminal.
    reads: bool,
    /// Output is one.
    sees: bool,
}

impl You {
    /// Say `text` beside the code, which has the output for itself when
    /// that isn't a terminal.
    fn say(&self, text: &str) {
        if self.sees {
            println!("{text}");
        } else {
            eprintln!("{text}");
        }
    }

    /// Ask `question`, and read a line that was typed after it: a `y` that
    /// was there before says nothing about these digits.
    fn ask(&self, question: &str) -> io::Result<String> {
        if self.reads {
            tcflush(io::stdin(), FlushArg::TCIFLUSH)?;
        }
        if self.sees {
            print!("{question} ");
            io::stdout().flush()?;
        } else {
            eprint!("{question} ");
        }
        line(&mut io::stdin().lock())
    }
}

impl Person for You {
    fn pass(&mut self, relay: &str, why: &str) -> io::Result<String> {
        eprintln!("{}", clean(why));
        if self.reads {
            rpassword::prompt_password(format!("Pass of {}: ", clean(relay)))
        } else {
            line(&mut io::stdin().lock())
        }
    }

    fn show(&mut self, code: &str) {
        let size = self.sees.then(|| size().unwrap_or_default());
        print!("{}", page(code, size));
        self.say("Waiting for a phone…");
    }

    fn is_theirs(&mut self, asks: &PhonePairAsks) -> io::Result<bool> {
        Ok(super::yes_answer(&self.ask(&question(asks))?))
    }
}

/// One line of `input`, which leaves the next ones there.
fn line(input: &mut impl BufRead) -> io::Result<String> {
    let mut line = String::new();
    input.read_line(&mut line)?;
    Ok(line.trim().to_string())
}

/// What stands above a code that can be scanned.
const SCAN: &str = "Scan this with the Pixelbots app, or paste the line below. Good for 2 minutes.";

/// The code for a phone, in a terminal of `size` columns and rows (0 if it
/// doesn't say); `None`: the output isn't one, and gets the code's line
/// alone.
///
/// The QR code is there only if all of the page fits, with the wait under
/// it: one whose top is out of view can't be scanned.
fn page(code: &str, size: Option<(u16, u16)>) -> String {
    let code = clean(code);
    let Some((columns, rows)) = size else {
        return format!("{code}\n");
    };
    let (columns, rows) = (usize::from(columns), usize::from(rows));
    let mut hint = String::new();
    if columns > 0
        && rows > 0
        && let Some(qr) = qr::draw(&code)
    {
        let wide_enough = columns.max(qr.columns);
        let high_enough = rows_needed(&code, &qr, wide_enough);
        if columns >= wide_enough && rows >= high_enough {
            return format!("{SCAN}\n\n{}\n\n{code}\n\n", qr.rows.join("\n"));
        }
        hint = format!(
            "For a QR code, run it again in a window of {wide_enough}×{high_enough} or more.\n\n"
        );
    }
    format!("Paste this in the Pixelbots app. Good for 2 minutes.\n\n{code}\n\n{hint}")
}

/// How many rows the page with `qr` takes in a terminal so many `columns`
/// wide, which breaks a line that's longer.
fn rows_needed(code: &str, qr: &qr::Drawn, columns: usize) -> usize {
    let wrapped = |line: &str| wide(line).div_ceil(columns);
    // Three blank rows, the wait, and the row the cursor is in then.
    wrapped(SCAN) + qr.rows.len() + wrapped(code) + 5
}

/// Its name is the phone's own words. The digits stand in two groups, as on
/// the phone.
fn question(asks: &PhonePairAsks) -> String {
    let digits = clean(&asks.digits);
    let (first, last) = digits.split_at_checked(3).unwrap_or((&digits, ""));
    format!(
        "{} asks to be paired. Does it show {first} {last}? [y/N]",
        clean(&asks.name)
    )
}

fn outcome(number: Option<u32>) -> String {
    match number {
        Some(number) => format!("Paired as phone {number}."),
        None => "Refused: no phone was paired.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::fake_forged::{ok, start};
    use forge::pairing::PairError;
    use forge_proto::{PhonePassNeeded, Request, Response, RpcError, code, encode, method};
    use serde_json::{Value, json};

    const CODE: &str = "FORGE1:AEBAGBAFAYDQQCIKBMGA2DQPCAIREEYUCULBOGA";

    /// Someone whose answers a test has, and what they were asked.
    struct Scripted {
        answer: Result<bool, io::ErrorKind>,
        heard: Vec<String>,
    }

    impl Scripted {
        fn who_says(answer: Result<bool, io::ErrorKind>) -> Self {
            Self {
                answer,
                heard: Vec::new(),
            }
        }
    }

    impl Person for Scripted {
        fn pass(&mut self, relay: &str, why: &str) -> io::Result<String> {
            self.heard.push(format!("{relay}: {why}"));
            Ok("a pass".into())
        }

        fn show(&mut self, code: &str) {
            self.heard.push(code.into());
        }

        fn is_theirs(&mut self, asks: &PhonePairAsks) -> io::Result<bool> {
            self.heard.push(question(asks));
            self.answer.map_err(io::Error::from)
        }
    }

    fn refused(call: &Request, why: RpcError) -> String {
        encode(&Response::err(Some(call.id), why))
    }

    fn needs_pass(call: &Request) -> String {
        let needed = PhonePassNeeded {
            needs_pass_for: "relay.example".into(),
        };
        let why = RpcError::new(code::CONFLICT, "no pass");
        refused(call, why.with_data(needed))
    }

    /// A the background service with a phone that asks; it needs a pass, and has none kept.
    fn answers(call: &Request) -> String {
        match call.method.as_str() {
            method::PHONE_PAIR_START if call.params["pass"].is_null() => needs_pass(call),
            method::PHONE_PAIR_START => ok(
                call,
                json!({ "pairing": "1d", "code": CODE, "expires_ms": 1 }),
            ),
            method::PHONE_PAIR_WAIT => ok(call, json!({ "name": "iPhone 15", "digits": "483921" })),
            _ => {
                let number = (call.params["yes"] == true).then_some(1);
                ok(call, json!({ "number": number }))
            }
        }
    }

    /// The calls after hello, each with its params.
    async fn calls(forged: crate::cmd::fake_forged::FakeForged) -> Vec<(String, Value)> {
        let calls = forged.calls().await.into_iter().skip(1);
        calls.map(|call| (call.method, call.params)).collect()
    }

    #[tokio::test]
    async fn a_pass_is_asked_for_and_the_digits_are_shown_before_your_yes() {
        let (client, forged) = start(answers).await;
        let mut you = Scripted::who_says(Ok(true));
        let paired = pair(&client, None, &mut you).await.expect("paired");
        assert_eq!(paired, Some(1));
        assert_eq!(
            you.heard,
            [
                "relay.example: no pass",
                CODE,
                "iPhone 15 asks to be paired. Does it show 483 921? [y/N]"
            ]
        );
        drop(client);
        let start = method::PHONE_PAIR_START;
        let expected = [
            (start, json!({})),
            (start, json!({ "relay": "relay.example", "pass": "a pass" })),
            (method::PHONE_PAIR_WAIT, json!({ "pairing": "1d" })),
            (
                method::PHONE_PAIR_CONFIRM,
                json!({ "pairing": "1d", "yes": true }),
            ),
        ];
        assert_eq!(
            calls(forged).await,
            expected.map(|(method, params)| (method.to_string(), params))
        );
    }

    /// Also when the question can't be asked: the phone isn't left waiting.
    #[tokio::test]
    async fn anything_but_a_yes_refuses_the_phone() {
        for answer in [Ok(false), Err(io::ErrorKind::BrokenPipe)] {
            let (client, forged) = start(answers).await;
            let mut you = Scripted::who_says(answer);
            let paired = pair(&client, None, &mut you).await;
            match answer {
                Ok(_) => assert!(matches!(paired, Ok(None)), "{paired:?}"),
                Err(_) => assert!(matches!(paired, Err(PairError::Person(_))), "{paired:?}"),
            }
            drop(client);
            let last = calls(forged).await.pop().expect("a call");
            assert_eq!(last.0, method::PHONE_PAIR_CONFIRM);
            assert_eq!(last.1["yes"], false, "{answer:?}");
        }
    }

    /// Without a relay the background service says so, and nobody is asked for anything.
    #[tokio::test]
    async fn forgeds_refusal_is_said_and_ends_it() {
        let no_relay = "no relay yet; name one with pixelbots phone pair --relay <address>";
        let refuses = move |call: &Request| refused(call, RpcError::new(code::CONFLICT, no_relay));
        let (client, forged) = start(refuses).await;
        let mut you = Scripted::who_says(Ok(true));
        let why = pair(&client, None, &mut you).await.expect_err("refused");
        assert_eq!(why.to_string(), no_relay);
        assert_eq!(you.heard, [""; 0]);
        drop(client);
        assert_eq!(calls(forged).await.len(), 1);
    }

    #[tokio::test]
    async fn a_pass_is_asked_for_once() {
        let (client, forged) = start(needs_pass).await;
        let mut you = Scripted::who_says(Ok(true));
        let why = pair(&client, None, &mut you).await.expect_err("refused");
        assert_eq!(why.to_string(), "no pass");
        assert_eq!(you.heard, ["relay.example: no pass"]);
        drop(client);
        assert_eq!(calls(forged).await.len(), 2);
    }

    #[test]
    fn whats_printed_fits_where_it_goes() {
        assert_eq!(page(CODE, None), format!("{CODE}\n"));
        let small = page(CODE, Some((20, 10)));
        assert!(
            small.starts_with("Paste this in the Pixelbots app."),
            "{small}"
        );
        assert!(
            small.contains(&format!("\n\n{CODE}\n\nFor a QR")),
            "{small}"
        );
        let large = page(CODE, Some((80, 50)));
        assert!(large.starts_with(
            "Scan this with the Pixelbots app, or paste the line below. Good for 2 minutes.\n\n"
        ));
        assert!(large.ends_with(&format!("\n\n{CODE}\n\n")), "{large}");
        assert!(large.contains('▀'), "{large}");
    }

    /// A pairing code whose relay's address has `length` characters.
    fn code_for(length: usize) -> String {
        let bytes = 65 + length;
        format!("FORGE1:{}", "A".repeat((bytes * 8).div_ceil(5)))
    }

    fn has_qr(page: &str) -> bool {
        page.contains('▀')
    }

    /// Both sides of each limit, for an address as they usually are and for
    /// the longest there is.
    #[test]
    fn a_qr_code_is_drawn_only_where_the_whole_page_fits() {
        let limits = [
            (40, 80, 32),
            (40, 120, 31),
            (40, 45, 34),
            (100, 80, 37),
            (100, 53, 40),
        ];
        for (address, columns, rows) in limits {
            let code = code_for(address);
            let at = format!("{address}: {columns}×{rows}");
            let fits = page(&code, Some((columns, rows)));
            assert!(has_qr(&fits), "{at}");
            // With `Waiting for a phone…` and the cursor's row.
            let wrapped = fits.lines().map(|line| {
                let line = line.replace("\u{1b}[38;5;16;48;5;231m", "");
                let line = line.replace("\u{1b}[0m", "");
                line.chars().count().div_ceil(columns.into()).max(1)
            });
            assert_eq!(wrapped.sum::<usize>() + 2, usize::from(rows), "{at}");
            assert!(!has_qr(&page(&code, Some((columns, rows - 1)))), "{at}");
        }
        for (address, columns) in [(40, 45), (100, 53)] {
            let code = code_for(address);
            assert!(has_qr(&page(&code, Some((columns, 200)))));
            assert!(!has_qr(&page(&code, Some((columns - 1, 200)))));
        }
    }

    #[test]
    fn a_smaller_window_is_told_the_size_that_draws_the_qr_code() {
        let code = code_for(40);
        let hints = [
            ((80, 24), (80, 32)),
            ((80, 31), (80, 32)),
            ((120, 30), (120, 31)),
            ((60, 20), (60, 33)),
            ((30, 50), (45, 34)),
        ];
        for (size, (columns, rows)) in hints {
            let small = page(&code, Some(size));
            assert_eq!(
                small,
                format!(
                    "Paste this in the Pixelbots app. Good for 2 minutes.\n\n{code}\n\n\
                     For a QR code, run it again in a window of {columns}×{rows} or more.\n\n"
                )
            );
            assert!(has_qr(&page(&code, Some((columns, rows)))), "{size:?}");
        }
    }

    /// Prints the page as terminals of these sizes get it.
    #[test]
    fn the_pairing_page_as_drawn() {
        let sizes = [
            ((80, 24), false),
            ((80, 32), true),
            ((120, 30), false),
            ((120, 31), true),
            ((60, 20), false),
            ((0, 0), false),
        ];
        for (size, is_scanned) in sizes {
            let page = page(&code_for(40), Some(size));
            println!("\n== {}×{}\n{page}Waiting for a phone…", size.0, size.1);
            assert_eq!(has_qr(&page), is_scanned, "{size:?}");
        }
    }

    /// No size can be named then that would help.
    #[test]
    fn a_terminal_that_doesnt_say_its_size_gets_the_text_alone() {
        for size in [(0, 0), (80, 0), (0, 24)] {
            assert_eq!(
                page(CODE, Some(size)),
                format!("Paste this in the Pixelbots app. Good for 2 minutes.\n\n{CODE}\n\n")
            );
        }
    }

    /// What a phone calls itself is its own to say.
    #[test]
    fn a_phones_name_is_asked_about_without_escapes() {
        let asks = PhonePairAsks {
            name: "iPh\u{1b}[2Jone".into(),
            digits: "483921".into(),
        };
        assert_eq!(
            question(&asks),
            "iPhone asks to be paired. Does it show 483 921? [y/N]"
        );
    }

    /// The pass and the `y` come one after the other from a pipe, and an
    /// input that ended is no yes.
    #[test]
    fn a_line_is_read_at_a_time() {
        let mut input = io::Cursor::new("a pass\ny\n");
        assert_eq!(line(&mut input).expect("read"), "a pass");
        assert!(super::super::yes_answer(&line(&mut input).expect("read")));
        assert!(!super::super::yes_answer(&line(&mut input).expect("read")));
    }
}
