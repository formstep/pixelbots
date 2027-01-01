//! What each `pixelbots browser` command does to the page (spec §11).

use super::cdp::CdpError;
use super::{Browser, Done, Order, out_of_time, seen};
use base64::Engine as _;
use forge_core::browser::{Act, BrowserCommand, ElementRef, Key, PageUrl, Step};
use forge_core::text::hides;
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::time::Duration;

/// The script that reads the page for `snapshot`, which the Pixelbots extension runs in
/// your Chrome too: a ref means the same in both. What's typed in a field is
/// said here, as nobody but the bot types in the run's own browser.
const SNAPSHOT: &str = concat!(
    "globalThis.forgeShows = 'all';\n",
    include_str!("../../../forge/extension/snapshot.js")
);
/// The longest text a command returns, in characters.
const MAX_TEXT: usize = 40_000;
/// The largest screenshot kept, in bytes.
const MAX_PNG: usize = 20 * 1024 * 1024;
/// How long a page may take to load before the command returns anyway.
const LOAD: Duration = Duration::from_secs(30);
/// How long to let a page react to a click or a key before reading it.
const SETTLE: Duration = Duration::from_millis(300);

pub(super) async fn run(b: &Browser, order: &Order<'_>) -> Done {
    let result = match order.command {
        BrowserCommand::Step(step) => match step {
            Step::Goto(url) => goto(b, url, order.tainted).await,
            Step::Snapshot => snapshot(b).await,
            Step::Act(Act::Click(r)) => click(b, *r).await,
            Step::Act(Act::Fill { target, text }) => fill(b, *target, text).await,
            Step::Act(Act::Press(key)) => press(b, key).await,
        },
        BrowserCommand::Viewport { width, height } => viewport(b, *width, *height).await,
        BrowserCommand::Screenshot(_) => return screenshot(b, order.limit).await,
        BrowserCommand::Console => Ok(console(b)),
        BrowserCommand::Eval(js) => eval(b, js).await,
    };
    match result {
        Ok(text) => Done::said(true, shown(&text, order.secrets, MAX_TEXT)),
        Err(failed) => Done::said(
            false,
            shown(&failed.told(order.limit), order.secrets, MAX_TEXT),
        ),
    }
}

/// Why a command didn't do what it was asked.
enum Failed {
    /// What the bot is told.
    Said(String),
    /// What Chrome answered, or that it didn't.
    Chrome(CdpError),
}

impl Failed {
    /// What the bot is told, when its command had `limit`.
    fn told(self, limit: Duration) -> String {
        match self {
            Self::Said(text) => text,
            // A call to the page waits until the command's time is up.
            Self::Chrome(e @ CdpError::NoReply { .. }) => format!("{} {e}.", out_of_time(limit)),
            Self::Chrome(e) => format!("The browser refused: {e}."),
        }
    }
}

impl From<CdpError> for Failed {
    fn from(e: CdpError) -> Self {
        Self::Chrome(e)
    }
}

type Said = Result<String, Failed>;

impl Browser {
    /// Every call to the page waits until the command's time is up: see
    /// [`Browser::until`].
    async fn call(&self, method: &str, params: Value) -> Result<Value, CdpError> {
        self.cdp
            .call(Some(&self.page), method, params, self.until)
            .await
    }

    /// A value the page's own JavaScript gives.
    async fn page_value(&self, expression: &str) -> Result<Value, CdpError> {
        let out = self
            .call(
                "Runtime.evaluate",
                json!({ "expression": expression, "returnByValue": true }),
            )
            .await?;
        Ok(out["result"]["value"].clone())
    }

    /// Forge's isolated world in the page now: made again after the page
    /// changes, which forgets the refs.
    async fn world(&self) -> Result<i64, CdpError> {
        if let Some(id) = seen(&self.seen).world {
            return Ok(id);
        }
        let tree = self.call("Page.getFrameTree", json!({})).await?;
        let made = self
            .call(
                "Page.createIsolatedWorld",
                json!({ "frameId": tree["frameTree"]["frame"]["id"], "worldName": "forge" }),
            )
            .await?;
        let id = made["executionContextId"]
            .as_i64()
            .ok_or_else(|| CdpError::Chrome("no world was made".into()))?;
        seen(&self.seen).world = Some(id);
        Ok(id)
    }

    /// Run `expression` in Forge's world, if it has one yet: refs are only
    /// there once a snapshot made them.
    async fn in_world(&self, expression: &str) -> Result<Option<Value>, CdpError> {
        let Some(id) = seen(&self.seen).world else {
            return Ok(None);
        };
        let out = self
            .call(
                "Runtime.evaluate",
                json!({ "expression": expression, "contextId": id, "returnByValue": true }),
            )
            .await?;
        Ok(Some(out["result"]["value"].clone()))
    }

    /// Wait until the page has loaded, or [`LOAD`] has passed.
    async fn loaded(&self) -> Result<(), CdpError> {
        let until = tokio::time::Instant::now() + LOAD;
        while tokio::time::Instant::now() < until {
            if self.page_value("document.readyState").await? == json!("complete") {
                return Ok(());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        Ok(())
    }

    /// Where the page is now, and its title.
    async fn place(&self) -> Result<(String, String), CdpError> {
        let v = self.page_value("[location.href, document.title]").await?;
        Ok((
            v[0].as_str().unwrap_or_default().to_string(),
            v[1].as_str().unwrap_or_default().to_string(),
        ))
    }

    /// After a click or a key: let the page react, and if it went to
    /// another page, wait for that one.
    async fn settled(&self, before: &str) -> Said {
        tokio::time::sleep(SETTLE).await;
        self.loaded().await?;
        let (now, title) = self.place().await?;
        Ok(if now == before {
            String::new()
        } else {
            format!(" The page is now {now} ({title}).")
        })
    }
}

async fn goto(b: &Browser, url: &PageUrl, tainted: bool) -> Said {
    // You allowed this page when asked: only its host, while it loads.
    let opening = (tainted && !url.is_local()).then(|| b.gate.opening(url.host()));
    let navigated = b
        .call("Page.navigate", json!({ "url": url.as_str() }))
        .await;
    let outcome = match navigated {
        Ok(v) => match v["errorText"].as_str() {
            Some(error) if !error.is_empty() => {
                Err(Failed::Said(format!("{url} didn't open: {error}.")))
            }
            _ => b.loaded().await.map_err(Failed::from),
        },
        Err(e) => Err(e.into()),
    };
    drop(opening);
    outcome?;
    let (now, title) = b.place().await?;
    Ok(format!("Opened {now} ({title})."))
}

async fn snapshot(b: &Browser) -> Said {
    let id = b.world().await?;
    let out = b
        .call(
            "Runtime.evaluate",
            json!({ "expression": SNAPSHOT, "contextId": id, "returnByValue": true }),
        )
        .await?;
    if let Some(e) = out["exceptionDetails"]["text"].as_str() {
        return Err(Failed::Said(format!("The page couldn't be read: {e}.")));
    }
    Ok(out["result"]["value"]
        .as_str()
        .unwrap_or_default()
        .to_string())
}

/// Find `element` in the page and bring it into view: its middle, or why
/// not.
async fn reach(b: &Browser, element: ElementRef) -> Result<(f64, f64), Failed> {
    let script = format!(
        "(() => {{ const el = globalThis.__forge?.refs.get({n})?.deref(); \
         if (!el || !el.isConnected) return null; \
         el.scrollIntoView({{ block: 'center', inline: 'center', behavior: 'instant' }}); \
         const r = el.getBoundingClientRect(); \
         return [r.left + r.width / 2, r.top + r.height / 2, r.width, r.height]; }})()",
        n = element.0
    );
    let Some(at) = b.in_world(&script).await? else {
        return Err(Failed::Said(
            "This page has no snapshot yet: run `pixelbots browser snapshot` for its refs.".into(),
        ));
    };
    let middle = (at[0].as_f64(), at[1].as_f64());
    let room = (at[2].as_f64(), at[3].as_f64());
    match (middle, room) {
        ((Some(left), Some(top)), (Some(width), Some(height))) if width > 0.0 && height > 0.0 => {
            Ok((left, top))
        }
        ((Some(_), _), _) => Err(Failed::Said(format!(
            "{element} takes no room on the page; it can't be clicked."
        ))),
        _ => Err(Failed::Said(format!(
            "{element} isn't on the page anymore: take a new snapshot."
        ))),
    }
}

async fn click(b: &Browser, r: ElementRef) -> Said {
    let (x, y) = reach(b, r).await?;
    let (before, _) = b.place().await?;
    for (kind, buttons) in [("mouseMoved", 0), ("mousePressed", 1), ("mouseReleased", 0)] {
        let mut event = json!({ "type": kind, "x": x, "y": y, "buttons": buttons });
        if kind != "mouseMoved" {
            event["button"] = json!("left");
            event["clickCount"] = json!(1);
        }
        b.call("Input.dispatchMouseEvent", event).await?;
    }
    let after = b.settled(&before).await?;
    Ok(format!("Clicked {r}.{after}"))
}

async fn fill(b: &Browser, r: ElementRef, text: &str) -> Said {
    reach(b, r).await?;
    let script = format!(
        "(() => {{ const el = globalThis.__forge.refs.get({n}).deref(); el.focus(); \
         if (el.tagName === 'SELECT') {{ const want = {text}; \
           const o = Array.from(el.options).find((o) => o.text.trim() === want || o.value === want); \
           if (!o) return 'none'; el.value = o.value; \
           el.dispatchEvent(new Event('input', {{ bubbles: true }})); \
           el.dispatchEvent(new Event('change', {{ bubbles: true }})); return 'selected'; }} \
         if ('select' in el && typeof el.select === 'function') {{ el.select(); return 'typed'; }} \
         if (el.isContentEditable) {{ const s = getSelection(); const range = document.createRange(); \
           range.selectNodeContents(el); s.removeAllRanges(); s.addRange(range); return 'typed'; }} \
         return 'not text'; }})()",
        n = r.0,
        text = json!(text)
    );
    let how = b.in_world(&script).await?.unwrap_or_default();
    match how.as_str() {
        Some("selected") => Ok(format!("Chose {} in {r}.", json!(text))),
        Some("none") => Err(Failed::Said(format!("{r} has no option {}.", json!(text)))),
        Some("typed") => {
            b.call("Input.insertText", json!({ "text": text })).await?;
            Ok(format!("Filled {r}."))
        }
        _ => Err(Failed::Said(format!(
            "{r} doesn't take text; click it instead."
        ))),
    }
}

/// A key as Chrome's input takes it: its name, code, key code and the text
/// it types, if any.
fn key_event(key: &Key) -> (String, String, i64, Option<String>) {
    let named = |name: &str, code: &str, n: i64, text: Option<&str>| {
        (
            name.to_string(),
            code.to_string(),
            n,
            text.map(String::from),
        )
    };
    match key.as_str() {
        "Enter" => named("Enter", "Enter", 13, Some("\r")),
        "Tab" => named("Tab", "Tab", 9, None),
        "Escape" => named("Escape", "Escape", 27, None),
        "Backspace" => named("Backspace", "Backspace", 8, None),
        "Delete" => named("Delete", "Delete", 46, None),
        "Space" => named(" ", "Space", 32, Some(" ")),
        "ArrowUp" => named("ArrowUp", "ArrowUp", 38, None),
        "ArrowDown" => named("ArrowDown", "ArrowDown", 40, None),
        "ArrowLeft" => named("ArrowLeft", "ArrowLeft", 37, None),
        "ArrowRight" => named("ArrowRight", "ArrowRight", 39, None),
        "Home" => named("Home", "Home", 36, None),
        "End" => named("End", "End", 35, None),
        "PageUp" => named("PageUp", "PageUp", 33, None),
        "PageDown" => named("PageDown", "PageDown", 34, None),
        c => {
            let upper = c.to_ascii_uppercase();
            let code = match upper.chars().next() {
                Some(l) if l.is_ascii_alphabetic() => format!("Key{upper}"),
                Some(d) if d.is_ascii_digit() => format!("Digit{d}"),
                _ => String::new(),
            };
            let n = upper.chars().next().map_or(0, |l| i64::from(u32::from(l)));
            (c.to_string(), code, n, Some(c.to_string()))
        }
    }
}

async fn press(b: &Browser, key: &Key) -> Said {
    let (before, _) = b.place().await?;
    let (name, code, n, text) = key_event(key);
    let mut down = json!({
        "type": if text.is_some() { "keyDown" } else { "rawKeyDown" },
        "key": name, "code": code, "windowsVirtualKeyCode": n,
    });
    if let Some(text) = &text {
        down["text"] = json!(text);
        down["unmodifiedText"] = json!(text);
    }
    b.call("Input.dispatchKeyEvent", down).await?;
    b.call(
        "Input.dispatchKeyEvent",
        json!({ "type": "keyUp", "key": name, "code": code, "windowsVirtualKeyCode": n }),
    )
    .await?;
    let after = b.settled(&before).await?;
    Ok(format!("Pressed {}.{after}", key.as_str()))
}

async fn viewport(b: &Browser, width: u32, height: u32) -> Said {
    b.call(
        "Emulation.setDeviceMetricsOverride",
        json!({ "width": width, "height": height, "deviceScaleFactor": 1, "mobile": false }),
    )
    .await?;
    Ok(format!("The viewport is {width}x{height}."))
}

async fn screenshot(b: &Browser, limit: Duration) -> Done {
    let shot = match b
        .call("Page.captureScreenshot", json!({ "format": "png" }))
        .await
    {
        Ok(shot) => shot,
        Err(e) => return Done::said(false, Failed::from(e).told(limit)),
    };
    let decoded = shot["data"]
        .as_str()
        .and_then(|d| base64::engine::general_purpose::STANDARD.decode(d).ok());
    match decoded {
        Some(png) if png.len() <= MAX_PNG => Done {
            ok: true,
            png: Some(png),
            ..Done::default()
        },
        Some(_) => Done::said(
            false,
            "The screenshot is over 20 MB; make the viewport smaller.",
        ),
        None => Done::said(false, "Chrome gave no screenshot."),
    }
}

fn console(b: &Browser) -> String {
    let mut s = seen(&b.seen);
    let lines: Vec<String> = s.console.drain(..).collect();
    let dropped = std::mem::take(&mut s.dropped);
    if lines.is_empty() {
        return "Nothing was logged.".into();
    }
    let mut text = String::new();
    if dropped > 0 {
        let _ = writeln!(text, "({dropped} earlier lines were dropped.)");
    }
    text.push_str(&lines.join("\n"));
    text
}

async fn eval(b: &Browser, js: &str) -> Said {
    let out = b
        .call(
            "Runtime.evaluate",
            json!({
                "expression": js, "returnByValue": true, "awaitPromise": true,
                "userGesture": true,
            }),
        )
        .await?;
    if let Some(details) = out.get("exceptionDetails") {
        let why = details["exception"]["description"]
            .as_str()
            .or_else(|| details["text"].as_str())
            .unwrap_or("an error");
        return Err(Failed::Said(format!("It threw: {why}")));
    }
    let result = &out["result"];
    Ok(match &result["value"] {
        Value::Null if result["type"] == "undefined" => "undefined".into(),
        Value::String(s) => s.clone(),
        Value::Null if result.get("description").is_some() => result["description"]
            .as_str()
            .unwrap_or_default()
            .to_string(),
        v => serde_json::to_string_pretty(v).unwrap_or_default(),
    })
}

/// A page's text as the bot may see it, without secrets: they go before
/// it's cut, or one the cut goes through would leave its start.
pub(crate) fn shown(text: &str, secrets: &forge_core::redact::Redactor, most: usize) -> String {
    visible(&secrets.redact(text), most)
}

/// A page's text as the bot may see it: at most `most` characters,
/// and every character drawn as nothing, or a control character but a line
/// end or a tab, written out as its code (spec §16.1).
fn visible(text: &str, most: usize) -> String {
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if i == most {
            let _ = write!(out, "\n… (cut: the rest is over {most} characters)");
            break;
        }
        if hides(c) || (c.is_control() && c != '\n' && c != '\t') {
            let _ = write!(out, "\\u{{{:04X}}}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_page_hides_is_written_out_and_long_text_is_cut() {
        assert_eq!(
            visible("ok\u{200B}go\u{1b}[2J\n\tend", MAX_TEXT),
            "ok\\u{200B}go\\u{001B}[2J\n\tend"
        );
        let long = "x".repeat(MAX_TEXT + 10);
        let cut = visible(&long, MAX_TEXT);
        assert!(cut.starts_with(&"x".repeat(MAX_TEXT)) && cut.ends_with("over 40000 characters)"));
        let secret = "s3cr3t-value-of-forge";
        let across = format!("{}{secret}", "x".repeat(MAX_TEXT - 5));
        let secrets = forge_core::redact::Redactor::new([secret.to_string()]);
        assert!(
            !shown(&across, &secrets, MAX_TEXT).contains("s3cr3"),
            "its start is left"
        );
    }

    #[test]
    fn keys_are_sent_as_chrome_expects() {
        let k = |s| key_event(&Key::parse(s).unwrap());
        assert_eq!(
            k("Enter"),
            ("Enter".into(), "Enter".into(), 13, Some("\r".into()))
        );
        assert_eq!(k("a"), ("a".into(), "KeyA".into(), 65, Some("a".into())));
        assert_eq!(k("7").1, "Digit7");
        assert_eq!(k("Tab").3, None);
    }
}
