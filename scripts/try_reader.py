#!/usr/bin/env python3
"""Try the Pixelbots extension in a throwaway Chrome and a throwaway Forge.

    cargo build --bins && python3 scripts/try_reader.py [--shots <folder>] [--hang] [--idle <seconds>]
    python3 scripts/try_reader.py --page <saved.html>    # what a bot gets of a page you saved
    python3 scripts/try_reader.py --steer                # what bots do on a site you switched on, in a minute

Starts a forged with a temporary home, lets `forge chrome-extension install` set the extension up for a
headless Google Chrome with a temporary profile, serves a few pages on this Mac over HTTPS, and
reads them with `forge chrome-extension read`. Checks what comes back, and that Chrome is left as it was: no
tab, no file. Nothing goes to the network: every name leads to this Mac.

The sites are added in the extension's settings, as you do it. The question Chrome then shows is
answered before it's asked, on Chrome's own page for extensions: nobody is here to click it. --shots
writes pictures of the settings page. --hang also waits until your own downloads are kept again, and
reads a page that never lets go, which takes two minutes. --idle waits before the last read, as Chrome stops an extension that does nothing.
"""

import argparse
import base64
import concurrent.futures
import contextlib
import http.server
import json
import os
import pathlib
import shutil
import signal
import ssl
import subprocess
import sys
import tempfile
import threading
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
BIN = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug"
CHROME = os.environ.get("CHROME", "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome")
# Forge leaves eight seconds between two pages of a site, so three take turns.
SITE, SECOND, THIRD, OTHER = "reader.test", "second.test", "third.test", "other.test"
# With --steer: one under SITE that's listed by itself, and one that's added late.
UNDER, LATE = f"mail.{SITE}", "late.test"

ARTICLE = """<!doctype html><title>Which form tool?</title>
<nav><a href="/">Home</a> <a href="#top">Top</a></nav>
<h1>Which form tool?</h1><p>Asked by <a href="/user/ada">ada</a>
<time datetime="2026-12-23T08:00:00Z">2 hours ago</time></p>
<p>I need  one that <b>reminds</b> people.</p><ul><li>cheap</li><li>simple</li></ul>
<table><tr><td>one</td><td>two</td></tr></table>
<p style="display:none">hidden words</p><p style="visibility:hidden">unseen words</p>
<input value="typed words"><textarea>typed area</textarea><script>var scripted = 1</script>
<x-card></x-card><p id="late"></p>
<script>
customElements.define('x-card', class extends HTMLElement {
  connectedCallback() { this.attachShadow({ mode: 'closed' }).innerHTML = '<p>words in a component</p>' }
})
setTimeout(() => { document.getElementById('late').textContent = 'words that came late' }, 1500)
</script>"""


FORM = f"""<!doctype html><title>A form</title><h1>A form</h1>
<form action="/sent" method="post" target="_blank">
<label>Name <input name="name" value="old"></label>
<label>About <textarea name="about"></textarea></label>
<label>When <input name="when" type="date"></label>
<select name="size" aria-label="Size"><option>Small</option><option>Large</option></select>
<label><input type="checkbox" name="news"> News</label>
<label>Secret <input name="secret" type="password"></label>
<label>Card <input name="card" autocomplete="section-pay CC-number" value="4111"></label>
<label>Code <input id="otp-field"></label>
<label>File <input name="file" type="file"></label>
<button>Send it</button></form>
<label>Search <input id="search"></label>
<div id="editor" contenteditable="true" role="textbox" aria-label="Editor">draft</div>
<div contenteditable="true" role="textbox" aria-label="Plain editor">draft</div>
<button id="count">Count</button><button id="off" disabled>Off</button><button id="opens">Opens a window</button>
<button id="away">Goes away</button><button id="talks">Talks</button>
<a href="/arrived" target="_blank">Next page</a> <a href="https://{SECOND}/form">Second site</a> <a href="https://{OTHER}/secret">Other site</a>
<form action="https://{SECOND}/sent" method="post"><button>Send it to the second</button></form>
<p id="said">nothing yet</p>
<script>
const say = (words) => {{ said.textContent = words }}
let counted = 0
document.getElementById('count').onclick = () => say(`counted ${{++counted}}`)
document.getElementById('opens').onclick = () => window.open('https://{OTHER}/window')
document.getElementById('away').onmousedown = () => history.pushState(null, '', '/moved')
document.getElementById('talks').onclick = () => requestAnimationFrame(() => say('drawn'))
// As frameworks do it: the field's own words are what the page heard of, and Enter is the page's.
let heard = ''
search.addEventListener('input', () => {{ heard = search.value }})
search.addEventListener('keydown', (e) => {{ if (e.key === 'Enter') {{ e.preventDefault(); say(`searched ${{heard}}`) }} }})
// An editor that writes its words itself.
editor.addEventListener('beforeinput', (e) => {{ e.preventDefault(); setTimeout(() => {{ editor.textContent = e.data; say('edited') }}) }})
</script>"""


class Pages(http.server.BaseHTTPRequestHandler):
    asked = []
    sent = []
    told = threading.Event()

    def note(self):
        """Keep what the sites were asked; Chrome's own calls to Google end here too."""
        host = self.headers.get("Host", "").split(":")[0]
        if host.endswith((SITE, SECOND, THIRD, OTHER)):
            self.asked.append((self.command, host, self.path))
        return host

    def do_GET(self):
        host = self.note()
        status, headers, body = 200, {"Content-Type": "text/html; charset=utf-8"}, ARTICLE
        if self.path == "/out":
            status, headers = 302, {"Location": f"https://{OTHER}/secret"}
        elif self.path == "/file":
            headers = {"Content-Type": "application/zip", "Content-Disposition": "attachment; filename=a.zip"}
        elif self.path == "/starts-file":
            body = "<title>Starts one</title>its words<script>location = '/file'</script>"
        elif self.path == "/makes-files":
            # One with a name, which another address gives, and one made in the page, again and again.
            body = """<title>Makes files</title>its words<a id="named" download href="/named"></a><a id="made" download="b.txt"></a>
<script>made.href = URL.createObjectURL(new Blob(['x'])); onload = () => { named.click(); setInterval(() => made.click(), 40) }</script>"""
        elif self.path == "/named":
            # It comes when the page that asked for it is long closed.
            time.sleep(12)
            headers = {"Content-Type": "application/zip", "Content-Disposition": "attachment; filename=named.zip"}
        elif self.path == "/data.json":
            headers, body = {"Content-Type": "application/json"}, '"words it fetched"'
        elif self.path == "/fetches":
            # As some frameworks do it: Chrome is told to get it before the script asks.
            body = """<title>Fetches</title><link rel="preload" as="fetch" crossorigin href="/data.json"><p id="said">nothing yet</p>
<script>fetch('/data.json').then((r) => r.json()).then((words) => { said.textContent = words }, () => { said.textContent = 'it failed' })</script>"""
        elif self.path == "/at-once":
            body = "<title>One moment</title>wait<meta http-equiv=refresh content='0; url=/arrived'>"
        elif self.path == "/as-it-loads":
            body = "<title>One moment</title>wait<script>onload = () => setTimeout(() => location.replace('/arrived'))</script>"
        elif self.path == "/moment":
            body = "<title>One moment</title>wait<script>setTimeout(() => location = '/arrived', 300)</script>"
        elif self.path == "/moment-much":
            body = "<title>One moment</title>wait<script>setTimeout(() => location = '/much', 300)</script>"
        elif self.path == "/arrived":
            body = "<title>Arrived</title>the page itself"
        elif self.path.startswith("/slow"):
            time.sleep(15 if self.path == "/slow" else 4)
            body = "<title>Slow</title>slow words"
        elif self.path == "/leaves":
            # It goes on writing until it's told to leave, so it's read until then.
            body = f"""<title>Leaves</title><p id="said">its words</p><script>const writes = setInterval(() => {{ said.textContent += '.' }}, 300)
fetch('/when-told').then(() => {{ clearInterval(writes); said.textContent = 'its words'; location = 'https://{OTHER}/left' }})</script>"""
        elif self.path in ("/goes-second", "/goes-under"):
            # It goes on by itself, once the step that opened it is over.
            to = SECOND if self.path == "/goes-second" else UNDER
            body = f"<title>Goes on</title>its words<script>fetch('/when-told').then(() => location = 'https://{to}/form')</script>"
        elif self.path == "/when-told":
            self.told.wait(30)
        elif self.path == "/redirects-second":
            status, headers = 302, {"Location": f"https://{SECOND}/form"}
        elif self.path == "/hangs":
            body = "<title>Hangs</title>its words<script>onload = () => setTimeout(() => { for (;;); }, 100)</script>"
        elif self.path == "/much":
            # Without words, Chrome shows a page of its own.
            status, body = 429, ""
        elif self.path in ("/form", "/moved"):
            body = FORM
        elif self.path == "/thinks":
            # Some pages write their words only while they're in view.
            body = ("<title>Thinks</title><p id=said>Searching</p><script>const write = () => document.hidden || (said.textContent = 'the answer');"
                    "setTimeout(() => { write(); document.onvisibilitychange = write }, 5000)</script>")
        elif self.path == "/saved":
            body = self.saved.read_text()
        elif host.endswith(OTHER):
            body = "<title>Other</title>words of another site"
        self.send_response(status)
        for name, value in headers.items():
            self.send_header(name, value)
        self.end_headers()
        self.wfile.write(body.encode())

    def do_POST(self):
        words = self.rfile.read(int(self.headers["Content-Length"]))
        if self.note().endswith((SITE, SECOND, THIRD, OTHER)):
            self.sent.append(words.decode())
        self.path = "/arrived"
        self.do_GET()

    do_PUT = do_DELETE = note

    def log_message(self, *_):
        pass


def serve(work):
    """The pages, over HTTPS with a certificate made for now; their port."""
    subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj", f"/CN={SITE}",
                    "-keyout", work / "key.pem", "-out", work / "cert.pem"], check=True, capture_output=True)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Pages)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(work / "cert.pem", work / "key.pem")
    server.socket = context.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server.server_address[1]


class Chrome:
    """A headless Chrome with a profile of its own, driven over a pipe."""

    def __init__(self, profile, port):
        to_read, self.to = os.pipe()
        self.read, from_write = os.pipe()
        command = [CHROME, "--headless=new", f"--user-data-dir={profile}", "--remote-debugging-pipe",
                   "--enable-unsafe-extension-debugging", "--no-first-run", "--no-default-browser-check",
                   "--use-mock-keychain", "--disable-background-networking", "--ignore-certificate-errors",
                   f"--host-resolver-rules=MAP * 127.0.0.1:{port}", "about:blank"]
        shell = f'exec "$@" 3<&{to_read} 4>&{from_write}'
        self.process = subprocess.Popen(["/bin/bash", "-c", shell, "sh", *command], pass_fds=(to_read, from_write),
                                        stderr=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        os.close(to_read)
        os.close(from_write)
        self.calls, self.rest, self.heard = 0, b"", []

    def call(self, method, session=None, **params):
        self.calls += 1
        message = {"id": self.calls, "method": method, "params": params}
        if session:
            message["sessionId"] = session
        os.write(self.to, json.dumps(message).encode() + b"\0")
        while True:
            while b"\0" not in self.rest:
                self.rest += os.read(self.read, 1 << 20)
            one, self.rest = self.rest.split(b"\0", 1)
            reply = json.loads(one)
            if reply.get("id") == self.calls:
                if "error" in reply:
                    raise RuntimeError(f"{method}: {reply['error']}")
                return reply["result"]
            if "method" in reply:
                self.heard.append(reply)

    def until_read(self, url):
        """Wait until the extension reads the page `url`: what it runs in a tab has a world of its own there."""
        end, session = time.time() + 60, None
        while not any(e.get("sessionId") == session and e["method"] == "Runtime.executionContextCreated"
                      and e["params"]["context"]["auxData"]["type"] == "isolated" for e in self.heard):
            assert time.time() < end, (url, self.tabs())
            time.sleep(0.05)
            there = [t["targetId"] for t in self.call("Target.getTargets")["targetInfos"] if t["url"] == url]
            if session is None and there:
                session = self.call("Target.attachToTarget", targetId=there[0], flatten=True)["sessionId"]
                self.call("Runtime.enable", session)

    def tabs(self):
        return [t["url"] for t in self.call("Target.getTargets")["targetInfos"] if t["type"] == "page"]

    @contextlib.contextmanager
    def page(self, url):
        """A tab with `url`, by its session."""
        target = self.call("Target.createTarget", url=url)["targetId"]
        yield self.call("Target.attachToTarget", targetId=target, flatten=True)["sessionId"]
        # Chrome may have closed one that only started a download.
        with contextlib.suppress(RuntimeError):
            self.call("Target.closeTarget", targetId=target)

    def until(self, session, script):
        """Run `script` in a page, as if you had clicked, until it gives something."""
        end = time.time() + 15
        while True:
            said = self.call("Runtime.evaluate", session, expression=script, awaitPromise=True, userGesture=True)
            if said["result"].get("value"):
                return
            assert time.time() < end, (script, said)
            time.sleep(0.2)

    def picture(self, session, file, dark):
        scheme = [{"name": "prefers-color-scheme", "value": "dark" if dark else "light"}]
        self.call("Emulation.setEmulatedMedia", session, features=scheme)
        self.call("Emulation.setDeviceMetricsOverride", session, width=900, height=640, deviceScaleFactor=1, mobile=False)
        time.sleep(2)
        shot = self.call("Page.captureScreenshot", session, format="png")["data"]
        pathlib.Path(file).write_bytes(base64.b64decode(shot))


class Steering:
    """`forge chrome-extension steer`, a line at a time."""

    def __init__(self, env, *options):
        self.process = subprocess.Popen([BIN / "forge", "chrome-extension", "steer", "--json", *options], env=env, text=True,
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)

    def do(self, line):
        self.process.stdin.write(line + "\n")
        self.process.stdin.flush()
        return json.loads(self.process.stdout.readline())

    def ref(self, name):
        """The element whose line in a new snapshot has `name`."""
        [line] = [line for line in self.do("snapshot")["text"].splitlines() if f'"{name}"' in line and "[@e" in line]
        return line.rsplit("[", 1)[1].rstrip("]")

    def refused(self, line, why):
        said = self.do(line)
        assert why and why in said.get("error", ""), (line, said)

    def end(self):
        self.process.stdin.close()
        self.process.wait()


def steering(chrome, env, settings, read, add):
    """What bots do in a tab that stays open: on SITE, which is switched on, and not on SECOND or UNDER."""
    [thinks] = read(f"{THIRD}/thinks", "--settle", "8")
    assert thinks["text"] == "the answer", thinks
    [out] = read(f"{THIRD}/out")
    assert out["sent_on"] == f"https://{OTHER}/secret", out
    print("✓ a page that takes its time is waited for, and where one sends Chrome on to is said")

    own = Steering(env)
    own.refused("snapshot", "there's no page open")
    assert own.do(f"goto https://{SITE}/form")["text"] == f"Opened https://{SITE}/form (A form)."
    own.refused("click " + own.ref("Count"), "bots may read `reader.test` but not click or type there")
    own.refused("press a", "not click or type there")
    [name] = [line for line in own.do("snapshot")["text"].splitlines() if 'textbox "Name"' in line]
    assert "value=(hidden)" in name and "old" not in name, name
    switch = f"document.querySelector('[aria-label=\"Bots may click and type on {SITE}\"]')"

    def turn(on):
        with chrome.page(settings) as page:
            chrome.until(page, f"{switch} && {switch}.checked === {json.dumps(not on)}")
            chrome.until(page, f"{switch}.checked === {json.dumps(on)} || ({switch}.click(), false)")

    turn(True)
    # Forge hears of it with the next thing Chrome says.
    own.do("snapshot")
    print("✓ a site you list is read only, until you switch it on")

    said = lambda: [line for line in own.do("snapshot")["text"].splitlines() if line.startswith("text:")][-1]
    assert own.do("click " + own.ref("Count"))["text"].startswith("Clicked @e")
    assert said() == 'text: "counted 1"', said()
    own.do("click " + own.ref("Talks"))
    assert said() == 'text: "drawn"', said()
    moved = own.do("click " + own.ref("Goes away"))
    assert moved["text"].endswith(f"The page is now https://{SITE}/moved (A form)."), moved
    own.do(f"fill {own.ref('Search')} two words")
    assert own.do("press Enter")["text"] == "Pressed Enter."
    assert said() == 'text: "searched two words"', said()
    for editor in ("Editor", "Plain editor"):
        assert own.do(f"fill {own.ref(editor)} words in it")["text"].startswith("Filled"), editor
    assert said() == 'text: "edited"', said()
    print("✓ it clicks, types and presses keys, and the page hears it as from a person")

    before = own.do("snapshot")["text"]
    assert 'textbox "Name" value="old"' in before and 'textbox "Card" value=(hidden)' in before and "4111" not in before, before
    own.refused("fill " + own.ref("Secret") + " hunter2", "a password or a payment card")
    own.refused("fill " + own.ref("Card") + " 4242", "a password or a payment card")
    own.do("click " + own.ref("Secret"))
    own.refused("press a", "a password or a payment card")
    own.refused("press Backspace", "a password or a payment card")
    own.refused("fill " + own.ref("Code") + " 123456", "a password or a payment card")
    own.refused("click " + own.ref("File"), "picks a file")
    own.refused("fill " + own.ref("Count") + " x", "doesn’t take text")
    own.refused("fill " + own.ref("Size") + " Huge", "has no option")
    own.refused("click @e9999", "isn’t on the page anymore")
    own.refused("press Tab", "Tab moves nothing here")
    own.refused("eval document.cookie", "isn't a command")
    own.refused(f"goto https://{OTHER}/", "isn't a site the Pixelbots extension may read")
    own.refused(f"goto http://{SITE}/", "isn't an `https` address")
    assert own.do("snapshot")["text"] == before, "something was changed"
    print("✓ what it never does is refused, and nothing changes")

    own.do(f"fill {own.ref('Name')} Ada & co")
    own.do(f"fill {own.ref('About')} a line")
    own.do("press Enter")
    own.do("press b")
    own.refused("fill " + own.ref("When") + " soon", "doesn’t take that text")
    own.do(f"fill {own.ref('When')} 2026-12-24")
    own.do(f"fill {own.ref('Size')} Large")
    own.do("click " + own.ref("News"))
    sent = own.do("click " + own.ref("Send it"))
    assert sent["text"].endswith(f"The page is now https://{SITE}/sent (Arrived)."), sent
    assert Pages.sent == ["name=Ada+%26+co&about=a+line%0D%0Ab&when=2026-12-24&size=Large&news=on&secret=&card=4111&file="], Pages.sent
    own.do(f"goto https://{SITE}/form")
    assert own.do("click " + own.ref("Next page"))["url"] == f"https://{SITE}/arrived"
    assert len(chrome.tabs()) == 2, chrome.tabs()
    print("✓ a form is sent and a link followed in the same tab, though they'd open another")

    own.do(f"goto https://{SITE}/form")
    old = own.ref("Count")
    own.do("click " + own.ref("Opens a window"))
    own.do(f"goto https://{SITE}/form")
    own.refused("click " + old, "no snapshot yet")
    away = own.do("click " + own.ref("Other site"))
    assert "The tab shows no page" in away["error"], away
    own.refused("snapshot", "The tab shows no page")
    time.sleep(1)
    assert len(chrome.tabs()) == 2, chrome.tabs()
    assert OTHER not in {host for _, host, _ in Pages.asked}, "the other site was opened"
    print("✓ neither a window nor a link leads to a site that isn't yours")

    own.do(f"goto https://{SITE}/form")
    own.refused("press Enter", "no snapshot yet")
    own.refused("click " + own.ref("Send it to the second"), "The tab shows no page")
    assert ("POST", SECOND, "/sent") not in Pages.asked and len(Pages.sent) == 1, Pages.sent
    print("✓ no form is sent to a site you only listed")

    own.do(f"goto https://{SITE}/form")
    second = own.do("click " + own.ref("Second site"))
    assert second["url"] == f"https://{SECOND}/form", second
    own.refused("click " + own.ref("Count"), "bots may read `second.test` but not click or type there")
    print("✓ where a link leads to a site you only listed, it reads and does nothing")

    def goes_on(steers, path):
        """Open a page of SITE, and have it go on by itself afterwards."""
        Pages.told.clear()
        opened = steers.do(f"goto https://{SITE}{path}")
        assert opened.get("url") == f"https://{SITE}{path}", opened
        Pages.told.set()
        end = time.time() + 10
        while opened["url"] in chrome.tabs():
            assert time.time() < end, chrome.tabs()
            time.sleep(0.2)
        time.sleep(0.5)

    # As for a run that has read pages from outside: Chrome itself keeps its tab from the sites you only listed.
    Pages.asked.clear()
    strict = Steering(env, "--switched-on")
    strict.refused(f"goto https://{SECOND}/form", f"`{SECOND}` isn't switched on")
    strict.do(f"goto https://{SITE}/form")
    strict.refused("click " + strict.ref("Second site"), "The tab shows no page")
    strict.refused(f"goto https://{SITE}/redirects-second", f"that leads to `{SECOND}`")
    strict.refused("snapshot", "The tab shows no page")
    for path in ("/goes-second", "/goes-under"):
        goes_on(strict, path)
        strict.refused("snapshot", "The tab shows no page")
    assert {host for _, host, _ in Pages.asked} == {SITE}, Pages.asked
    strict.end()
    print("✓ a bot that has read pages from outside is led to no site you only listed")

    # Forge takes the tab for where the last step left it, and may not have heard of a switch: the extension looks again.
    for path, there in (("/goes-second", SECOND), ("/goes-under", UNDER)):
        goes_on(own, path)
        own.refused("press a", f"bots may not click or type on {there}")
    own.do(f"goto https://{SITE}/form")
    count = own.ref("Count")
    turn(False)
    own.refused(f"click {count}", f"bots may not click or type on {SITE}")
    turn(True)
    own.do("snapshot")
    assert own.do(f"click {count}")["text"] == f"Clicked {count}." and said() == 'text: "counted 1"', said()
    print("✓ the page a step would act on is looked at as it acts, whatever Forge took it for")

    # For a second after a click, a tab that opens with the bot's in front is taken for the page's.
    time.sleep(1)
    with chrome.page(settings) as page:
        add(page, LATE)
    own.do("snapshot")
    late = own.do(f"goto https://{LATE}/form")
    assert late.get("url") == f"https://{LATE}/form", late
    assert "A form" in own.do("snapshot")["text"], "Chrome didn't open it"
    print("✓ a site you add while a tab is open can be opened in it")

    # Its run ends as the input does: Chrome closes the tab, and another's steps have a tab of their own.
    other = Steering(env)
    other.do(f"goto https://{SITE}/arrived")
    assert len(chrome.tabs()) == 3, chrome.tabs()
    own.end()
    end = time.time() + 10
    while len(chrome.tabs()) != 2:
        assert time.time() < end, chrome.tabs()
        time.sleep(0.2)
    assert other.do("snapshot")["url"] == f"https://{SITE}/arrived"
    with chrome.page(settings) as page:
        chrome.until(page, f"document.querySelector('[aria-label=\"Remove {SITE}\"]').click() ?? true")
        chrome.until(page, f"!{switch}")
    other.refused("press a", "The tab shows no page")
    time.sleep(0.5)
    other.refused("press a", "isn't a site the Pixelbots extension may read")
    other.end()
    print("✓ a tab is closed with its run, and a site you take away is left at once")

    end = time.time() + 10
    while len(chrome.tabs()) != 1:
        assert time.time() < end, chrome.tabs()
        time.sleep(0.2)
    third = Steering(env)
    third.do(f"goto https://{SECOND}/arrived")
    assert len(chrome.tabs()) == 2, chrome.tabs()
    with chrome.page("chrome://extensions") as page:
        # Chrome loads one from a folder again only in its developer mode, as yours is.
        chrome.until(page, "Boolean(chrome.developerPrivate)")
        chrome.until(page, "chrome.developerPrivate.updateProfileConfiguration({ inDeveloperMode: true }).then(() => true)")
        chrome.until(page, f"chrome.developerPrivate.reload('{settings.split('/')[2]}').then(() => true)")
    # Its settings, as you open them, have it connect at once.
    with chrome.page(settings):
        end = time.time() + 10
        while len(chrome.tabs()) != 2:
            assert time.time() < end, chrome.tabs()
            time.sleep(0.2)
    third.end()
    print("✓ a tab is closed too when you load the extension anew")


def main():
    options = argparse.ArgumentParser()
    options.add_argument("--shots", type=pathlib.Path)
    options.add_argument("--hang", action="store_true")
    options.add_argument("--idle", type=int, default=0)
    options.add_argument("--page", type=pathlib.Path)
    options.add_argument("--steer", action="store_true")
    options = options.parse_args()
    with contextlib.ExitStack() as after:
        work = pathlib.Path(tempfile.mkdtemp()).resolve()
        after.callback(shutil.rmtree, work, ignore_errors=True)
        (work / "home").mkdir()
        env = {**os.environ, "HOME": str(work / "home"), "FORGE_HOME": str(work / "forge"), "FORGE_NO_LAUNCHD": "1",
               "FORGE_CLAUDE": str(BIN / "forge-fake-claude")}

        def forge(*words):
            done = subprocess.run([BIN / "forge", *words], env=env, capture_output=True, text=True, timeout=300)
            return done.stdout + done.stderr

        def read(*pages):
            said = forge("chrome-extension", "read", "--json", *(p if "://" in p or "/" not in p else f"https://{p}" for p in pages))
            return [json.loads(line) for line in said.splitlines() if line.startswith("{")]

        def until_there(*sites):
            end = time.time() + 60
            while (said := forge("chrome-extension", "status").replace(" (and click and type there)", "").split()[-len(sites):]) != list(sites):
                assert time.time() < end, said
                time.sleep(0.5)

        def add(page, typed):
            # Its script has run once there's a list: until then Chrome sends the form itself, and nothing is added.
            chrome.until(page, "document.querySelector('#sites li') !== null")
            chrome.until(page, f"document.getElementById('site').value = '{typed}'")
            chrome.until(page, "document.querySelector('#add button').click() ?? true")
            chrome.until(page, "document.getElementById('site').value === ''")

        def until_closed():
            end = time.time() + 10
            while chrome.tabs() != ["about:blank"]:
                assert time.time() < end, chrome.tabs()
                time.sleep(0.5)

        after.callback(forge, "daemon", "stop")
        print(forge("chrome-extension", "install", "--chrome-data", str(work / "chrome")).splitlines()[0])
        forge("status")
        chrome = Chrome(work / "chrome", serve(work))
        after.callback(chrome.process.wait)
        after.callback(chrome.process.terminate)
        (work / "downloads").mkdir()
        chrome.call("Browser.setDownloadBehavior", behavior="allow", downloadPath=str(work / "downloads"))
        extension = chrome.call("Extensions.loadUnpacked", path=str(work / "forge/reader/extension"))["id"]
        settings = f"chrome-extension://{extension}/settings.html"
        with chrome.page("chrome://extensions") as page:
            chrome.until(page, "Boolean(chrome.developerPrivate)")
            chrome.until(page, "chrome.developerPrivate.updateExtensionConfiguration("
                         f"{{ extensionId: '{extension}', hostAccess: 'ON_SPECIFIC_SITES' }}).then(() => true)")
            for site in (SITE, SECOND, THIRD, OTHER, LATE):
                chrome.until(page, f"chrome.developerPrivate.addHostPermission('{extension}', 'https://*.{site}/*').then(() => true)")
        with chrome.page(settings) as page:
            # Forge is told of them as Chrome asks it anew, each 25 seconds.
            listed = "[...document.querySelectorAll('#sites li')].map((row) => row.firstChild.textContent).join()"
            chrome.until(page, f"{listed}.startsWith('None yet')")
            under = [UNDER] if options.steer else []
            for typed in (*under, f"https://www.{SITE}/some/page", SECOND, THIRD, OTHER):
                add(page, typed)
            chrome.until(page, f"{listed} === '{','.join([*under, OTHER, SITE, SECOND, THIRD])}'")
            until_there(*under, OTHER, SITE, SECOND, THIRD)
            print("✓ it connects, and says the sites you add")
            chrome.until(page, f"document.querySelector('[aria-label=\"Remove {OTHER}\"]').click() ?? true")
            chrome.until(page, f"{listed} === '{','.join([*under, SITE, SECOND, THIRD])}'")
        [gone] = read(f"{OTHER}/")
        assert "error" in gone and not Pages.asked, (gone, Pages.asked)
        # Forge hears of it with the next page, below.
        print("✓ a site you take away isn't opened, from then on")

        if options.steer:
            steering(chrome, env, settings, read, add)
            return

        if options.page:
            Pages.saved = options.page
            print(forge("chrome-extension", "read", f"https://{SITE}/saved"))
            return

        [page, fetches] = read(f"{SITE}/article", f"{SECOND}/fetches")
        assert fetches.get("text") == "words it fetched", fetches
        text = page["text"]
        assert page["title"] == "Which form tool?" and page["status"] == 200, page
        for words in ["# Which form tool?", f"[ada](https://{SITE}/user/ada)", "2 hours ago (2026-12-23T08:00:00Z)",
                      "I need one that reminds people.", "- cheap\n- simple", "one two", "words in a component",
                      "words that came late"]:
            assert words in text, f"{words!r} isn't in:\n{text}"
        for words in ["hidden words", "unseen words", "typed", "scripted", "#top"]:
            assert words not in text, f"{words!r} is in:\n{text}"
        print("✓ a page gives its words, links and times, not what's hidden or typed")

        with concurrent.futures.ThreadPoolExecutor() as also:
            reading = also.submit(read, f"{THIRD}/leaves", f"{SECOND}/out", f"{OTHER}/", f"http://{SITE}/")
            chrome.until_read(f"https://{THIRD}/leaves")
            Pages.told.set()
            [leaves, out, other, plain] = reading.result()
        assert f"sent Chrome on to `{OTHER}`" in out["error"], out
        assert leaves.get("text") == "its words", leaves
        assert "isn't a site the Pixelbots extension may read" in other["error"], other
        assert "https" in plain["error"], plain
        assert OTHER not in {host for _, host, _ in Pages.asked}, "the other site was opened"
        print("✓ another site isn't opened, whether named or sent to")

        [file, makes, starts] = read(f"{SITE}/file", f"{SECOND}/makes-files", f"{THIRD}/starts-file")
        assert "it’s a file" in file.get("error", ""), file
        assert starts.get("text") == makes.get("text") == "its words", (starts, makes)
        asked = [path for _, _, path in Pages.asked]
        assert asked.count("/file") == 2 and "/named" in asked, asked
        # What makes /named slow ends while these are read, and is looked for below.
        for moment in read(f"{SITE}/moment", f"{SECOND}/at-once", f"{THIRD}/as-it-loads"):
            assert moment["url"].endswith("/arrived") and moment.get("text") == "the page itself", moment
        print("✓ a page that goes on to another by itself gives that one")

        def downloads_in_another_tab():
            with chrome.page("about:blank") as page:
                chrome.call("Page.navigate", page, url=f"https://{THIRD}/file")
                time.sleep(1.5)
            return [file.unlink() for file in (work / "downloads").iterdir()] != []

        with concurrent.futures.ThreadPoolExecutor() as also:
            reading = also.submit(read, f"{SECOND}/slow-one")
            while ("GET", SECOND, "/slow-one") not in Pages.asked:
                time.sleep(0.1)
            assert not downloads_in_another_tab()
            [slow] = reading.result()
        assert slow.get("text") == "slow words", slow
        time.sleep(8)
        assert not downloads_in_another_tab()
        print("✓ a file isn't kept, whether named, started by a page, or in another tab meanwhile, which ends no read")

        if options.hang:
            time.sleep(60)
            assert downloads_in_another_tab()
            print("✓ a minute later, yours is")
            [hangs, after_it] = read(f"{SECOND}/hangs", f"{THIRD}/article")
            assert "It took over 50 seconds" in hangs["error"] and after_it["status"] == 200, (hangs, after_it)
            print("✓ a page that never lets go is given up, and the next one is read")

        until_closed()
        assert {method for method, *_ in Pages.asked} == {"GET"}, Pages.asked
        print("✓ its tabs are closed, and nothing was sent")

        if options.shots:
            options.shots.mkdir(parents=True, exist_ok=True)
            with chrome.page(settings) as page:
                for dark in (False, True):
                    chrome.picture(page, options.shots / f"settings-{'dark' if dark else 'light'}.png", dark)
            print(f"✓ pictures in {options.shots}")

        forge("daemon", "stop")
        forge("status")
        until_there(SITE, SECOND, THIRD)
        print("✓ it's back after Forge was restarted")

        # The page is still being read when Forge is back. The open settings have the extension connect at
        # once, and forged counts its pages from 1 again.
        with chrome.page(settings):
            slow = subprocess.Popen([BIN / "forge", "chrome-extension", "read", f"https://{SECOND}/slow"], env=env,
                                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            while ("GET", SECOND, "/slow") not in Pages.asked:
                time.sleep(0.1)
            listed = subprocess.run(["ps", "-axwwo", "pid=,command="], capture_output=True, text=True).stdout.splitlines()
            [host] = [line.split()[0] for line in listed if line.endswith(f"--data-dir {work / 'forge'} reader")]
            os.kill(int(host), signal.SIGTERM)
            forge("daemon", "stop")
            slow.wait()
            forge("status")
            until_there(SITE, SECOND, THIRD)
            [third] = read(f"{THIRD}/arrived")
        assert third.get("text") == "the page itself", third
        until_closed()
        print("✓ a page Forge went away from isn't taken for the next one")

        if options.idle:
            time.sleep(options.idle)
            until_there(SITE, SECOND, THIRD)
            print(f"✓ it's still there after {options.idle} s")

        [much, later, after_it, after_later] = read(f"{SITE}/much", f"{SECOND}/moment-much", f"{SITE}/article", f"{SECOND}/article")
        assert much.get("status") == later.get("status") == 429, (much, later)
        for refused in (after_it, after_later):
            assert "leaves it alone for 30 more min" in refused["error"], refused
        print("✓ a site that turns Chrome away is left alone")

        with chrome.page(settings) as page:
            for site in (SITE, SECOND, THIRD):
                chrome.until(page, f"document.querySelector('[aria-label=\"Remove {site}\"]').click() ?? true")
            chrome.until(page, "document.getElementById('sites').innerText.startsWith('None yet')")
        Pages.asked.clear()
        [none] = read(f"{THIRD}/article")
        assert "no site on the Pixelbots extension’s list" in none["error"] or "isn't a site" in none["error"], none
        assert not Pages.asked, Pages.asked
        until_closed()
        print("✓ without a site on your list, nothing is opened, and no tab is left")


if __name__ == "__main__":
    sys.exit(main())
