//! What's slow holds up itself alone (docs/spec-relay.md §5.2).

use super::*;
use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::OpenOptionsExt as _;
use std::path::PathBuf;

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
