//! forged as a login item: the LaunchAgent's plist, and what forge asks
//! `launchctl` for.
//!
//! `launchctl bootout` answers before forged has ended, which can take
//! [`STOPS_WITHIN`]. Until then launchd still has the job: `bootstrap`
//! fails, and `kickstart` says yes and starts nothing. So stopping waits
//! until launchd has let go of it, and starting loads it again when launchd
//! doesn't have it.

use super::{NO_FORGED, forged_binary};
use anyhow::{Context, bail};
use forge_proto::paths;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const LABEL: &str = "local.forge.forged";

/// How long launchd lets forged stop before it kills it, in seconds (20 if
/// the plist doesn't say). Runs get 20 s to reach a step's end, then an MCP
/// server that's starting 30 s, its connection 10 s to close, and a sign-in
/// being refreshed 40 s to be kept: cut short, you'd have to sign in again.
const STOPS_WITHIN: u32 = 120;

/// How often launchd is asked whether it has let go of forged.
const LOOKED_AGAIN_AFTER: Duration = Duration::from_millis(100);

/// Runs `launchctl` with these arguments: an error if it says no.
type Launchctl = Box<dyn Fn(&[&str]) -> anyhow::Result<()>>;

/// forged's login item.
pub struct Agent {
    launchctl: Launchctl,
    plist: PathBuf,
    log: PathBuf,
    /// The forged this forge installs: the one beside it, if there is one.
    forged: Option<PathBuf>,
}

impl Agent {
    /// The one of whoever runs this forge.
    pub fn of_this_mac() -> anyhow::Result<Self> {
        if !cfg!(target_os = "macos") {
            bail!("launchd is only on macOS; start forged with `pixelbots daemon start`");
        }
        let home = std::env::var_os("HOME").context("HOME isn't set")?;
        Ok(Self {
            launchctl: Box::new(launchctl),
            plist: Path::new(&home).join(format!("Library/LaunchAgents/{LABEL}.plist")),
            log: paths::log_file(),
            forged: forged_binary(),
        })
    }

    /// Have forged running: installed if it isn't a login item yet, or if
    /// the forged its plist names is gone, and loaded again if launchd let
    /// go of it (`pixelbots daemon stop`).
    pub fn start(&self) -> anyhow::Result<()> {
        let Ok(plist) = std::fs::read_to_string(&self.plist) else {
            self.install()?;
            eprintln!(
                "pixelbots: installed forged as a login item ({}); `pixelbots daemon uninstall` removes it",
                self.plist.display()
            );
            return Ok(());
        };
        if program(&plist).is_some_and(|forged| !forged.exists()) {
            self.install()?;
            eprintln!(
                "pixelbots: the login item's forged was gone; it starts the one beside forge now"
            );
            return Ok(());
        }
        if self.loaded() {
            return (self.launchctl)(&["kickstart", &service()]);
        }
        self.load()
    }

    /// Write the plist and load it: forged starts now and at every login.
    /// One that runs is stopped first, its runs suspended until this one
    /// is up.
    pub fn install(&self) -> anyhow::Result<()> {
        let forged = self.forged.as_deref().context(NO_FORGED)?;
        for dir in [&self.plist, &self.log]
            .into_iter()
            .filter_map(|p| p.parent())
        {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("can't make {}", dir.display()))?;
        }
        std::fs::write(&self.plist, plist_xml(forged, &self.log))
            .with_context(|| format!("can't write {}", self.plist.display()))?;
        self.stop()?;
        self.load()
    }

    /// Stop forged, and wait until it has ended; the next `forge` command
    /// starts it. Fine if launchd hasn't loaded it.
    pub fn stop(&self) -> anyhow::Result<()> {
        if !self.loaded() {
            return Ok(());
        }
        (self.launchctl)(&["bootout", &service()])?;
        let asked = Instant::now();
        // A little longer than launchd itself waits before it kills it.
        let within = Duration::from_secs(u64::from(STOPS_WITHIN) + 5);
        while self.loaded() {
            if asked.elapsed() > within {
                bail!(
                    "forged is still stopping; its log is in {}",
                    self.log.display()
                );
            }
            std::thread::sleep(LOOKED_AGAIN_AFTER);
        }
        Ok(())
    }

    pub fn uninstall(&self) -> anyhow::Result<()> {
        self.stop()?;
        if self.plist.exists() {
            std::fs::remove_file(&self.plist)
                .with_context(|| format!("can't remove {}", self.plist.display()))?;
        }
        Ok(())
    }

    /// Whether launchd has the job, running or still stopping.
    pub fn loaded(&self) -> bool {
        (self.launchctl)(&["print", &service()]).is_ok()
    }

    fn load(&self) -> anyhow::Result<()> {
        (self.launchctl)(&["bootstrap", &domain(), &self.plist.display().to_string()])
    }
}

fn domain() -> String {
    format!("gui/{}", nix::unistd::getuid().as_raw())
}

fn service() -> String {
    format!("{}/{LABEL}", domain())
}

fn launchctl(args: &[&str]) -> anyhow::Result<()> {
    let out = std::process::Command::new("launchctl")
        .args(args)
        .output()
        .context("can't run launchctl")?;
    if !out.status.success() {
        bail!(
            "launchctl {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The program a plist [`plist_xml`] wrote starts.
fn program(plist: &str) -> Option<PathBuf> {
    let (_, after) = plist.split_once("<key>ProgramArguments</key>")?;
    let (_, path) = after.split_once("<string>")?;
    let (path, _) = path.split_once("</string>")?;
    let path = path
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&");
    Some(PathBuf::from(path))
}

fn plist_xml(forged: &Path, log: &Path) -> String {
    let env = std::env::var("FORGE_HOME").map_or_else(
        |_| String::new(),
        |home| {
            format!(
                "  <key>EnvironmentVariables</key>\n  <dict>\n    <key>FORGE_HOME</key>\n    <string>{}</string>\n  </dict>\n",
                xml_escape(&home)
            )
        },
    );
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{forged}</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <true/>
  <key>ExitTimeOut</key>
  <integer>{STOPS_WITHIN}</integer>
  <key>ProcessType</key>
  <string>Background</string>
  <key>StandardErrorPath</key>
  <string>{log}</string>
{env}</dict>
</plist>
"#,
        forged = xml_escape(&forged.display().to_string()),
        log = xml_escape(&log.display().to_string()),
    )
}

#[cfg(test)]
mod tests;
