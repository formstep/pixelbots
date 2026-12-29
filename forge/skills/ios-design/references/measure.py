#!/usr/bin/env python3
"""measure.py <mockups-dir> <width> [size]: measures every page in headless Chrome and lists what breaks a rule:
a tap target under 44 points, text outside the margins, a hairline that doesn't start at the row's text,
a symbol off the centre of a round button, text cut by its box."""
import json, pathlib, re, shutil, subprocess, sys, tempfile
src, width = pathlib.Path(sys.argv[1]), sys.argv[2]
size = sys.argv[3] if len(sys.argv) > 3 else 'large'
tmp = pathlib.Path(tempfile.mkdtemp())
work = tmp / 'docs/design/ios'; shutil.copytree(src, work)
(tmp / 'apps').symlink_to(src.resolve().parents[2] / 'apps')  # the app's fonts, which ios.css loads from there
(work / 'ios.js').write_text((work / 'ios.js').read_text() + r'''
addEventListener("load", function () {
  var out = [], S = document.querySelector(".screen").getBoundingClientRect();
  var cs = getComputedStyle(document.documentElement), margin = parseFloat(cs.getPropertyValue("--margin"));
  function r(e) { return e.getBoundingClientRect(); }
  function seen(e) { var b = r(e); return b.width > 0 && b.height > 0 && b.top < S.bottom && b.bottom > S.top && !e.closest("[aria-hidden=true]"); }
  function say(kind, e, what) { out.push(kind + ": " + (e.className || e.tagName) + " '" + (e.textContent || "").trim().slice(0, 28) + "' " + what); }
  document.querySelectorAll("[role=button], .bar-button, .tab, .chip, .field-button, .choice, .button, .text-button, .remove, .ask-notice, .show-more, .fold").forEach(function (e) {
    if (!seen(e) || e.closest(".picture svg")) return; var b = r(e);
    if (e.classList.contains("inline")) return;
    if (b.height < 43.5 || b.width < 43.5) say("tap", e, Math.round(b.width) + "x" + Math.round(b.height));
  });
  document.querySelectorAll(".row").forEach(function (e) {
    if (!seen(e)) return; var b = r(e), m = e.querySelector(".row-main"); if (!m) return;
    if (b.height < 43.5) say("tap", e, "row " + Math.round(b.height) + " high");
    var hair = parseFloat(getComputedStyle(e, "::after").left), want = r(m).left - b.left;
    if (getComputedStyle(e, "::after").display != "none" && Math.abs(hair - want) > 0.6) say("hairline", e, "starts " + hair + ", text at " + want);
  });
  document.querySelectorAll(".bar-button.round").forEach(function (e) {
    var s = e.querySelector(".sym"); if (!s || !seen(e)) return; var b = r(e), c = r(s);
    var dx = (c.left + c.width / 2) - (b.left + b.width / 2), dy = (c.top + c.height / 2) - (b.top + b.height / 2);
    if (Math.abs(dx) > 0.6 || Math.abs(dy) > 0.6) say("centre", e, "off by " + dx.toFixed(1) + "," + dy.toFixed(1));
  });
  document.querySelectorAll(".content > *, .sheet > *").forEach(function (e) {
    if (!seen(e) || e.matches(".reach, .grabber, .sheet-bar")) return; var b = r(e), box = r(e.parentElement);
    if (b.left - box.left < margin - 0.6 && !e.parentElement.matches(".wide")) say("margin", e, "left " + (b.left - box.left).toFixed(1));
  });
  document.querySelectorAll(".row-title, .row-sub, .button, .choice, .bar-title, .ask-head, .command, .bot-words, .facts dd, .bubble").forEach(function (e) {
    if (!seen(e)) return;
    if (e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).textOverflow != "ellipsis") say("cut", e, e.scrollWidth + " in " + e.clientWidth);
    if (e.matches(".command, .bot-words, .ask-head, .facts dd, .choice, .button") && e.scrollWidth > e.clientWidth + 1) say("ASK CUT", e, "");
  });
  document.querySelectorAll(".row, .item").forEach(function (e) {
    var l = e.querySelector(".row-lead"), t = e.querySelector(".row-title"); if (!l || !t || !seen(e)) return;
    var g = l.querySelector(".sym"); if (!g || g.closest(".file-list .row-lead > .file-preview")) return; var lh = parseFloat(getComputedStyle(t).lineHeight);
    var d = (r(g).top + r(g).height / 2) - (r(t).top + lh / 2);
    if (Math.abs(d) > 1.5) say("lead", e, "its lead sits " + d.toFixed(1) + " off the first line's middle");
  });
  var pre = document.createElement("pre"); pre.id = "measure"; pre.textContent = JSON.stringify(out); document.body.appendChild(pre);
});
''')
chrome = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
h = {'440': 956, '402': 874, '393': 852, '375': 667}[width]; total = 0
for page in sorted(work.glob('*.html')):
    dom = subprocess.run([chrome, '--headless=new', '--disable-gpu', '--no-first-run', f'--user-data-dir={tmp}/c', f'--window-size=600,{h}',
                          '--virtual-time-budget=1500', '--dump-dom', f'file://{page}?w={width}&size={size}'], capture_output=True, text=True).stdout
    m = re.search(r'<pre id="measure">(.*?)</pre>', dom, re.S)
    found = json.loads(m.group(1).replace('&amp;', '&').replace('&lt;', '<').replace('&gt;', '>')) if m else ['NOT MEASURED']
    total += len(found)
    for f in found: print(f'{page.stem}: {f}')
print(f'{total} findings at {width}, {size}')
shutil.rmtree(tmp)
