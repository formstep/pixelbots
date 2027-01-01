//! No program forged starts gets a connection or a pipe that isn't its own
//! (ADR 34). In a binary of its own: other tests' sockets, made as they
//! like, would be seen by the programs started here.
//! macOS's observed `com.apple.netsrc` descriptor is system source-address-selection machinery; closing it belongs to #306, not these tests.

#[path = "descriptors/start.rs"]
mod start;

use forge_core::descriptors::{polled, unshared};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use tokio::net::UnixListener;
use tokio::process::Command;

/// Says which of its open descriptors, beside stdin, stdout and stderr, are
/// sockets or pipes. Listing `/dev/fd` opens one more, a folder.
const LOOKS: &str = r#"for f in /dev/fd/*; do
  case "${f#/dev/fd/}" in 0|1|2) continue ;; esac
  [ -S "$f" ] && echo "$f is a socket"
  [ -p "$f" ] && echo "$f is a pipe"
done
exit 0"#;

fn observer() -> std::process::Command {
    use std::os::unix::process::CommandExt;
    let mut command = std::process::Command::new("/bin/sh");
    command
        .args(["-c", LOOKS])
        .env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    command
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .expect("the test runtime")
}

/// With one side outside the lock, 7 to 16 of these got an accepted
/// connection, and over a hundred a pipe (2026-12-20, on an M-series Mac):
/// a test that leaves the lock out fails all but always.
const PROGRAMS: usize = 800;

/// How long programs are started for `making` to make enough, on a Mac that's
/// busy with something else.
const MOST: Duration = Duration::from_secs(120);

/// Programs started at once.
const AT_ONCE: usize = 8;

/// Where [`a_client_connects_until_stopped`] connects to; without it, that
/// test does nothing.
const CONNECT_TO: &str = "FORGE_TEST_CONNECT_TO";

/// What [`PROGRAMS`] programs started while `making` runs say they were
/// given, and how many times `making` made something. More programs are
/// started until it made more than `enough`, or [`MOST`] is up.
async fn seen_while(
    given: &[String],
    enough: usize,
    making: impl FnOnce(Arc<AtomicBool>, Arc<AtomicUsize>),
) -> (Vec<String>, usize) {
    let (done, made) = (
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicUsize::new(0)),
    );
    making(Arc::clone(&done), Arc::clone(&made));
    let mut got = Vec::new();
    let (mut programs, end) = (0, Instant::now() + MOST);
    while programs < PROGRAMS || (made.load(Relaxed) <= enough && Instant::now() < end) {
        programs += AT_ONCE;
        let started: Vec<_> = (0..AT_ONCE)
            .map(|_| {
                let mut looks = Command::from(observer());
                unshared(|| looks.spawn()).expect("sh starts")
            })
            .collect();
        for program in started {
            let out = program.wait_with_output().await.expect("it ends");
            assert!(out.status.success(), "{out:?}");
            got.extend(start::newly_given(given, &out.stdout));
        }
    }
    done.store(true, Relaxed);
    (got, made.load(Relaxed))
}

/// Connections, as fast as they go, from a program of its own as the `forge`
/// client is: what forged does when it accepts.
#[test]
fn a_program_gets_no_connection_of_anyone_elses() {
    let (_alone, given) = start::before_forged();
    runtime().block_on(async {
        let dir = tempfile::tempdir().expect("a folder");
        let path = dir.path().join("s");
        let listener = unshared(|| UnixListener::bind(&path)).expect("a listener");
        let mut tasks = None;
        let enough = PROGRAMS * 5;
        let (got, made) = seen_while(given, enough, |done, made| {
            let accepting = tokio::spawn(async move {
                while polled(|cx| listener.poll_accept(cx)).await.is_ok() {
                    made.fetch_add(1, Relaxed);
                }
            });
            let mut connecting = Command::new(std::env::current_exe().expect("this test"));
            connecting
                .args(["--exact", "a_client_connects_until_stopped", "--ignored"])
                .env(CONNECT_TO, &path)
                .stdout(Stdio::null())
                .kill_on_drop(true);
            let connecting = unshared(|| connecting.spawn()).expect("the client starts");
            drop(done);
            tasks = Some((accepting, connecting));
        })
        .await;
        let (accepting, connecting) = tasks.expect("started");
        drop(connecting);
        accepting.abort();
        assert!(made > enough, "{made} connections are too few to show it");
        assert!(
            got.is_empty(),
            "programs were given {got:?}; inherited {given:?}"
        );
    });
}

/// Not a test: the client of [`a_program_gets_no_connection_of_anyone_elses`],
/// which starts it as a program. One connection at a time, until it's
/// stopped or twice [`MOST`] is up, should nothing stop it.
#[test]
#[ignore = "a program another test starts"]
fn a_client_connects_until_stopped() {
    let Some(path) = std::env::var_os(CONNECT_TO) else {
        return;
    };
    let end = Instant::now() + MOST * 2;
    while Instant::now() < end {
        let Ok(mut stream) = std::os::unix::net::UnixStream::connect(&path) else {
            return;
        };
        // Until the other end is closed.
        let _ = std::io::Read::read(&mut stream, &mut [0]);
    }
}

/// Pipes, as the command runner makes them, as fast as they go.
#[test]
fn a_program_gets_no_pipe_of_anyone_elses() {
    let (_alone, given) = start::before_forged();
    runtime().block_on(async {
        let mut piping = None;
        let enough = PROGRAMS * 10;
        let (got, made) = seen_while(given, enough, |done, made| {
            piping = Some(tokio::task::spawn_blocking(move || {
                while !done.load(Relaxed) {
                    drop(unshared(std::io::pipe).expect("a pipe"));
                    made.fetch_add(1, Relaxed);
                    // Not all the time: the programs need the lock too.
                    std::thread::yield_now();
                }
            }));
        })
        .await;
        piping.expect("started").await.expect("piping");
        assert!(made > enough, "{made} pipes are too few to show it");
        assert!(
            got.is_empty(),
            "programs were given {got:?}; inherited {given:?}"
        );
    });
}

/// One small shell, with the same observer and comparison as the stress tests.
fn seen_once() -> Vec<u8> {
    let child = unshared(|| observer().spawn()).expect("sh starts");
    let out = child.wait_with_output().expect("sh ends");
    assert!(out.status.success(), "{out:?}");
    out.stdout
}

/// Deliberately pass a real descriptor on; its owner stays alive for the child.
fn pass_on(fd: &impl std::os::fd::AsFd, kind: &str) -> String {
    use nix::fcntl::{FcntlArg, FdFlag, fcntl};
    use std::os::fd::AsRawFd;
    fcntl(fd, FcntlArg::F_SETFD(FdFlag::empty())).expect("inherit the descriptor");
    format!("/dev/fd/{} is a {kind}", fd.as_fd().as_raw_fd())
}

#[test]
fn a_startup_socket_and_pipe_are_not_blamed_on_forged() {
    let (_alone, _given) = start::before_forged();
    let (socket, _peer) = std::os::unix::net::UnixStream::pair().expect("a socket pair");
    let (pipe, _writer) = std::io::pipe().expect("a pipe");
    let expected = [pass_on(&socket, "socket"), pass_on(&pipe, "pipe")].join("\n");
    let mut command = std::process::Command::new(std::env::current_exe().expect("this test"));
    command
        .args(["--exact", "a_test_with_inherited_descriptors", "--ignored"])
        .env("FORGE_TEST_GIVEN", expected)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = unshared(|| command.spawn()).expect("the test starts");
    let out = child.wait_with_output().expect("the test ends");
    assert!(
        out.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Not another stress run: capture startup descriptors, then start one shell.
#[test]
#[ignore = "a program another test starts"]
fn a_test_with_inherited_descriptors() {
    let (_alone, given) = start::before_forged();
    let expected = std::env::var("FORGE_TEST_GIVEN").expect("the parent's descriptors");
    assert_eq!(expected.lines().count(), 2);
    assert!(
        start::newly_given(given, expected.as_bytes()).is_empty(),
        "both descriptors really arrived"
    );
    let observed = seen_once();
    let text = String::from_utf8_lossy(&observed);
    assert!(
        expected
            .lines()
            .all(|fd| text.lines().any(|line| line == fd)),
        "the shell really received both descriptors: {text}"
    );
    assert!(
        start::newly_given(given, &observed).is_empty(),
        "startup descriptors aren't forged's"
    );
}

#[test]
fn a_socket_opened_after_start_is_still_refused() {
    let (_alone, given) = start::before_forged();
    let (socket, _peer) = std::os::unix::net::UnixStream::pair().expect("a socket pair");
    let leaked = pass_on(&socket, "socket");
    assert_eq!(
        start::newly_given(given, &seen_once()),
        [leaked],
        "the passed-on socket is refused"
    );
}

#[test]
fn a_pipe_opened_after_start_is_still_refused() {
    let (_alone, given) = start::before_forged();
    let (pipe, _writer) = std::io::pipe().expect("a pipe");
    let leaked = pass_on(&pipe, "pipe");
    assert_eq!(
        start::newly_given(given, &seen_once()),
        [leaked],
        "the passed-on pipe is refused"
    );
}

/// Calls that make a descriptor or start a program.
const CALLS: &[&str] = &[
    ".spawn()",
    ".output()",
    ".status()",
    ".accept()",
    "poll_accept(",
    "io::pipe",
    "unistd::pipe",
    "::bind(",
    "Stream::connect(",
    "TcpSocket::new",
];

/// What's started or made elsewhere, and why that's fine: the end of its
/// path, and the call with what comes before it.
const ELSEWHERE: &[(&str, &str)] = &[
    // HTTP answers' statuses.
    ("github/answer.rs", "response.status()"),
    ("forge-mcp/src/here.rs", "answer.status()"),
    // forged's own, which takes the lock.
    ("forged/src/lib.rs", "server::bind("),
    // `forged mcp` is a process of its own, which starts no program.
    ("src/bridge.rs", "UnixStream::connect("),
];

/// Programs of their own, for tests: they aren't forged.
const NOT_FORGED: &[&str] = &["forge-mcp/src/fake", "src/bin/forge-fake-"];

/// The source of both crates that start programs, without tests and
/// comments, and with every run of white space as one space. `Stdio::piped`
/// is left out: those pipes are made as the program starts.
fn sources() -> Vec<(String, String)> {
    fn files(dir: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("a source folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                files(&path, found);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for name in ["forged", "forge-mcp"] {
        files(&crates.join(name).join("src"), &mut found);
    }
    let read = |path: PathBuf| {
        let name = path.display().to_string();
        let text = std::fs::read_to_string(&path).expect("a source file");
        let text = text.split("\nmod tests {").next().unwrap_or_default();
        let code = text.lines().filter(|l| !l.trim_start().starts_with("//"));
        let words: Vec<&str> = code.flat_map(str::split_whitespace).collect();
        (name, words.join(" ").replace("Stdio::piped", ""))
    };
    let forged =
        |name: &str| !name.ends_with("tests.rs") && !NOT_FORGED.iter().any(|n| name.contains(n));
    found
        .into_iter()
        .map(read)
        .filter(|(name, _)| forged(name))
        .collect()
}

/// Whether what ends at `before`'s end is inside a call of `unshared` or
/// `polled`.
fn under_the_lock(before: &str) -> bool {
    ["unshared(", "polled("].iter().any(|lock| {
        before.rfind(lock).is_some_and(|at| {
            let mut open = 1;
            before[at + lock.len()..].chars().all(|c| {
                open += i32::from(c == '(') - i32::from(c == ')');
                open > 0
            })
        })
    })
}

#[test]
fn forged_starts_programs_and_makes_connections_under_the_lock_alone() {
    let (_alone, _given) = start::before_forged();
    let sources = sources();
    let mut outside = Vec::new();
    let (mut inside, mut excused) = (0, 0);
    for (name, code) in &sources {
        for call in CALLS {
            for (at, _) in code.match_indices(call) {
                let end = at + call.len();
                if under_the_lock(&code[..at]) {
                    inside += 1;
                } else if ELSEWHERE
                    .iter()
                    .any(|(file, text)| name.ends_with(file) && code[..end].ends_with(text))
                {
                    excused += 1;
                } else {
                    outside.push(format!(
                        "{name}: {}",
                        code[..end]
                            .chars()
                            .rev()
                            .take(60)
                            .collect::<Vec<_>>()
                            .into_iter()
                            .rev()
                            .collect::<String>()
                    ));
                }
            }
        }
    }
    assert!(
        outside.is_empty(),
        "outside `forge_core::descriptors`: {outside:#?}"
    );
    let another = sources
        .iter()
        .find(|(_, code)| code.contains("fn unshared"));
    assert!(
        another.is_none(),
        "a second lock: {:?}",
        another.map(|(name, _)| name)
    );
    assert_eq!(excused, ELSEWHERE.len(), "each exception is used once");
    assert!(
        inside >= 12,
        "only {inside} found: does the search still work?"
    );
}
