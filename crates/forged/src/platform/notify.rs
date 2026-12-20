//! Notifications of macOS, for when nobody sits in front of Forge.

use super::process;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::sync::mpsc::UnboundedSender;

/// How long macOS gets to take one.
const LIMIT: Duration = Duration::from_secs(10);

/// What each says is given as arguments, so nothing in it is read as a
/// script.
const SCRIPT: [&str; 4] = [
    "on run {heading, factoryName, said}",
    "display notification said with title heading subtitle factoryName",
    "end run",
    "--",
];

/// What a notification says. It may show on a locked screen, and what a bot
/// wrote mustn't pass for Forge's words: it holds only names from the
/// factory's files, and numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub subtitle: String,
    pub body: String,
}

/// Where notifications go.
#[derive(Debug, Clone, Default)]
pub enum Notices {
    /// Nowhere: a development or test daemon isn't yours to hear from.
    #[default]
    Off,
    /// macOS, for your installed Forge.
    Mac,
    /// To a test.
    Told(UnboundedSender<Notice>),
}

impl Notices {
    /// Show `notice`. The error says why macOS didn't take it.
    pub async fn show(&self, notice: Notice) -> Result<(), String> {
        match self {
            Self::Off => Ok(()),
            Self::Mac => in_macos(&notice).await,
            Self::Told(to) => to.send(notice).map_err(|e| e.to_string()),
        }
    }
}

async fn in_macos(notice: &Notice) -> Result<(), String> {
    let mut cmd = command(notice);
    let shown = tokio::time::timeout(LIMIT, process::output(&mut cmd)).await;
    let out = shown
        .map_err(|_late| "osascript didn't answer".to_string())?
        .map_err(|e| format!("osascript didn't start: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
}

fn command(notice: &Notice) -> Command {
    let mut cmd = Command::new("/usr/bin/osascript");
    let (words, end) = SCRIPT.split_at(3);
    for line in words {
        cmd.args(["-e", line]);
    }
    cmd.args(end)
        .args([&notice.title, &notice.subtitle, &notice.body])
        .stdin(Stdio::null())
        .kill_on_drop(true);
    cmd
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    /// The words reach the script as they are, whatever they'd mean in one
    /// or to `osascript`; and macOS knows every word of ours. Nothing is
    /// shown: the line that would is only compiled.
    #[tokio::test]
    async fn what_a_notice_says_is_never_run() {
        let notice = Notice {
            title: "-e".into(),
            subtitle: "\" & (do shell script \"id\") & \"".into(),
            body: "a \\ b".into(),
        };
        let given = command(&notice);
        let args: Vec<_> = given.as_std().get_args().collect();
        let said = args.iter().position(|arg| *arg == "--").expect("an end");
        let mut reads = Command::new("/usr/bin/osascript");
        for line in [SCRIPT[0], "return heading & factoryName & said", SCRIPT[2]] {
            reads.args(["-e", line]);
        }
        let out = reads.args(&args[said..]).output().await.expect("osascript");
        let got = String::from_utf8_lossy(&out.stdout);
        let words = [notice.title, notice.subtitle, notice.body].concat();
        assert_eq!(got.trim_end(), words);

        let dir = tempfile::tempdir().expect("a folder");
        let mut compiles = Command::new("/usr/bin/osacompile");
        compiles.arg("-o").arg(dir.path().join("notice.scpt"));
        let out = compiles.args(&args[..said]).output().await;
        let out = out.expect("osacompile");
        assert!(out.status.success(), "{out:?}");
    }
}
