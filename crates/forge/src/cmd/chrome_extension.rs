//! `forge chrome-extension`: Forge's own Chrome extension, which reads pages
//! for bots on the sites you let it (ADR 37), and acts on the ones you
//! switched on (ADR 43). It's set up here, looked at, and tried by hand.

use crate::launch;
use anyhow::Context as _;
use clap::Subcommand;
use forge::Client;
use forge::text::clean;
use forge_proto::{
    ReaderPage, ReaderReach, ReaderReadParams, ReaderSentOn, ReaderStatus, ReaderStepParams,
    ReaderStepped, method, paths,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::json;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use tokio::io::{AsyncBufReadExt as _, BufReader};

/// What Chrome calls `the background service reader`: `background.js` asks for it.
const HOST: &str = "local.forge.reader";
/// The extension's id, which Chrome makes from the `key` in its manifest.
const EXTENSION: &str = "phbnjmaacmjkadhchjnnlepkakonpafm";
const FILES: &[(&str, &[u8])] = &[
    (
        "manifest.json",
        include_bytes!("../../extension/manifest.json"),
    ),
    (
        "background.js",
        include_bytes!("../../extension/background.js"),
    ),
    ("page.js", include_bytes!("../../extension/page.js")),
    ("tabs.js", include_bytes!("../../extension/tabs.js")),
    ("act.js", include_bytes!("../../extension/act.js")),
    ("snapshot.js", include_bytes!("../../extension/snapshot.js")),
    ("sites.js", include_bytes!("../../extension/sites.js")),
    (
        "settings.html",
        include_bytes!("../../extension/settings.html"),
    ),
    ("settings.js", include_bytes!("../../extension/settings.js")),
    ("icon-16.png", include_bytes!("../../extension/icon-16.png")),
    ("icon-32.png", include_bytes!("../../extension/icon-32.png")),
    ("icon-48.png", include_bytes!("../../extension/icon-48.png")),
    (
        "icon-128.png",
        include_bytes!("../../extension/icon-128.png"),
    ),
];

#[derive(Subcommand)]
pub enum ChromeExtensionCommand {
    /// Write the extension, and tell Chrome where Pixelbots is. You load the
    /// extension in Chrome yourself.
    Install {
        /// Where the Chrome to use keeps its profiles, if it isn't yours.
        #[arg(long)]
        chrome_data: Option<PathBuf>,
    },
    /// Whether the extension is there, and the sites it may read.
    Status,
    /// Read pages as a bot would, one after another.
    Read {
        /// `https` addresses on the sites it may read.
        #[arg(required = true)]
        addresses: Vec<String>,
        /// One line of JSON for each page.
        #[arg(long)]
        json: bool,
        /// How many seconds a page's words must stay the same before it's
        /// read, for one that takes its time: 1 to 20.
        #[arg(long)]
        settle: Option<u8>,
    },
    /// Take steps in a tab as a bot would, one line of input each:
    /// `goto <address>`, `snapshot`, `click @e3`, `fill @e1 <text>`,
    /// `press <key>`. The tab is closed at the end of the input.
    Steer {
        /// One line of JSON for each step.
        #[arg(long)]
        json: bool,
        /// Keep the tab to the sites where bots may click and type, wherever a page leads, as
        /// for a bot that has read pages from outside.
        #[arg(long)]
        switched_on: bool,
    },
}

pub async fn run(command: ChromeExtensionCommand) -> anyhow::Result<()> {
    match command {
        // Asks nothing of forged, so it does for a Forge that isn't on.
        ChromeExtensionCommand::Install { chrome_data } => install(chrome_data),
        ChromeExtensionCommand::Status => status(&launch::connect().await?).await,
        ChromeExtensionCommand::Read {
            addresses,
            json,
            settle,
        } => read(&launch::connect().await?, addresses, json, settle).await,
        ChromeExtensionCommand::Steer { json, switched_on } => {
            let reach = if switched_on {
                ReaderReach::SwitchedOn
            } else {
                ReaderReach::Listed
            };
            steer(&launch::connect().await?, json, reach).await
        }
    }
}

/// Write the extension's files and Chrome's note of what to start for it.
fn install(chrome_data: Option<PathBuf>) -> anyhow::Result<()> {
    let chrome = chrome_for(chrome_data, std::env::var_os("FORGE_HOME").is_some())?;
    let forged = launch::forged_binary().context(launch::NO_FORGED)?;
    let folder = write(&paths::data_dir(), &chrome, &forged)?;
    println!("✓ The Pixelbots extension is in {}", folder.display());
    println!(
        "\nIn Chrome:\n\
         1. Make a profile for your bots, and sign in there only to what they may read.\n\
         2. In that profile, open chrome://extensions and turn on Developer mode.\n\
         3. Choose Load unpacked, and pick the folder above.\n\
         4. Click its icon and add the sites bots may read. Switch on the ones where they may \
         click and type, if any: there, they act without asking you.\n\n\
         If it's there already, click its reload button on chrome://extensions instead.\n\
         Keep a window of that profile open; `pixelbots chrome-extension status` says whether it's \
         there."
    );
    Ok(())
}

/// Where the Chrome to set up keeps its profiles: the one named, or yours.
/// A `development` Pixelbots would take yours from the installed one.
fn chrome_for(named: Option<PathBuf>, development: bool) -> anyhow::Result<PathBuf> {
    if let Some(folder) = named {
        return Ok(folder);
    }
    anyhow::ensure!(
        !development,
        "with FORGE_HOME set, say which Chrome this is for: `pixelbots chrome-extension install \
         --chrome-data <folder>`"
    );
    let home = PathBuf::from(std::env::var_os("HOME").context("HOME isn't set")?);
    Ok(home.join(if cfg!(target_os = "macos") {
        "Library/Application Support/Google/Chrome"
    } else {
        ".config/google-chrome"
    }))
}

/// Write the extension to `data`, with a script that starts this Pixelbots’
/// `the background service reader`, and name that script to the Chrome whose profiles are
/// in `chrome`. Gives the extension's folder.
fn write(data: &Path, chrome: &Path, forged: &Path) -> anyhow::Result<PathBuf> {
    // Chrome starts what's named from a folder of its own.
    let (data, forged) = (std::path::absolute(data)?, std::path::absolute(forged)?);
    let extension = data.join("reader/extension");
    for (name, content) in FILES {
        put(&extension.join(name), content)?;
    }
    // Chrome starts a program by its path alone, so what it's told goes in
    // a script.
    let script = data.join("reader/forged-reader");
    put(
        &script,
        format!(
            "#!/bin/sh\n\
             # Chrome starts this for the Pixelbots extension (`pixelbots chrome-extension install`).\n\
             exec {} --data-dir {} reader\n",
            quoted(&forged)?,
            quoted(&data)?
        ),
    )?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700))?;
    let note = json!({
        "name": HOST,
        "description": "Pixelbots, for the Pixelbots extension",
        "path": script,
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{EXTENSION}/")],
    });
    put(
        &chrome.join(format!("NativeMessagingHosts/{HOST}.json")),
        &serde_json::to_string_pretty(&note)?,
    )?;
    Ok(extension)
}

fn put(file: &Path, content: impl AsRef<[u8]>) -> anyhow::Result<()> {
    let folder = file.parent().context("a file has a folder")?;
    std::fs::create_dir_all(folder).with_context(|| format!("can't make {}", folder.display()))?;
    std::fs::write(file, content).with_context(|| format!("can't write {}", file.display()))
}

/// `path` as one word of a shell's line.
fn quoted(path: &Path) -> anyhow::Result<String> {
    let path = path
        .to_str()
        .with_context(|| format!("{} isn't UTF-8", path.display()))?;
    Ok(format!("'{}'", path.replace('\'', r"'\''")))
}

async fn status(client: &Client) -> anyhow::Result<()> {
    let status: ReaderStatus = call(client, method::READER_STATUS, ()).await?;
    println!("{}", status_line(&status));
    for site in &status.sites {
        let acts = if status.acts.contains(site) {
            " (and click and type there)"
        } else {
            ""
        };
        println!("  {}{acts}", clean(site));
    }
    Ok(())
}

fn status_line(status: &ReaderStatus) -> &'static str {
    match (status.connected, status.sites.is_empty()) {
        (false, _) => {
            "the Pixelbots extension isn't there: open Chrome with the profile it's in, or set it up \
             with `pixelbots chrome-extension install`"
        }
        (true, true) => {
            "✓ The Pixelbots extension is there; add the sites bots may read in its settings"
        }
        (true, false) => "✓ The Pixelbots extension is there, and may read:",
    }
}

/// Read each page and print it; an error once all were tried, if any
/// wasn't read.
async fn read(
    client: &Client,
    addresses: Vec<String>,
    json: bool,
    settle: Option<u8>,
) -> anyhow::Result<()> {
    let all = addresses.len();
    let mut unread = 0;
    for url in addresses {
        let params = ReaderReadParams {
            url: url.clone(),
            settle,
        };
        let read: anyhow::Result<ReaderPage> = call(client, method::READER_READ, params).await;
        unread += usize::from(read.is_err());
        match (read, json) {
            (Ok(page), true) => println!("{}", serde_json::to_string(&page)?),
            (Ok(page), false) => println!("{}\n", clean(&shown(&page))),
            (Err(e), true) => println!("{}", unread_line(&url, &e)),
            (Err(e), false) => println!("{}\n", clean(&format!("{url} wasn't read: {e:#}"))),
        }
    }
    anyhow::ensure!(unread == 0, "{unread} of {all} pages weren't read");
    Ok(())
}

/// A page that wasn't read, as a line of JSON: why, and where it sent Chrome
/// on to if that's why.
fn unread_line(url: &str, why: &anyhow::Error) -> serde_json::Value {
    let mut line = json!({ "url": url, "error": format!("{why:#}") });
    if let Some(forge::ClientError::Rpc(e)) = why.downcast_ref()
        && let Some(data) = e.data.clone()
        && let Ok(ReaderSentOn { sent_on }) = serde_json::from_value(data)
    {
        line["sent_on"] = sent_on.into();
    }
    line
}

/// Take each line of the input as a step in one tab, and close it; an error
/// once all were tried, if any wasn't taken.
async fn steer(client: &Client, json: bool, reach: ReaderReach) -> anyhow::Result<()> {
    // Another `forge chrome-extension steer` has a tab of its own.
    let tab = std::process::id().to_string();
    let step = async |words: Vec<String>| {
        let params = ReaderStepParams {
            tab: tab.clone(),
            words,
            reach,
        };
        call::<ReaderStepped>(client, method::READER_STEP, params).await
    };
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let (mut all, mut untaken) = (0, 0);
    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }
        all += 1;
        let taken = step(line.split(' ').map(String::from).collect()).await;
        untaken += usize::from(taken.is_err());
        match (taken, json) {
            (Ok(stepped), true) => println!("{}", serde_json::to_string(&stepped)?),
            (Ok(stepped), false) => println!("{}\n", clean(&stepped.text)),
            (Err(e), true) => println!("{}", json!({ "error": format!("{e:#}") })),
            (Err(e), false) => println!("{}\n", clean(&format!("Not done: {e:#}"))),
        }
    }
    step(vec!["close".into()]).await?;
    anyhow::ensure!(untaken == 0, "{untaken} of {all} steps weren't taken");
    Ok(())
}

fn shown(page: &ReaderPage) -> String {
    let status = page
        .status
        .filter(|status| *status != 200)
        .map(|status| format!(" · status {status}"))
        .unwrap_or_default();
    format!("{}{status}\n{}\n\n{}", page.url, page.title, page.text)
}

/// Ask the background service about the reader; one from before it says how to replace it.
async fn call<T: DeserializeOwned>(
    client: &Client,
    method: &str,
    params: impl Serialize,
) -> anyhow::Result<T> {
    match client.call(method, params).await {
        Err(forge::ClientError::Rpc(e)) if e.code == forge_proto::code::METHOD_NOT_FOUND => {
            anyhow::bail!(
                "this forged has no reader yet; restart it with `pixelbots daemon restart`"
            )
        }
        reply => Ok(reply?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chrome makes an extension's id from its key: the first 16 bytes of
    /// its SHA-256, each half a letter from `a` on. `EXTENSION` was made so.
    /// Here: the manifest still has that key, and asks for no more than it
    /// did when it was read last.
    #[test]
    fn the_extension_can_read_what_you_allow_and_little_else() {
        let manifest: serde_json::Value = serde_json::from_slice(FILES[0].1).unwrap();
        assert!(
            manifest["key"]
                .as_str()
                .unwrap()
                .ends_with("WZoquSYkirwIDAQAB")
        );
        assert_eq!(
            manifest["permissions"],
            json!([
                "alarms",
                "declarativeNetRequest",
                "downloads",
                "nativeMessaging",
                "scripting",
                "storage",
                "webRequest"
            ])
        );
        assert_eq!(
            manifest["optional_host_permissions"],
            json!(["https://*/*"])
        );
        for none in [
            "host_permissions",
            "content_scripts",
            "externally_connectable",
        ] {
            assert_eq!(manifest[none], serde_json::Value::Null, "{none}");
        }
    }

    #[test]
    fn a_development_forge_doesnt_take_your_chrome() {
        let refused = chrome_for(None, true).unwrap_err().to_string();
        assert!(refused.contains("--chrome-data"), "{refused}");
        let named = chrome_for(Some("/tmp/chrome".into()), true).unwrap();
        assert_eq!(named, Path::new("/tmp/chrome"));
    }

    #[test]
    fn chrome_is_told_to_start_this_forge_for_the_extension_alone() {
        let dir = tempfile::tempdir().unwrap();
        let (data, chrome) = (dir.path().join("it's data"), dir.path().join("chrome"));
        // A `forged` that says what it was started with.
        let forged = dir.path().join("forged");
        put(&forged, "#!/bin/sh\nprintf '%s\\n' \"$@\"\n").unwrap();
        std::fs::set_permissions(&forged, std::fs::Permissions::from_mode(0o700)).unwrap();

        // Named from here, as a `FORGE_HOME` may be: Chrome starts it elsewhere.
        let up = "../".repeat(std::env::current_dir().unwrap().components().count());
        let from_here = Path::new(&up).join(data.strip_prefix("/").unwrap());
        let extension = write(&from_here, &chrome, &forged).unwrap();
        for (name, content) in FILES {
            assert_eq!(std::fs::read(extension.join(name)).unwrap(), *content);
        }
        let note = chrome.join("NativeMessagingHosts/local.forge.reader.json");
        let note: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(note).unwrap()).unwrap();
        assert_eq!(note["name"], HOST);
        assert_eq!(
            note["allowed_origins"],
            json!([format!("chrome-extension://{EXTENSION}/")])
        );
        // As Chrome starts it: by its path, with the extension's address.
        let said = std::process::Command::new(note["path"].as_str().unwrap())
            .arg("chrome-extension://x/")
            .current_dir("/")
            .output()
            .unwrap();
        let said = String::from_utf8(said.stdout).unwrap();
        let ["--data-dir", told, "reader"] = said.lines().collect::<Vec<_>>()[..] else {
            panic!("{said}");
        };
        assert!(Path::new(told).is_absolute(), "{told}");
        assert_eq!(
            Path::new(told).canonicalize().unwrap(),
            data.canonicalize().unwrap()
        );
        let background = std::str::from_utf8(FILES[1].1).unwrap();
        assert!(background.contains(&format!("const HOST = '{HOST}'")));
    }
}
