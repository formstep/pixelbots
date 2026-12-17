//! Getting forged running (spec §14.1). On macOS it runs as a launchd
//! LaunchAgent that starts at login and restarts if it dies; `forge` installs
//! it the first time it's needed. Elsewhere, or with `FORGE_NO_LAUNCHD=1`,
//! forge starts forged in the background itself.

use anyhow::{Context, bail};
use forge::{Client, ClientError};
use forge_proto::paths;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

pub const LABEL: &str = "local.forge.forged";

/// Connect, starting forged first if it isn't running.
pub async fn connect() -> anyhow::Result<Client> {
    let socket = paths::socket_path();
    match Client::connect(&socket).await {
        Ok(c) => return Ok(c),
        Err(ClientError::Io(_)) => {}
        Err(e) => return Err(e.into()),
    }
    start()?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        match Client::connect(&socket).await {
            Ok(c) => return Ok(c),
            Err(ClientError::Io(_)) if tokio::time::Instant::now() < deadline => {}
            Err(e) => {
                return Err(e).with_context(|| {
                    format!(
                        "forged didn't come up; its log is in {}",
                        paths::log_dir().display()
                    )
                });
            }
        }
    }
}

/// Start forged the platform's way.
pub fn start() -> anyhow::Result<()> {
    if use_launchd() {
        if !plist_path()?.exists() {
            install()?;
            eprintln!(
                "forge: installed forged as a login item ({}); `forge daemon uninstall` removes it",
                plist_path()?.display()
            );
            return Ok(());
        }
        return launchctl(&["kickstart", &service()]);
    }
    spawn_detached()
}

pub fn use_launchd() -> bool {
    cfg!(target_os = "macos") && std::env::var_os("FORGE_NO_LAUNCHD").is_none()
}

/// Write the LaunchAgent and load it; forged starts now and at every login.
pub fn install() -> anyhow::Result<()> {
    if !cfg!(target_os = "macos") {
        bail!("launchd is only on macOS; start forged with `forge daemon start`");
    }
    let plist = plist_path()?;
    let logs = paths::log_dir();
    std::fs::create_dir_all(&logs)?;
    if let Some(dir) = plist.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(
        &plist,
        plist_xml(&forged_binary()?, &logs.join("forged.log")),
    )?;
    // Unload an older definition first; it's fine if there was none.
    let _ = launchctl(&["bootout", &service()]);
    launchctl(&["bootstrap", &domain(), &plist.display().to_string()])
}

pub fn uninstall() -> anyhow::Result<()> {
    let plist = plist_path()?;
    let _ = launchctl(&["bootout", &service()]);
    if plist.exists() {
        std::fs::remove_file(&plist)?;
    }
    Ok(())
}

/// Stop forged without uninstalling it; the next `forge` command starts it.
pub fn stop() -> anyhow::Result<()> {
    launchctl(&["bootout", &service()])
}

fn spawn_detached() -> anyhow::Result<()> {
    use std::os::unix::process::CommandExt;
    let logs = paths::log_dir();
    std::fs::create_dir_all(&logs)?;
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(logs.join("forged.log"))?;
    std::process::Command::new(forged_binary()?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .process_group(0)
        .spawn()
        .context("can't start forged")?;
    Ok(())
}

/// forged next to this forge binary, else the one on PATH.
fn forged_binary() -> anyhow::Result<PathBuf> {
    let beside = std::env::current_exe()?.with_file_name("forged");
    if beside.exists() {
        return Ok(beside);
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| std::env::split_paths(&p).collect::<Vec<_>>())
        .map(|dir| dir.join("forged"))
        .find(|p| p.exists())
        .context("can't find the forged binary next to forge or on PATH")
}

fn plist_path() -> anyhow::Result<PathBuf> {
    let home = std::env::var_os("HOME").context("HOME isn't set")?;
    Ok(Path::new(&home).join(format!("Library/LaunchAgents/{LABEL}.plist")))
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

/// How long launchd lets forged stop before it kills it, in seconds (20 if
/// the plist doesn't say). Runs get 20 s to reach a step's end, then an MCP
/// server that's starting 30 s, its connection 10 s to close, and a sign-in
/// being refreshed 40 s to be kept: cut short, you'd have to sign in again.
const STOPS_WITHIN: u32 = 120;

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
mod tests {
    use super::*;

    #[test]
    fn the_plist_escapes_paths_and_keeps_the_daemon_alive() {
        let xml = plist_xml(Path::new("/Users/a&b/forged"), Path::new("/tmp/<log>"));
        assert!(xml.contains("<string>/Users/a&amp;b/forged</string>"));
        assert!(xml.contains("<string>/tmp/&lt;log&gt;</string>"));
        assert!(xml.contains("<key>KeepAlive</key>\n  <true/>"));
        assert!(xml.contains("<key>ExitTimeOut</key>\n  <integer>120</integer>"));
        assert!(xml.contains(&format!("<string>{LABEL}</string>")));
    }
}
