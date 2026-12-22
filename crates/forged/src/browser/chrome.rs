//! Finding Chrome and starting a headless one for a run (spec §11): with a
//! profile of its own that nothing else uses, driven over a pipe, and with
//! every connection it makes going through the run's proxies.

use crate::platform::process;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

/// Where Chrome is installed on a Mac, most likely first.
const PLACES: &[&str] = &[
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
];

/// The Chrome to use: `given` if set, else the first one installed, in
/// `/Applications` or yours.
pub fn find(given: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    if let Some(given) = given {
        return given.is_file().then(|| given.to_path_buf());
    }
    let mine = home.map(|h| h.join("Applications/Google Chrome.app/Contents/MacOS/Google Chrome"));
    PLACES
        .iter()
        .map(PathBuf::from)
        .chain(mine)
        .find(|p| p.is_file())
}

/// A Chrome started for a run: its process, and the two ends of the pipe
/// it's driven through.
#[derive(Debug)]
pub struct Started {
    pub child: Child,
    pub to: ChildStdin,
    pub from: ChildStdout,
}

/// Start `chrome` headless with the profile `profile`, its own connections
/// all through the SOCKS5 proxy at `own_proxy` on loopback. The page opens
/// in a browser context of its own, with a proxy of its own.
///
/// Chrome reads commands from its descriptor 3 and writes to 4. Rust can't
/// give a child those without unsafe code, so `/bin/sh` moves this end's
/// stdin and stdout there and becomes Chrome (`exec`), keeping the process
/// group, which is Chrome's own.
pub fn start(chrome: &Path, profile: &Path, own_proxy: u16) -> std::io::Result<Started> {
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(r#"exec "$@" 3<&0 4>&1 0</dev/null 1>/dev/null"#)
        .arg("sh")
        .arg(chrome)
        .args(flags(profile, own_proxy))
        .arg("about:blank")
        .env_clear()
        .env("HOME", profile)
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .kill_on_drop(true);
    let mut child = process::spawn(&mut command)?;
    let (Some(to), Some(from)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(std::io::Error::other("Chrome's pipe wasn't made"));
    };
    Ok(Started { child, to, from })
}

/// What Chrome is started with: headless, driven over the pipe, its own
/// throwaway profile, never your Keychain, nothing of its own running in
/// the background, and every connection, this Mac's too, through a proxy,
/// which looks names up itself (Chrome's own resolver finds nothing).
fn flags(profile: &Path, own_proxy: u16) -> Vec<String> {
    let mut flags = vec![
        "--headless=new".to_string(),
        "--remote-debugging-pipe".into(),
        format!("--user-data-dir={}", profile.display()),
        "--use-mock-keychain".into(),
        "--password-store=basic".into(),
        format!("--proxy-server=socks5://127.0.0.1:{own_proxy}"),
        "--proxy-bypass-list=<-loopback>".into(),
        "--host-resolver-rules=MAP * ~NOTFOUND , EXCLUDE 127.0.0.1".into(),
        // QUIC and WebRTC's own UDP would go around a SOCKS proxy.
        "--disable-quic".into(),
        "--force-webrtc-ip-handling-policy=disable_non_proxied_udp".into(),
        "--webrtc-ip-handling-policy=disable_non_proxied_udp".into(),
    ];
    flags.extend(
        [
            "--no-first-run",
            "--no-default-browser-check",
            "--disable-extensions",
            "--disable-component-extensions-with-background-pages",
            "--disable-background-networking",
            "--disable-component-update",
            "--disable-sync",
            "--disable-default-apps",
            "--disable-domain-reliability",
            "--disable-client-side-phishing-detection",
            "--disable-breakpad",
            "--metrics-recording-only",
            "--no-pings",
            "--no-service-autorun",
            "--disable-search-engine-choice-screen",
            // The last two connect from every browser context, the
            // page's too: to the search engine, and to ask about AI mode.
            "--disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication,\
             PreconnectToSearch,AimEnabled",
            "--mute-audio",
            "--hide-scrollbars",
        ]
        .map(String::from),
    );
    flags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_never_opens_a_port_or_uses_your_profile_or_reaches_out_itself() {
        let flags = flags(Path::new("/tmp/run/browser"), 4321);
        assert!(flags.contains(&"--remote-debugging-pipe".to_string()));
        assert!(
            !flags
                .iter()
                .any(|f| f.starts_with("--remote-debugging-port"))
        );
        assert!(flags.contains(&"--user-data-dir=/tmp/run/browser".to_string()));
        assert!(flags.contains(&"--use-mock-keychain".to_string()));
        assert!(flags.contains(&"--proxy-server=socks5://127.0.0.1:4321".to_string()));
        // Loopback goes through the proxy too, and Chrome resolves nothing.
        assert!(flags.contains(&"--proxy-bypass-list=<-loopback>".to_string()));
        assert!(
            flags
                .iter()
                .any(|f| f.starts_with("--host-resolver-rules=MAP * ~NOTFOUND"))
        );
        assert!(flags.contains(&"--disable-quic".to_string()));
        // Nothing of Chrome's own connects from the page's context.
        let features = flags
            .iter()
            .find(|f| f.starts_with("--disable-features"))
            .expect("features turned off");
        assert!(features.contains(",PreconnectToSearch,AimEnabled"));
        // One list of features: a second flag would replace the first.
        assert_eq!(
            flags
                .iter()
                .filter(|f| f.starts_with("--disable-features"))
                .count(),
            1
        );
    }

    #[test]
    fn a_chrome_you_name_must_be_there() {
        assert_eq!(find(Some(Path::new("/nowhere/chrome")), None), None);
        assert_eq!(
            find(Some(Path::new("/bin/sh")), None),
            Some(PathBuf::from("/bin/sh"))
        );
    }
}
