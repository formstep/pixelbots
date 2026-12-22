//! The browser in a real Chrome, against a site served here. Pages "from
//! outside" are `outside.test`, which only the proxy knows: it sends them
//! to the same site, so whatever reached outside shows in the site's log.

use super::*;
use forge_core::browser::browser_words;
use std::net::{IpAddr, Ipv4Addr};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// A PNG of one pixel.
const PIXEL: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

/// The test site: every request it was asked, as `host path`.
struct Site {
    port: u16,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Site {
    async fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&asked);
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let log = Arc::clone(&log);
                tokio::spawn(async move {
                    // Requests for `/keep…` leave the connection open for
                    // the next.
                    loop {
                        let mut head = Vec::new();
                        let mut byte = [0u8; 1];
                        while !head.ends_with(b"\r\n\r\n") && head.len() < 16 * 1024 {
                            if stream.read(&mut byte).await.unwrap_or(0) == 0 {
                                return;
                            }
                            head.push(byte[0]);
                        }
                        let head = String::from_utf8_lossy(&head).to_string();
                        let path = head.split(' ').nth(1).unwrap_or("/").to_string();
                        let host = head
                            .lines()
                            .find_map(|l| {
                                l.strip_prefix("Host: ")
                                    .or_else(|| l.strip_prefix("host: "))
                            })
                            .unwrap_or("")
                            .to_string();
                        log.lock().unwrap().push(format!("{host} {path}"));
                        if path == "/stall" {
                            tokio::time::sleep(Duration::from_secs(30)).await;
                        }
                        let reply = page(&path, port);
                        if stream.write_all(&reply).await.is_err() || !path.starts_with("/keep") {
                            return;
                        }
                    }
                });
            }
        });
        Self { port, asked }
    }

    fn at(&self, path: &str) -> String {
        format!("http://localhost:{}{path}", self.port)
    }

    fn outside(&self, path: &str) -> String {
        format!("http://outside.test:{}{path}", self.port)
    }

    /// What reached `outside.test`, in any case.
    fn reached_outside(&self) -> Vec<String> {
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .filter(|a| a.to_ascii_lowercase().starts_with("outside.test"))
            .cloned()
            .collect()
    }

    /// Whether the site was asked for `path` from this Mac.
    fn served(&self, path: &str) -> bool {
        let asked = self.asked.lock().unwrap();
        asked
            .iter()
            .any(|a| a.starts_with("localhost") && a.ends_with(&format!(" {path}")))
    }
}

fn page(path: &str, port: u16) -> Vec<u8> {
    let out = format!("http://outside.test:{port}");
    let html = |body: String| ("200 OK", "text/html", body.into_bytes(), String::new());
    let (status, kind, body, extra) = match path {
        "/" => html(
            r#"<title>Home</title><h1>Hello</h1>
<button onclick="document.querySelector('h1').textContent = 'Pressed'; console.log('pressed')">Press me</button>
<input id="name" placeholder="Your name">
<select id="pick"><option>Red</option><option>Blue</option></select>
<a href="/two">Two</a>
<button onclick="alert('hi there')">Alert</button>
<a href="/file.txt" download>Download</a>
<script>
document.querySelector('#name').addEventListener('keydown', (e) => {
  if (e.key === 'Enter') console.log('enter ' + e.target.value);
});
</script>"#
                .into(),
        ),
        "/two" => html("<title>Two</title><p>Second page</p>".into()),
        "/leave" => html(
            "<title>Leave</title><button>Touch</button><script>\
             addEventListener('beforeunload', (e) => { e.preventDefault(); e.returnValue = ''; });\
             </script>"
                .into(),
        ),
        "/outside" => html(format!(
            r#"<title>Mixed</title><img src="{out}/img.png">
<script>
fetch('{out}/data').catch(() => {{}});
navigator.sendBeacon('{out}/beacon', 'x');
try {{ new WebSocket('ws://outside.test:{port}/ws'); }} catch (e) {{}}
new Worker('/worker.js');
</script>"#
        )),
        "/sw" => html(
            "<title>SW</title><script>navigator.serviceWorker.register('/sw.js')</script>".into(),
        ),
        "/worker.js" => (
            "200 OK",
            "text/javascript",
            format!("fetch('{out}/from-worker').catch(() => {{}});").into_bytes(),
            String::new(),
        ),
        "/sw.js" => (
            "200 OK",
            "text/javascript",
            format!(
                "self.addEventListener('install', (e) => e.waitUntil(fetch('{out}/from-sw').catch(() => {{}})));"
            )
            .into_bytes(),
            String::new(),
        ),
        "/redirect" => ("302 Found", "text/plain", Vec::new(), format!("Location: {out}/two\r\n")),
        keep if keep.starts_with("/keep") => (
            "200 OK",
            "text/plain",
            b"kept".to_vec(),
            "Access-Control-Allow-Origin: *\r\n".into(),
        ),
        "/img.png" | "/favicon.ico" => ("200 OK", "image/png", PIXEL.to_vec(), String::new()),
        "/file.txt" => (
            "200 OK",
            "text/plain",
            b"downloaded".to_vec(),
            "Content-Disposition: attachment; filename=\"file.txt\"\r\n".into(),
        ),
        _ => ("404 Not Found", "text/plain", Vec::new(), String::new()),
    };
    let connection = if path.starts_with("/keep") {
        "keep-alive"
    } else {
        "close"
    };
    let mut reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{extra}Connection: {connection}\r\n\r\n",
        body.len()
    )
    .into_bytes();
    reply.extend(body);
    reply
}

/// Runs' browsers, as forged keeps them, with `outside.test` on this Mac.
struct Runs {
    browsers: Browsers,
    cfg: BrowserConfig,
    home: tempfile::TempDir,
    stop: CancellationToken,
}

impl Runs {
    fn new() -> Self {
        let cfg = BrowserConfig {
            chrome: None,
            resolve: vec![("outside.test".into(), IpAddr::V4(Ipv4Addr::LOCALHOST))],
        };
        Self {
            browsers: Browsers::default(),
            cfg,
            home: tempfile::tempdir().unwrap(),
            stop: CancellationToken::new(),
        }
    }

    fn folder(&self, run: &str) -> PathBuf {
        self.home.path().join(run)
    }

    /// Run `forge browser <words>` as `run`.
    async fn go(&self, run: &str, words: &str, tainted: bool) -> Done {
        self.within(run, words, tainted, Duration::from_secs(60))
            .await
    }

    /// Like [`Runs::go`], given at most `limit`.
    async fn within(&self, run: &str, words: &str, tainted: bool, limit: Duration) -> Done {
        let line = forge_core::command::parse(&format!("forge browser {words}")).unwrap();
        let command =
            BrowserCommand::parse(browser_words(&line.segments[0].words).unwrap()).unwrap();
        let profile = self.folder(run);
        let order = Order {
            run_id: run,
            profile: &profile,
            command: &command,
            tainted,
            secrets: &forge_core::redact::Redactor::default(),
            limit,
            stop: &self.stop,
        };
        self.browsers.run(&self.cfg, order).await
    }

    /// Like [`Runs::go`], for a command that must work.
    async fn ok(&self, run: &str, words: &str, tainted: bool) -> Done {
        let done = self.go(run, words, tainted).await;
        assert!(done.ok, "`forge browser {words}`: {}", done.text);
        done
    }

    /// The hosts outside this Mac `run`'s page reached for, `words` and
    /// what the page does after it: commands go on until one tells of any,
    /// for at most 10 s.
    async fn outside_after(&self, run: &str, words: &str) -> BTreeSet<String> {
        let mut hosts = self.go(run, words, false).await.outside;
        for _ in 0..100 {
            if !hosts.is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            hosts.extend(self.ok(run, "console", false).await.outside);
        }
        hosts
    }
}

/// A ref the snapshot gave the line that starts with `starts`.
fn ref_of(snapshot: &str, starts: &str) -> String {
    let line = snapshot
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with(starts))
        .unwrap_or_else(|| panic!("no `{starts}` in:\n{snapshot}"));
    let at = line.rfind("[@e").unwrap();
    line[at + 1..line.len() - 1].to_string()
}

/// Wait until `done` holds, for at most 10 s.
async fn until(what: &str, done: impl Fn() -> bool) {
    for _ in 0..200 {
        if done() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{what} didn't happen");
}

fn outside_test() -> BTreeSet<String> {
    BTreeSet::from(["outside.test".to_string()])
}

/// The ways a page asks for something outside this Mac beyond plain
/// subresources: an address in another case, a `\` Chrome reads as `/`,
/// a user name before the host, and popups.
fn odd_ways(site: &Site) -> Vec<String> {
    let port = site.port;
    [
        format!("fetch('http://OUTSIDE.TEST:{port}/upper').catch(() => {{}})"),
        // Four `\` on the line are two in the script and one in the address.
        format!("fetch('http://outside.test\\\\\\\\@localhost:{port}/back').catch(() => {{}})"),
        format!("location.href = 'http://localhost@outside.test:{port}/user'"),
        format!("window.open('http://outside.test:{port}/two')"),
        // A popup from this Mac whose page loads from outside.
        "window.open('/outside')".to_string(),
    ]
    .into_iter()
    .map(|js| format!("eval \"{js}; 'asked'\""))
    .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bot_reads_and_drives_a_page_on_this_mac() {
    let site = Site::start().await;
    let runs = Runs::new();
    // The run's first command starts its browser, empty.
    assert_eq!(
        runs.ok("r1", "viewport 800x600", false).await.text,
        "The viewport is 800x600."
    );
    let empty = runs.go("r1", "snapshot", false).await;
    assert!(!empty.ok && empty.text == NO_PAGE, "{}", empty.text);

    let opened = runs
        .ok("r1", &format!("goto {}", site.at("/")), false)
        .await;
    assert_eq!(opened.text, format!("Opened {} (Home).", site.at("/")));
    assert!(opened.outside.is_empty());

    let snap = runs.ok("r1", "snapshot", false).await.text;
    assert!(
        snap.starts_with(&format!("page \"Home\" at {}", site.at("/"))),
        "{snap}"
    );
    assert!(snap.contains("heading 1 \"Hello\""), "{snap}");
    let press = ref_of(&snap, "button \"Press me\"");
    let name = ref_of(&snap, "textbox \"Your name\"");
    let pick = ref_of(&snap, "combobox");
    let alert = ref_of(&snap, "button \"Alert\"");
    // The same element keeps its ref.
    assert_eq!(
        ref_of(
            &runs.ok("r1", "snapshot", false).await.text,
            "button \"Press me\""
        ),
        press
    );

    assert_eq!(
        runs.ok("r1", &format!("click {press}"), false).await.text,
        format!("Clicked {press}.")
    );
    runs.ok("r1", &format!("fill {name} 'Ada Lovelace'"), false)
        .await;
    runs.ok("r1", "press Enter", false).await;
    assert_eq!(
        runs.ok("r1", &format!("fill {pick} Blue"), false)
            .await
            .text,
        format!("Chose \"Blue\" in {pick}.")
    );
    runs.ok("r1", &format!("click {alert}"), false).await;
    let snap = runs.ok("r1", "snapshot", false).await.text;
    assert!(snap.contains("heading 1 \"Pressed\""), "{snap}");
    assert!(snap.contains("value=\"Ada Lovelace\""), "{snap}");
    assert!(snap.contains("value=\"Blue\""), "{snap}");

    let console = runs.ok("r1", "console", false).await.text;
    assert_eq!(
        console,
        "log: pressed\nlog: enter Ada Lovelace\nalert dismissed: hi there"
    );
    assert_eq!(
        runs.ok("r1", "console", false).await.text,
        "Nothing was logged."
    );

    let eval = runs
        .ok("r1", "eval 'document.title + \" \" + (1 + 1)'", false)
        .await;
    assert_eq!(eval.text, "Home 2");
    let thrown = runs.go("r1", "eval 'nope()'", false).await;
    assert!(
        !thrown.ok && thrown.text.starts_with("It threw: ReferenceError"),
        "{}",
        thrown.text
    );

    // Two widths, as a PNG of each.
    for (width, height) in [(375, 812), (1280, 800)] {
        runs.ok("r1", &format!("viewport {width}x{height}"), false)
            .await;
        let shot = runs.ok("r1", "screenshot shot.png", false).await;
        let png = shot.png.unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        let edge = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!((edge(16), edge(20)), (width, height));
    }

    // A ref from a page that's gone isn't another page's element.
    let link = ref_of(&snap, "link \"Two\"");
    let moved = runs.ok("r1", &format!("click {link}"), false).await;
    assert_eq!(
        moved.text,
        format!("Clicked {link}. The page is now {} (Two).", site.at("/two"))
    );
    let stale = runs.go("r1", &format!("click {press}"), false).await;
    assert!(!stale.ok, "{}", stale.text);

    // A page that asks to stay is left anyway.
    runs.ok("r1", &format!("goto {}", site.at("/leave")), false)
        .await;
    let touch = ref_of(
        &runs.ok("r1", "snapshot", false).await.text,
        "button \"Touch\"",
    );
    runs.ok("r1", &format!("click {touch}"), false).await;
    let left = runs
        .ok("r1", &format!("goto {}", site.at("/two")), false)
        .await;
    assert_eq!(left.text, format!("Opened {} (Two).", site.at("/two")));
    assert!(site.reached_outside().is_empty());
}

/// What a page and its workers load from outside this Mac is what the run
/// read: it comes back with the result, and from then on the browser
/// reaches only this Mac.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_a_page_loads_from_outside_taints_the_run_and_closes_the_browser() {
    let site = Site::start().await;
    let runs = Runs::new();
    let outside = runs
        .outside_after("r1", &format!("goto {}", site.at("/outside")))
        .await;
    assert_eq!(outside, outside_test());
    until("the image from outside", || {
        site.reached_outside()
            .iter()
            .any(|r| r.ends_with("/img.png"))
    })
    .await;

    // Closed now: a reload reaches nothing outside.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let before = site.reached_outside().len();
    let again = runs
        .ok("r1", &format!("goto {}", site.at("/outside")), false)
        .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let later = runs.ok("r1", "console", false).await;
    assert_eq!(
        site.reached_outside().len(),
        before,
        "{:?}",
        site.reached_outside()
    );
    assert!(again.outside.is_empty() && later.outside.is_empty());
    let told = format!("{}{}", again.text, later.text);
    assert!(
        told.contains("Forge kept the page from reaching outside.test"),
        "{told}"
    );
}

/// Every way a page can name a host outside this Mac taints a clean run:
/// opened directly, in another case, around a `\`, after a user name, or
/// in a popup.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn every_way_a_page_names_outside_taints_a_clean_run() {
    let site = Site::start().await;
    let runs = Runs::new();
    let direct = runs
        .ok("direct", &format!("goto {}", site.outside("/two")), false)
        .await;
    assert_eq!(direct.outside, outside_test());
    for (n, way) in odd_ways(&site).iter().enumerate() {
        let run = format!("r{n}");
        runs.ok(&run, &format!("goto {}", site.at("/two")), false)
            .await;
        assert_eq!(runs.outside_after(&run, way).await, outside_test(), "{way}");
    }
}

/// A tainted run's browser reaches only this Mac: not by an image, a
/// fetch, a beacon, a WebSocket, a worker, a service worker, a redirect,
/// an odd address or a popup.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tainted_runs_browser_reaches_nothing_outside_this_mac() {
    let site = Site::start().await;
    let runs = Runs::new();
    let done = runs
        .ok("r1", &format!("goto {}", site.at("/outside")), true)
        .await;
    assert!(done.outside.is_empty());
    until("the worker, from this Mac", || site.served("/worker.js")).await;

    runs.ok("r1", &format!("goto {}", site.at("/sw")), true)
        .await;
    let ready = runs
        .ok(
            "r1",
            "eval 'navigator.serviceWorker.ready.then(() => new Promise((r) => setTimeout(r, 1000))).then(() => \"ready\")'",
            true,
        )
        .await;
    assert!(ready.text.starts_with("ready"), "{}", ready.text);
    assert!(site.served("/sw.js"));

    let redirected = runs
        .go("r1", &format!("goto {}", site.at("/redirect")), true)
        .await;
    assert!(!redirected.ok, "{}", redirected.text);

    for way in odd_ways(&site) {
        runs.ok("r1", &format!("goto {}", site.at("/two")), true)
            .await;
        runs.ok("r1", &way, true).await;
    }
    tokio::time::sleep(Duration::from_millis(1500)).await;
    runs.ok("r1", "console", true).await;
    assert!(
        site.reached_outside().is_empty(),
        "{:?}",
        site.reached_outside()
    );

    // A page you allowed it to open loads; then it's closed again.
    let opened = runs
        .ok("r1", &format!("goto {}", site.outside("/two")), true)
        .await;
    assert_eq!(
        opened.text,
        format!("Opened {} (Two).", site.outside("/two"))
    );
    let page = format!("outside.test:{} /two", site.port);
    assert!(
        site.reached_outside().contains(&page),
        "{:?}",
        site.reached_outside()
    );
    let fetched = runs
        .ok(
            "r1",
            "eval 'fetch(\"/data\").then(() => \"got it\", () => \"refused\")'",
            true,
        )
        .await;
    assert!(fetched.text.starts_with("refused"), "{}", fetched.text);
    assert!(!site.reached_outside().iter().any(|r| r.ends_with("/data")));
}

/// What the page reached by the time a command's result is made is in
/// that result: the image a page loaded with, and what a script fetched.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_a_page_reached_is_in_the_result_that_could_carry_it() {
    let site = Site::start().await;
    let runs = Runs::new();
    let loaded = runs
        .ok("r1", &format!("goto {}", site.at("/outside")), false)
        .await;
    assert_eq!(loaded.outside, outside_test());
    runs.ok("r2", &format!("goto {}", site.at("/two")), false)
        .await;
    let fetch = format!(
        "eval 'fetch(\"{}\").then((r) => r.text())'",
        site.outside("/keep/a")
    );
    let fetched = runs.ok("r2", &fetch, false).await;
    assert!(fetched.text.starts_with("kept"), "{}", fetched.text);
    assert_eq!(fetched.outside, outside_test());
}

/// Chrome's own connections, to its update, sign-in and search services,
/// never count as the page's: a page on this Mac taints nothing, however
/// long its browser is up.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_on_this_mac_taints_nothing_however_long_it_is_open() {
    let site = Site::start().await;
    let runs = Runs::new();
    let opened = runs
        .ok("r1", &format!("goto {}", site.at("/")), false)
        .await;
    assert!(opened.outside.is_empty(), "{:?}", opened.outside);
    tokio::time::sleep(Duration::from_secs(6)).await;
    let later = runs.ok("r1", "console", false).await;
    assert!(later.outside.is_empty(), "{:?}", later.outside);
}

/// A connection the page opened outside while the run was clean, kept
/// alive for the next request, is cut once the result tainted the run.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_connection_kept_open_outside_is_cut_once_the_run_is_tainted() {
    let site = Site::start().await;
    let runs = Runs::new();
    runs.ok("r1", &format!("goto {}", site.at("/two")), false)
        .await;
    let fetch = |path: &str| {
        format!(
            "eval 'fetch(\"{}\").then((r) => r.text(), () => \"refused\")'",
            site.outside(path)
        )
    };
    let first = runs.ok("r1", &fetch("/keep/1"), false).await;
    assert!(first.text.starts_with("kept"), "{}", first.text);
    assert_eq!(first.outside, outside_test());
    let second = runs.ok("r1", &fetch("/keep/2"), true).await;
    assert!(second.text.starts_with("refused"), "{}", second.text);
    assert!(
        !site
            .reached_outside()
            .iter()
            .any(|r| r.ends_with("/keep/2")),
        "{:?}",
        site.reached_outside()
    );
}

/// A run tainted by something else it read closes its browser then, not
/// at its next browser command: what the page does meanwhile reaches only
/// this Mac.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_run_tainted_elsewhere_closes_its_browser_at_once() {
    let site = Site::start().await;
    let runs = Runs::new();
    runs.ok("r1", &format!("goto {}", site.at("/two")), false)
        .await;
    // The page says on this Mac when it has tried the outside.
    let later = format!(
        "eval 'setTimeout(() => fetch(\"{}\").catch(() => {{}}).then(() => fetch(\"{}\")), 1000); \"set\"'",
        site.outside("/keep/later"),
        site.at("/tried")
    );
    let set = runs.ok("r1", &later, false).await;
    assert!(
        set.text.starts_with("set") && set.outside.is_empty(),
        "{}",
        set.text
    );
    runs.browsers.taint("r1");
    until("the page's try", || site.served("/tried")).await;
    assert!(
        site.reached_outside().is_empty(),
        "{:?}",
        site.reached_outside()
    );
    let told = runs.ok("r1", "console", true).await;
    assert!(told.outside.is_empty());
    assert!(
        told.text
            .contains("Forge kept the page from reaching outside.test"),
        "{}",
        told.text
    );
}

/// A Chrome that never answers fails to start once `START` is up, saying
/// which call got no reply.
#[tokio::test(start_paused = true)]
async fn a_chrome_that_never_answers_fails_to_start_in_its_time() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let silent = dir.path().join("chrome");
    std::fs::write(&silent, "#!/bin/sh\nexec sleep 600\n").unwrap();
    std::fs::set_permissions(&silent, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cfg = BrowserConfig {
        chrome: Some(silent),
        resolve: Vec::new(),
    };
    let started = Instant::now();
    let failed = Browser::start(&cfg, &dir.path().join("profile"), Arc::default())
        .await
        .err();
    assert_eq!(
        failed.as_deref(),
        Some("Chrome gave no reply to Browser.getVersion in 30s as it started")
    );
    assert!(started.elapsed() < START + Duration::from_secs(1));
}

/// A `goto` you allowed that runs out of time says which call to Chrome
/// got no reply, and leaves its host closed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_goto_that_runs_out_of_time_leaves_nothing_open() {
    let site = Site::start().await;
    let runs = Runs::new();
    let stalled = runs
        .within(
            "r1",
            &format!("goto {}", site.outside("/stall")),
            true,
            Duration::from_secs(2),
        )
        .await;
    assert!(
        !stalled.ok
            && stalled.text.starts_with(
                "The browser didn't finish within 2s. Chrome gave no reply to Page.navigate in "
            ),
        "{}",
        stalled.text
    );
    runs.ok("r1", &format!("goto {}", site.at("/two")), true)
        .await;
    let fetched = runs
        .ok(
            "r1",
            &format!(
                "eval 'fetch(\"{}\").then(() => \"got it\", () => \"refused\")'",
                site.outside("/data")
            ),
            true,
        )
        .await;
    assert!(fetched.text.starts_with("refused"), "{}", fetched.text);
    assert_eq!(
        site.reached_outside(),
        [format!("outside.test:{} /stall", site.port)]
    );
}

/// In a clean run, a service worker's requests are the page's too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_service_workers_requests_taint_the_run() {
    let site = Site::start().await;
    let runs = Runs::new();
    // The worker may fetch before the page has loaded, and `goto` tells of
    // it then: a run is told of a host once.
    let goto = format!("goto {}", site.at("/sw"));
    assert_eq!(runs.outside_after("r1", &goto).await, outside_test());
    until("the service worker's fetch", || {
        site.reached_outside()
            .iter()
            .any(|r| r.ends_with("/from-sw"))
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_browser_belongs_to_its_run_and_ends_with_it() {
    let site = Site::start().await;
    let runs = Runs::new();
    runs.ok("r1", &format!("goto {}", site.at("/")), false)
        .await;
    runs.ok("r2", &format!("goto {}", site.at("/two")), false)
        .await;
    let profile = runs.folder("r1");
    assert!(profile.is_dir());
    assert!(
        runs.ok("r2", "snapshot", false)
            .await
            .text
            .contains("Second page")
    );
    assert!(
        runs.ok("r1", "snapshot", false)
            .await
            .text
            .contains("Hello")
    );

    // Nothing is downloaded.
    let snap = runs.ok("r1", "snapshot", false).await.text;
    runs.ok(
        "r1",
        &format!("click {}", ref_of(&snap, "link \"Download\"")),
        false,
    )
    .await;
    until("the download asked for", || site.served("/file.txt")).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let console = runs.ok("r1", "console", false).await.text;
    assert!(
        console.contains("Forge refused a download of `file.txt`."),
        "{console}"
    );
    assert!(!console.contains("A download finished"), "{console}");
    let downloaded = walk(&profile)
        .into_iter()
        .filter(|p| p.ends_with("file.txt"))
        .count();
    assert_eq!(downloaded, 0);

    runs.browsers.close("r1").await;
    assert!(!profile.exists(), "its profile goes with it");
    assert!(
        runs.ok("r2", "snapshot", false)
            .await
            .text
            .contains("Second page")
    );
    let gone = runs.go("r1", "snapshot", false).await;
    assert_eq!(gone.text, NO_PAGE);
    runs.browsers.close_all().await;
    assert!(!runs.folder("r1").exists() && !runs.folder("r2").exists());
}

/// A browser that ends while a command runs still tells what its page
/// reached: the run is tainted by it, as its gate is closed by it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_browser_that_ends_in_a_command_still_tells_what_it_reached() {
    let site = Site::start().await;
    let runs = Runs::new();
    runs.ok("r1", &format!("goto {}", site.at("/two")), false)
        .await;
    let forever = format!(
        "eval 'fetch(\"{}\").catch(() => {{}}).then(() => new Promise(() => {{}}))'",
        site.outside("/reached")
    );
    let killed = async {
        until("the fetch", || !site.reached_outside().is_empty()).await;
        // Its processes, and only its: they name its own profile folder.
        let profile = runs.folder("r1");
        let kill = tokio::process::Command::new("pkill")
            .args(["-9", "-f"])
            .arg(&profile)
            .status();
        assert!(kill.await.unwrap().success(), "Chrome was killed");
    };
    let (done, ()) = tokio::join!(runs.go("r1", &forever, false), killed);
    assert!(!done.ok, "{}", done.text);
    assert!(done.text.contains("to start again"), "{}", done.text);
    assert_eq!(done.outside, outside_test());
}

/// A browser that ended between commands says so at the next one at once,
/// rather than as its time runs out, and the one after starts another.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_browser_that_ended_between_commands_says_so_at_once() {
    let site = Site::start().await;
    let runs = Runs::new();
    runs.ok("r1", &format!("goto {}", site.at("/two")), false)
        .await;
    let kill = tokio::process::Command::new("pkill")
        .args(["-9", "-f"])
        .arg(runs.folder("r1"))
        .status();
    assert!(kill.await.unwrap().success(), "Chrome was killed");
    // Gone before the next command, not during it.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let limit = Duration::from_secs(20);
    let started = std::time::Instant::now();
    let done = runs.within("r1", "snapshot", false, limit).await;
    assert!(started.elapsed() < limit / 2, "{:?}", started.elapsed());
    assert!(done.text.contains("to start again"), "{}", done.text);
    runs.ok("r1", &format!("goto {}", site.at("/two")), false)
        .await;
}

/// Chrome is driven over a pipe: when forged's end closes, however forged
/// ended, Chrome ends too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chrome_ends_when_its_pipe_closes() {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let chrome = chrome::find(None, home.as_deref()).expect("Chrome is installed");
    let profile = tempfile::tempdir().unwrap();
    let proxy = proxy::Proxy::start(Arc::default(), Vec::new()).unwrap();
    let mut started = chrome::start(&chrome, profile.path(), proxy.own_port()).unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(started.child.try_wait().unwrap().is_none(), "Chrome runs");
    drop(started.to);
    drop(started.from);
    let ended = tokio::time::timeout(Duration::from_secs(15), started.child.wait()).await;
    assert!(ended.is_ok(), "Chrome went on without its pipe");
}

fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() && !path.is_symlink() {
            found.extend(walk(&path));
        } else {
            found.push(path);
        }
    }
    found
}
