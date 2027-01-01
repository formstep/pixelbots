//! `pixelbots browser` (spec §11, ADRs 7 and 37): the commands a bot browses
//! with, read from the words of its command line, and which pages are the
//! project's own.
//!
//! A bot's line that runs `pixelbots browser …` runs nothing else: forged runs
//! it itself, never a program found on `PATH`. A page is the project's own
//! when its host is `localhost` or a loopback address; any other page is
//! external content (spec §16.1). The test here is only the first one:
//! where forged decides what the browser may reach, it looks again at the
//! address Chrome itself connects to.

mod chrome;
mod sites;
mod step;

pub use chrome::ChromeCommand;
pub use sites::Sites;
pub use step::{Act, Step};

use std::fmt;

/// The built-in `browser` skill (spec §11): a bot that lists `browser`
/// among its skills reads it unless its factory has a `skills/browser` of
/// its own.
pub const SKILL: &str = include_str!("browser/SKILL.md");

/// The text of a skill built into Forge, by its id.
pub fn builtin_skill(id: &str) -> Option<&'static str> {
    (id == "browser").then_some(SKILL)
}

/// The longest text `fill` types or `eval` runs, in bytes.
pub const MAX_TEXT: usize = 64 * 1024;
/// The smallest and largest a viewport's side may be, in pixels.
pub const VIEWPORT: std::ops::RangeInclusive<u32> = 100..=4096;

/// The most pages one `read` names.
pub const MAX_READ: usize = 10;

/// What a `pixelbots browser` line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserLine {
    /// Something in the run's own browser.
    Own(BrowserCommand),
    /// Pages of sites you let the reader open, read in a Chrome of yours
    /// (ADR 37).
    Read(Vec<PageUrl>),
    /// Something in a tab of the run's own in that Chrome (ADR 43).
    Chrome(ChromeCommand),
}

impl BrowserLine {
    /// What `words`, the ones after `pixelbots browser`, ask for.
    pub fn parse(words: &[String]) -> Result<Self, BrowserError> {
        match words {
            [read, urls @ ..] if read == "read" => pages_to_read(urls).map(Self::Read),
            [chrome, words @ ..] if chrome == "chrome" => {
                ChromeCommand::parse(words).map(Self::Chrome)
            }
            _ => BrowserCommand::parse(words).map(Self::Own),
        }
    }

    /// Whether it opens a page outside this Mac that you haven't settled
    /// yet. The reader's Chrome has your sign-ins, so whatever it opens
    /// counts as outside, except on one of the `sites` where you let bots
    /// act: your switch there is the answer. A click or a text goes nowhere
    /// else: it's refused on every other site.
    pub fn opens_outside(&self, sites: &Sites) -> bool {
        match self {
            Self::Own(BrowserCommand::Step(Step::Goto(url))) => !url.is_local(),
            Self::Read(_) => true,
            Self::Chrome(ChromeCommand::Step(Step::Goto(url))) => !sites.may_act(url),
            Self::Own(_) | Self::Chrome(_) => false,
        }
    }

    /// The workspace file it writes, if it writes one.
    pub fn writes(&self) -> Option<&str> {
        match self {
            Self::Own(command) => command.writes(),
            Self::Read(_) | Self::Chrome(_) => None,
        }
    }
}

/// The addresses a `read` names. The reader opens `https` ones only.
fn pages_to_read(words: &[String]) -> Result<Vec<PageUrl>, BrowserError> {
    if words.is_empty() || words.len() > MAX_READ {
        return Err(BrowserError::Usage {
            command: "read".into(),
            wants: "one to 10 addresses",
        });
    }
    let pages = words.iter().map(|word| PageUrl::parse_https(word));
    Ok(pages.collect::<Result<_, _>>()?)
}

/// One command for the run's own browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BrowserCommand {
    Step(Step),
    Viewport {
        width: u32,
        height: u32,
    },
    /// A PNG of what the viewport shows, written to a workspace path.
    Screenshot(String),
    /// What the page logged since the last time.
    Console,
    /// Run JavaScript in the page; its value is the result.
    Eval(String),
}

/// Why words aren't a `pixelbots browser` command.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BrowserError {
    #[error(
        "`pixelbots browser` needs a command: goto, snapshot, click, fill, press, viewport, \
         screenshot, console, eval, read or chrome"
    )]
    Missing,
    #[error(
        "`pixelbots browser {0}` isn't a command; they are goto, snapshot, click, fill, press, \
         viewport, screenshot, console, eval, read and chrome"
    )]
    Unknown(String),
    #[error(
        "`pixelbots browser chrome {0}` isn't a command; they are goto, snapshot, click, fill, press \
         and close"
    )]
    NotInChrome(String),
    #[error("`pixelbots browser {command}` takes {wants}")]
    Usage {
        command: String,
        wants: &'static str,
    },
    #[error("`{0}` isn't an element: use a ref a snapshot gave, like `@e3`")]
    BadRef(String),
    #[error(
        "`{0}` isn't a key: name one (Enter, Tab, Escape, Backspace, Delete, Space, ArrowUp, \
         ArrowDown, ArrowLeft, ArrowRight, Home, End, PageUp, PageDown) or give one character"
    )]
    BadKey(String),
    #[error("`{0}` isn't a viewport: give `<width>x<height>`, each 100 to 4096 pixels")]
    BadViewport(String),
    #[error("a screenshot is a PNG: give a path that ends in `.png`")]
    NotPng,
    #[error("the text is over {MAX_TEXT} bytes")]
    TooLong,
    #[error("{0}")]
    Url(#[from] UrlError),
}

/// Why an address can't be opened.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UrlError {
    #[error("`{0}` isn't a web address: it starts with `http://` or `https://`")]
    Scheme(String),
    #[error("`{0}` has no host")]
    NoHost(String),
    #[error(
        "`{0}` has a name or password before its host; the browser opens addresses without one"
    )]
    UserInfo(String),
    #[error("`{0}` has a character a web address can't (a space, `\\` or a control character)")]
    Character(String),
    #[error("`{0}`'s host isn't plain ASCII; write it as its `xn--` form")]
    NotAscii(String),
    #[error("`{0}`'s port isn't one: give a number up to 65535")]
    Port(String),
    #[error("`{0}`'s host has a character no host has")]
    Host(String),
    #[error("`{0}` isn't an `https` address, and the Pixelbots extension opens no other")]
    NotHttps(String),
}

impl BrowserCommand {
    /// The command in `words`, the ones after `pixelbots browser`.
    pub fn parse(words: &[String]) -> Result<Self, BrowserError> {
        let (command, rest) = words.split_first().ok_or(BrowserError::Missing)?;
        if let Some(step) = Step::parse("", command, rest) {
            return step.map(Self::Step);
        }
        let usage = |wants| BrowserError::Usage {
            command: command.clone(),
            wants,
        };
        let one = |wants| match rest {
            [only] => Ok(only.as_str()),
            _ => Err(usage(wants)),
        };
        Ok(match command.as_str() {
            "viewport" => {
                let size = one("a size, like `1280x800`")?;
                let (width, height) = viewport(size)?;
                Self::Viewport { width, height }
            }
            "screenshot" => {
                let path = one("the path of a `.png` in the workspace")?;
                let png = std::path::Path::new(path)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("png"));
                if !png {
                    return Err(BrowserError::NotPng);
                }
                Self::Screenshot(path.to_string())
            }
            "console" if rest.is_empty() => Self::Console,
            "console" => return Err(usage("nothing more")),
            "eval" if rest.is_empty() => return Err(usage("the JavaScript to run")),
            "eval" => Self::Eval(bounded(rest.join(" "))?),
            other => return Err(BrowserError::Unknown(other.into())),
        })
    }

    /// The workspace file it writes, if it writes one.
    pub fn writes(&self) -> Option<&str> {
        match self {
            Self::Screenshot(path) => Some(path),
            _ => None,
        }
    }
}

/// The public CLI and its original installed name. An exact match is
/// required for a built-in command, even on a case-insensitive disk.
pub(crate) fn is_cli(name: &str) -> bool {
    matches!(name, "pixelbots" | "forge")
}

/// Whether `argv` runs our CLI, its compatibility name or the service.
///
/// By any path, in any case (a Mac's disk doesn't tell `FORGE` from
/// `forge`). A bot may run only `pixelbots browser …`, which forged runs
/// itself.
pub fn is_forge(argv: &[String]) -> bool {
    argv.first().is_some_and(|program| {
        let name = program.rsplit('/').next().unwrap_or(program);
        is_cli(&name.to_ascii_lowercase()) || name.eq_ignore_ascii_case("forged")
    })
}

/// The words after `pixelbots browser`, if `argv` is that command, spelled so:
/// `forge`, not a path to it.
pub fn browser_words(argv: &[String]) -> Option<&[String]> {
    match argv {
        [forge, browser, rest @ ..] if is_cli(forge) && browser == "browser" => Some(rest),
        _ => None,
    }
}

fn bounded(text: String) -> Result<String, BrowserError> {
    if text.len() > MAX_TEXT {
        return Err(BrowserError::TooLong);
    }
    Ok(text)
}

fn viewport(size: &str) -> Result<(u32, u32), BrowserError> {
    let bad = || BrowserError::BadViewport(size.into());
    let (w, h) = size.split_once('x').ok_or_else(bad)?;
    let pixels = |s: &str| {
        s.parse::<u32>()
            .ok()
            .filter(|n| VIEWPORT.contains(n) && s.bytes().all(|b| b.is_ascii_digit()))
    };
    Ok((pixels(w).ok_or_else(bad)?, pixels(h).ok_or_else(bad)?))
}

/// An element a snapshot named: `@e3`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ElementRef(pub u32);

impl ElementRef {
    pub fn parse(word: &str) -> Result<Self, BrowserError> {
        word.strip_prefix("@e")
            .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|n| n.parse().ok())
            .map(Self)
            .ok_or_else(|| BrowserError::BadRef(word.into()))
    }
}

impl fmt::Display for ElementRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "@e{}", self.0)
    }
}

/// A key `press` sends: a named one, or one character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key(String);

/// The keys `press` knows by name.
const NAMED_KEYS: &[&str] = &[
    "Enter",
    "Tab",
    "Escape",
    "Backspace",
    "Delete",
    "Space",
    "ArrowUp",
    "ArrowDown",
    "ArrowLeft",
    "ArrowRight",
    "Home",
    "End",
    "PageUp",
    "PageDown",
];

impl Key {
    pub fn parse(word: &str) -> Result<Self, BrowserError> {
        let mut chars = word.chars();
        let one = matches!((chars.next(), chars.next()), (Some(c), None) if !c.is_control());
        if one || NAMED_KEYS.contains(&word) {
            Ok(Self(word.into()))
        } else {
            Err(BrowserError::BadKey(word.into()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// An address `goto` opens: `http` or `https`, with no name or password
/// before its host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageUrl {
    text: String,
    /// Lowercase, without its port or brackets.
    host: String,
}

impl PageUrl {
    pub fn parse(text: &str) -> Result<Self, UrlError> {
        if text
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        {
            return Err(UrlError::Character(text.into()));
        }
        let lower = text.to_ascii_lowercase();
        let rest = ["http://", "https://"]
            .iter()
            .find_map(|scheme| lower.strip_prefix(scheme))
            .ok_or_else(|| UrlError::Scheme(text.into()))?;
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if authority.contains('@') {
            return Err(UrlError::UserInfo(text.into()));
        }
        let (host, port) = match authority.strip_prefix('[') {
            Some(v6) => {
                let (inside, after) = v6
                    .split_once(']')
                    .ok_or_else(|| UrlError::NoHost(text.into()))?;
                if !after.is_empty() && !after.starts_with(':') {
                    return Err(UrlError::Host(text.into()));
                }
                (inside, after.strip_prefix(':'))
            }
            None => match authority.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (authority, None),
            },
        };
        let is_port = |p: &str| p.bytes().all(|b| b.is_ascii_digit()) && p.parse::<u16>().is_ok();
        if port.is_some_and(|p| !is_port(p)) {
            return Err(UrlError::Port(text.into()));
        }
        if host.is_empty() {
            return Err(UrlError::NoHost(text.into()));
        }
        if !host.is_ascii() {
            return Err(UrlError::NotAscii(text.into()));
        }
        // Chrome reads others, like `%6c`, as something else, or not at all.
        let v6 = authority.starts_with('[');
        let in_a_host = |b: u8| {
            if v6 {
                b.is_ascii_hexdigit() || matches!(b, b':' | b'.')
            } else {
                b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_')
            }
        };
        if !host.bytes().all(in_a_host) {
            return Err(UrlError::Host(text.into()));
        }
        Ok(Self {
            text: text.into(),
            host: host.into(),
        })
    }

    /// An address the Pixelbots extension may be given: an `https` one.
    pub fn parse_https(text: &str) -> Result<Self, UrlError> {
        let url = Self::parse(text)?;
        let scheme = text.get(..8).unwrap_or_default();
        if scheme.eq_ignore_ascii_case("https://") {
            Ok(url)
        } else {
            Err(UrlError::NotHttps(text.into()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Its host as written, lowercase: `localhost`, `example.com`, `::1`.
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Whether it's on `site`, a host's name, or on a host under it.
    pub fn is_on(&self, site: &str) -> bool {
        self.host
            .strip_suffix(site)
            .is_some_and(|under| under.is_empty() || under.ends_with('.'))
    }

    /// Whether it's plainly the project's own page: its host is
    /// `localhost` or a loopback address, written the usual way. Anything
    /// else counts as outside, even what Chrome would read as loopback.
    pub fn is_local(&self) -> bool {
        is_local_host(&self.host)
    }
}

impl fmt::Display for PageUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Whether `host`, as a browser connects to it, is this Mac: `localhost`,
/// an address in 127.0.0.0/8, or `::1`. A name that merely resolves to
/// loopback (`localhost.example.com`, `foo.localhost`) isn't.
pub fn is_local_host(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    if host == "localhost" {
        return true;
    }
    match host.parse::<std::net::IpAddr>() {
        Ok(ip) => ip.is_loopback(),
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    fn parse(line: &str) -> Result<BrowserCommand, BrowserError> {
        BrowserCommand::parse(&words(line))
    }

    #[test]
    fn each_command_reads_its_words() {
        assert_eq!(parse("snapshot"), Ok(BrowserCommand::Step(Step::Snapshot)));
        assert_eq!(
            parse("click @e3"),
            Ok(BrowserCommand::Step(Step::Act(Act::Click(ElementRef(3)))))
        );
        assert_eq!(
            parse("fill @e1 hello there"),
            Ok(BrowserCommand::Step(Step::Act(Act::Fill {
                target: ElementRef(1),
                text: "hello there".into()
            })))
        );
        assert_eq!(
            parse("viewport 375x812"),
            Ok(BrowserCommand::Viewport {
                width: 375,
                height: 812
            })
        );
        assert_eq!(
            parse("screenshot shots/home.PNG"),
            Ok(BrowserCommand::Screenshot("shots/home.PNG".into()))
        );
        assert_eq!(
            parse("eval document.title"),
            Ok(BrowserCommand::Eval("document.title".into()))
        );
        assert_eq!(parse("press Enter").unwrap(), parse("press Enter").unwrap());
        parse("press a").unwrap();
        let goto = parse("goto http://localhost:3000/a").unwrap();
        assert!(matches!(goto, BrowserCommand::Step(Step::Goto(url)) if url.host() == "localhost"));
        assert_eq!(parse("screenshot a.png").unwrap().writes(), Some("a.png"));
    }

    #[test]
    fn words_that_arent_a_command_are_refused() {
        let refused = [
            "",
            "open http://localhost",
            "snapshot now",
            "click e3",
            "click @e",
            "click @e3x",
            "click @e1 @e2",
            "fill @e1",
            "press Enter Tab",
            "press F13",
            "press enter",
            "viewport 1280",
            "viewport 99x800",
            "viewport 1280x5000",
            "viewport +1280x800",
            "screenshot shot.jpg",
            "screenshot shot",
            "eval",
            "console all",
        ];
        for line in refused {
            let words: Vec<String> = if line.is_empty() {
                Vec::new()
            } else {
                words(line)
            };
            assert!(BrowserCommand::parse(&words).is_err(), "{line}");
        }
        let long = format!("fill @e1 {}", "x".repeat(MAX_TEXT + 1));
        assert_eq!(parse(&long), Err(BrowserError::TooLong));
    }

    #[test]
    fn read_names_one_to_ten_https_addresses() {
        let read = |line: &str| BrowserLine::parse(&words(line));
        let page = |url: &str| PageUrl::parse(url).unwrap();
        assert_eq!(
            read("read https://example.com/a HTTPS://example.com/b"),
            Ok(BrowserLine::Read(vec![
                page("https://example.com/a"),
                page("HTTPS://example.com/b")
            ]))
        );
        let many = |n| format!("read{}", " https://example.com/".repeat(n));
        assert!(matches!(read(&many(MAX_READ)), Ok(BrowserLine::Read(urls)) if urls.len() == 10));
        for refused in ["read", &many(MAX_READ + 1)] {
            assert_eq!(
                read(refused).unwrap_err().to_string(),
                "`pixelbots browser read` takes one to 10 addresses"
            );
        }
        assert_eq!(
            read("read https://example.com/ http://example.com/"),
            Err(UrlError::NotHttps("http://example.com/".into()).into())
        );
        read("read https://me@example.com/").expect_err("a name before the host");
        read("read file:///etc/passwd").expect_err("no web address");
    }

    #[test]
    fn a_page_is_on_a_site_by_its_whole_name() {
        let on = |url: &str| PageUrl::parse(url).unwrap().is_on("example.com");
        assert!(on("https://example.com/") && on("https://Old.Example.com:443/a"));
        for other in [
            "https://notexample.com/",
            "https://example.com.evil.test/",
            "https://evil.test/example.com",
            "https://example.org/",
            "https://com/",
        ] {
            assert!(!on(other), "{other}");
        }
    }

    #[test]
    fn only_a_plain_web_address_is_opened() {
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,hi",
            "chrome://settings",
            "about:blank",
            "localhost:3000",
            "http://",
            "http://:80/",
            "http://localhost@evil.com/",
            "http://user:pw@localhost/",
            "http://evil.com\\@localhost/",
            "http://local host/",
            "http://localhost\n.evil.com/",
            "http://localhost:80a/",
            "http://localhost:/",
            "http://[::1/",
            "http://exämple.com/",
            "http://localhost:65536/",
            "http://localhost:+80/",
            "http://%6cocalhost/",
            "http://a%zz.example.com/",
            "http://a|b.example.com/",
            "http://[::1%en0]/",
            "http://[localhost]/",
            "http://[::1]evil.com/",
            "http://[::1].evil.com:80/",
            // Chrome opens these: without the slashes, and with a tab,
            // which it leaves out.
            "http:localhost",
            "http:/localhost/",
            "http:///evil.com/",
            "http://local\thost/",
            "http://evil.com\t@localhost/",
        ] {
            assert!(PageUrl::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_localhost_and_loopback_are_the_projects_own() {
        for local in [
            "http://localhost",
            "http://localhost:65535/",
            "http://localhost:3000/a?b#c",
            "HTTP://LocalHost:8080",
            "https://127.0.0.1/",
            "http://127.4.5.6:9/",
            "http://[::1]:3000/",
        ] {
            assert!(PageUrl::parse(local).unwrap().is_local(), "{local}");
        }
        for outside in [
            "http://localhost.evil.com/",
            "http://evil.com/localhost",
            "http://evil.com?localhost",
            "http://foo.localhost/",
            "http://localhost./",
            "http://0x7f.1/",
            "http://2130706433/",
            "http://[::ffff:127.0.0.1]/",
            "http://10.0.0.1/",
            "https://example.com/",
        ] {
            let url = PageUrl::parse(outside).unwrap();
            assert!(!url.is_local(), "{outside}");
        }
        assert!(is_local_host("[::1]") && is_local_host("::1"));
        assert!(!is_local_host("0.0.0.0") && !is_local_host("localhost.evil.com"));
    }

    #[test]
    fn only_forge_browser_spelled_so_is_the_browser() {
        let argv = |line: &str| words(line);
        for line in [
            "pixelbots",
            "/opt/bin/PIXELBOTS",
            "./Pixelbots",
            "pixelbots approval resolve 1 once",
        ] {
            assert!(is_forge(&argv(line)), "{line}");
            assert!(browser_words(&argv(line)).is_none());
        }
        assert!(browser_words(&argv("pixelbots browser snapshot")).is_some());
        assert!(browser_words(&argv("/usr/bin/pixelbots browser snapshot")).is_none());
        assert!(browser_words(&argv("Pixelbots browser snapshot")).is_none());
        assert!(browser_words(&argv("forge browser snapshot")).is_some());
        assert!(browser_words(&argv("/usr/local/bin/forge browser snapshot")).is_none());
        assert!(browser_words(&argv("forge say hi")).is_none());
        assert!(browser_words(&argv("FORGE browser snapshot")).is_none());
        for forge in [
            "forge browser snapshot",
            "forge approval resolve 1 team",
            "/opt/homebrew/bin/forge status",
            "./forged mcp",
            "forged",
            "FORGE say hi",
            "/usr/local/bin/Forged",
        ] {
            assert!(is_forge(&argv(forge)), "{forge}");
        }
        assert!(!is_forge(&argv("forgery")) && !is_forge(&argv("cargo forge")));
    }
}
