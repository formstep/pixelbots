//! What's slow holds up itself alone (docs/spec-relay.md §5.2).

use super::*;
use crate::phone::reads::Reading;
use crate::phone::writes::Write;
use forge_proto::Request;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::PathBuf;
use std::sync::OnceLock;
use tokio::sync::mpsc::UnboundedSender;

/// A secret that whoever reads it waits for, as for one the Keychain asks
/// you about.
struct Hangs {
    file: PathBuf,
    value: String,
}

impl Hangs {
    /// Have the secret of `account` hang in the store of `mac`.
    fn on(mac: &Mac, account: &str) -> Self {
        let file = mac.home.path().join("secrets").join(account);
        let value = std::fs::read_to_string(&file).unwrap();
        std::fs::remove_file(&file).unwrap();
        nix::unistd::mkfifo(&file, nix::sys::stat::Mode::S_IRWXU).unwrap();
        Self { file, value }
    }

    /// Wait until it's being read: that waits until what this gives is let
    /// go of, by [`Self::comes`].
    async fn is_read(&self) -> File {
        // Without a reader, a pipe can't be opened like that.
        let flags = nix::fcntl::OFlag::O_NONBLOCK.bits();
        let mut open = OpenOptions::new();
        open.write(true).custom_flags(flags);
        soon(async || open.open(&self.file).ok()).await
    }

    fn comes(self, mut to: File) {
        // It's a file again before anybody else can read it.
        std::fs::remove_file(&self.file).unwrap();
        std::fs::write(&self.file, &self.value).unwrap();
        to.write_all(self.value.as_bytes()).unwrap();
    }
}

/// Looks up a secret for a phone's `run.list`, as a call may, and answers any
/// other read at once.
#[derive(Default)]
struct LooksUp(OnceLock<Store>);

impl Reads for LooksUp {
    fn write(&self, _: u32, _: Write) -> Reading {
        unreachable!("no phone writes here")
    }

    fn answer(&self, _: u32, req: Request) -> Reading {
        let store = self.0.get().expect("the test set it").clone();
        Box::pin(async move {
            if req.method != method::RUN_LIST {
                return Ok(json!("at once").into());
            }
            let look = move || store.get("acme/A_TOKEN").unwrap();
            Ok(json!(tokio::task::spawn_blocking(look).await.unwrap()).into())
        })
    }
}

#[tokio::test]
async fn a_keychain_that_hangs_for_one_phone_holds_up_nobody_else() {
    let reads = Arc::new(LooksUp::default());
    let mac = Mac::reading(Arc::clone(&reads) as Arc<dyn Reads>, |_| {}).await;
    let store = mac.daemon.cfg.secrets.clone();
    store.set("acme/A_TOKEN", "a made-up value").unwrap();
    reads.0.set(store).unwrap();
    let (one, other) = (mac.paired_as(1).await, mac.paired_as(2).await);
    let secret = Hangs::on(&mac, "acme/A_TOKEN");
    let mut waits = one.connect().await.unwrap();
    let waits = tokio::spawn(async move { waits.call(method::RUN_LIST, json!({})).await });
    let hangs = secret.is_read().await;

    let mut other = timeout(SOON, other.connect()).await.unwrap().unwrap();
    let said = timeout(SOON, other.call(method::BOT_LIST, json!({}))).await;
    assert_eq!(said.unwrap().unwrap(), "at once");
    timeout(SOON, mac.paired_as(3))
        .await
        .expect("a third pairs");
    assert!(!waits.is_finished());

    secret.comes(hangs);
    assert_eq!(waits.await.unwrap().unwrap(), "a made-up value");
}

/// Never answers, and says when it's asked and when that's given up.
struct Never {
    asked: UnboundedSender<u32>,
    given_up: UnboundedSender<u32>,
}

struct GivenUp(UnboundedSender<u32>, u32);

impl Drop for GivenUp {
    fn drop(&mut self) {
        // The test may be over.
        let _ = self.0.send(self.1);
    }
}

impl Reads for Never {
    fn write(&self, _: u32, _: Write) -> Reading {
        unreachable!("no phone writes here")
    }

    fn answer(&self, number: u32, _: Request) -> Reading {
        let given_up = GivenUp(self.given_up.clone(), number);
        self.asked.send(number).unwrap();
        Box::pin(async move {
            let _until_dropped = given_up;
            std::future::pending().await
        })
    }
}

/// Two phones whose calls are being worked on.
struct Busy {
    mac: Mac,
    phones: [FakePhone; 2],
    calls: Vec<JoinHandle<Result<serde_json::Value, PhoneError>>>,
    given_up: UnboundedReceiver<u32>,
}

/// Who holds what answers reads while no channel is open: the test, the
/// link, and its connection.
const CONNECTED: usize = 3;
/// And once forged stopped.
const STOPPED: usize = 1;

impl Busy {
    async fn new() -> Self {
        let (to, mut asked) = unbounded_channel();
        let (gone, given_up) = unbounded_channel();
        let reads = Never {
            asked: to,
            given_up: gone,
        };
        let mac = Mac::reading(Arc::new(reads), |_| {}).await;
        let phones = [mac.paired_as(1).await, mac.paired_as(2).await];
        let mut busy = Self {
            mac,
            phones,
            calls: Vec::new(),
            given_up,
        };
        // Without the channels they were paired on.
        busy.mac.restart(Within::default()).await;
        for number in [1, 2] {
            let phone = &busy.phones[number - 1];
            let mut phone = soon(async || phone.connect().await.ok()).await;
            let call = async move { phone.call(method::RUN_LIST, json!({})).await };
            busy.calls.push(tokio::spawn(call));
            let its = timeout(SOON, asked.recv()).await.unwrap().unwrap();
            assert_eq!(usize::try_from(its), Ok(number));
        }
        busy.holds(CONNECTED + 2).await;
        busy
    }

    /// Wait until this many hold what answers reads. Each channel's task is
    /// one of them.
    async fn holds(&self, many: usize) {
        let reads = self.mac.reads.as_ref().expect("the test's own");
        let held = || Arc::strong_count(reads);
        soon(async || (held() == many).then_some(())).await;
    }

    /// Wait until the calls of these phones are given up, and `left` hold
    /// what answers reads.
    async fn gives_up(&mut self, numbers: &[u32], left: usize) {
        let mut gone = Vec::new();
        for _ in numbers {
            gone.push(timeout(SOON, self.given_up.recv()).await.unwrap().unwrap());
        }
        gone.sort_unstable();
        assert_eq!(gone, numbers);
        self.holds(left).await;
        self.given_up.try_recv().unwrap_err();
    }
}

#[tokio::test]
async fn a_task_ends_when_its_phone_leaves() {
    let mut busy = Busy::new().await;
    busy.calls[0].abort();
    busy.gives_up(&[1], CONNECTED + 1).await;
    assert!(!busy.calls[1].is_finished());
}

#[tokio::test]
async fn a_task_ends_when_its_phone_is_removed_and_nothing_is_answered() {
    let mut busy = Busy::new().await;
    let remove = |state: &mut State, now| state.removed_now(1, now);
    busy.mac.shared().with(remove).await;
    busy.gives_up(&[1], CONNECTED + 1).await;
    let said = timeout(SOON, &mut busy.calls[0]).await.unwrap().unwrap();
    let is_cut = matches!(said, Err(PhoneError::Link(LinkError::Closed(Why::Door))));
    assert!(is_cut, "{said:?}");
    assert!(!busy.calls[1].is_finished());
}

#[tokio::test]
async fn the_tasks_end_when_the_connection_is_lost_and_both_phones_come_back() {
    let mut busy = Busy::new().await;
    busy.mac.relay.cut();
    busy.gives_up(&[1, 2], CONNECTED).await;
    for (call, phone) in busy.calls.drain(..).zip(&busy.phones) {
        call.await.unwrap().unwrap_err();
        soon(async || phone.connect().await.ok()).await;
    }
}

#[tokio::test]
async fn the_tasks_end_when_forged_stops() {
    let mut busy = Busy::new().await;
    busy.mac.keeping.abort();
    let _ = (&mut busy.mac.keeping).await;
    busy.gives_up(&[1, 2], STOPPED).await;
}

#[tokio::test]
async fn a_keychain_that_hangs_for_a_pairing_holds_up_no_phone() {
    let mac = Mac::new().await;
    let phone = mac.paired().await;
    let key = Hangs::on(&mac, "phone/mac-key");
    let daemon = Arc::clone(&mac.daemon);
    let start = tokio::spawn(async move { daemon.phones.start(None, None).await });
    let hangs = key.is_read().await;

    let connected = timeout(SOON, phone.connect()).await;
    connected.expect("the phone waits for it").unwrap();
    let other = timeout(SOON, mac.daemon.phones.asks(&"0".repeat(32))).await;
    assert_eq!(why(other.expect("you wait for it")), OVER);
    assert!(!start.is_finished());

    key.comes(hangs);
    let started = Started::of(start.await.unwrap().unwrap());
    let asking = ask(&started.code, "iPad").await;
    mac.daemon.phones.asks(&started.id).await.unwrap();
    let yes = mac.yes(&started.id);
    asking.wait().await.unwrap().connect().await.unwrap();
    assert_eq!(came_of(yes).await, Ok(Some(2)));
}
