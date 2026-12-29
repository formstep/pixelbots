//! `forge phone pair` itself, without a terminal and in one: what goes to
//! its output, and what it reads (docs/spec-relay.md §5.9). The forged it
//! talks to is made up here and pairs nobody, in a home of the test's own.

use forge_proto::{
    PROTOCOL_VERSION, PhonePassNeeded, Request, Response, RpcError, code, encode, method,
};
use nix::pty::{Winsize, openpty};
use serde_json::json;
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::process::{Command, Stdio};
use std::thread;

const CODE: &str = "FORGE1:AEBAGBAFAYDQQCIKBMGA2DQPCAIREEYUCULBOGA";

fn answer(call: &Request) -> Response {
    let result = match call.method.as_str() {
        method::HELLO => json!({ "daemon_version": "test", "protocol": PROTOCOL_VERSION,
            "min_protocol": PROTOCOL_VERSION }),
        method::PHONE_PAIR_START if call.params["pass"].is_null() => {
            let needed = PhonePassNeeded {
                needs_pass_for: "relay.example".into(),
            };
            let why = RpcError::new(code::CONFLICT, "it needs a pass").with_data(needed);
            return Response::err(Some(call.id), why);
        }
        method::PHONE_PAIR_START => json!({ "pairing": "1d", "code": CODE, "expires_ms": 1 }),
        method::PHONE_PAIR_WAIT => json!({ "name": "iPhone 15", "digits": "483 921" }),
        method::PHONE_PAIR_CONFIRM if call.params["yes"] == true => json!({ "number": 1 }),
        method::PHONE_PAIR_CONFIRM => json!({ "number": null }),
        method => panic!("{method} isn't part of pairing"),
    };
    Response::ok(call.id, result)
}

/// Run it with `input`: its output, what it said beside that, and the pass
/// it sent.
fn pair_with(input: &str) -> (String, String, serde_json::Value) {
    let home = tempfile::tempdir().expect("a home");
    let listener = UnixListener::bind(home.path().join("forged.sock")).expect("a socket");
    let forged = thread::spawn(move || {
        let (stream, _) = listener.accept().expect("a client");
        let mut write = stream.try_clone().expect("its other half");
        let mut pass = json!(null);
        for line in BufReader::new(stream).lines() {
            let call: Request = serde_json::from_str(&line.expect("a line")).expect("a request");
            if call.method == method::PHONE_PAIR_START {
                pass = call.params["pass"].clone();
            }
            let answer = encode(&answer(&call));
            write.write_all(answer.as_bytes()).expect("written");
        }
        pass
    });
    let mut forge = Command::new(env!("CARGO_BIN_EXE_forge"))
        .args(["phone", "pair", "--relay", "relay.example"])
        .env("FORGE_HOME", home.path())
        .env("FORGE_NO_LAUNCHD", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("it starts");
    let mut typed = forge.stdin.take().expect("its input");
    typed.write_all(input.as_bytes()).expect("typed");
    drop(typed);
    let done = forge.wait_with_output().expect("it ends");
    let text = |bytes| String::from_utf8(bytes).expect("text");
    let said = text(done.stderr);
    assert!(done.status.success(), "{said}");
    (text(done.stdout), said, forged.join().expect("served"))
}

#[test]
fn without_a_terminal_the_output_is_the_code_alone() {
    let (output, said, pass) = pair_with("5ec2e7\ny\n");
    assert_eq!(output, format!("{CODE}\n"));
    assert_eq!(pass, "5ec2e7");
    assert!(!said.contains("5ec2e7"), "{said}");
    let question = "iPhone 15 asks to be paired. Does it show 483 921? [y/N] ";
    assert!(said.contains(question), "{said}");
    assert!(said.ends_with("Paired as phone 1.\n"), "{said}");
}

/// Read what a terminal shows until `end`, or until nobody writes there any
/// more.
fn shown_until(terminal: &mut File, end: &str) -> String {
    let mut shown = Vec::new();
    let mut some = [0; 1024];
    while !String::from_utf8_lossy(&shown).contains(end) {
        match terminal.read(&mut some) {
            // How a terminal nobody has open ends differs by system.
            Ok(0) | Err(_) => break,
            Ok(length) => shown.extend(&some[..length]),
        }
    }
    String::from_utf8_lossy(&shown).into_owned()
}

/// In a real terminal, as only there something can be typed ahead. The `y`
/// is there before a phone asks, so nobody compared its digits.
#[test]
fn a_y_typed_before_the_question_pairs_nobody() {
    let home = tempfile::tempdir().expect("a home");
    let listener = UnixListener::bind(home.path().join("forged.sock")).expect("a socket");
    let size = Winsize {
        ws_row: 24,
        ws_col: 80,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let ends = openpty(&size, None).expect("a terminal");
    let mut terminal = File::from(ends.master);
    let mut keyboard = terminal.try_clone().expect("its other half");
    let forged = thread::spawn(move || {
        let (stream, _) = listener.accept().expect("a client");
        let mut write = stream.try_clone().expect("its other half");
        let mut answers = Vec::new();
        for line in BufReader::new(stream).lines() {
            let call: Request = serde_json::from_str(&line.expect("a line")).expect("a request");
            let answer = match call.method.as_str() {
                // No pass: it's asked for at the terminal of whoever runs
                // the tests.
                method::PHONE_PAIR_START => Response::ok(
                    call.id,
                    json!({ "pairing": "1d", "code": CODE, "expires_ms": 1 }),
                ),
                method::PHONE_PAIR_WAIT => {
                    keyboard.write_all(b"y\n").expect("typed");
                    answer(&call)
                }
                _ => answer(&call),
            };
            if call.method == method::PHONE_PAIR_CONFIRM {
                answers.push(call.params["yes"].clone());
            }
            let answer = encode(&answer);
            write.write_all(answer.as_bytes()).expect("written");
        }
        answers
    });
    let its_end = || Stdio::from(ends.slave.try_clone().expect("its end"));
    let mut forge = Command::new(env!("CARGO_BIN_EXE_forge"))
        .args(["phone", "pair", "--relay", "relay.example"])
        .env("FORGE_HOME", home.path())
        .env("FORGE_NO_LAUNCHD", "1")
        .stdin(its_end())
        .stdout(its_end())
        .stderr(its_end())
        .spawn()
        .expect("it starts");
    drop(ends.slave);
    let shown = shown_until(&mut terminal, "[y/N] ");
    assert!(shown.contains("Does it show 483 921? [y/N] "), "{shown}");
    // It may be gone already, if it took the first `y`.
    let _ = terminal.write_all(b"\n");
    let shown = shown_until(&mut terminal, "paired.");
    forge.wait().expect("it ends");
    assert_eq!(forged.join().expect("served"), [json!(false)], "{shown}");
    assert!(shown.contains("Refused: no phone was paired."), "{shown}");
}

#[test]
fn an_input_without_a_y_refuses_the_phone() {
    for input in ["a pass\n", "a pass\n\ny\n", "a pass\nn\n"] {
        let (_, said, _) = pair_with(input);
        assert!(
            said.ends_with("Refused: no phone was paired.\n"),
            "{input:?}: {said}"
        );
    }
}
