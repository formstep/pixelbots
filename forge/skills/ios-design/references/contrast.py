#!/usr/bin/env python3
"""contrast.py <ios.css>: the measured contrast of every color role, read from the stylesheet."""
import re, sys
css = open(sys.argv[1]).read()
def block(sel):
    m = re.search(re.escape(sel) + r"\s*\{(.*?)\n\}", css, re.S); return m.group(1)
def roles(b): return dict(re.findall(r"--([a-z0-9-]+):\s*(#[0-9A-Fa-f]{6}|rgba\([^)]*\))", b))
dark = roles(block(":root")); light = dict(dark); light.update(roles(block('[data-theme="light"]')))
def rgb(h): return tuple(int(h[i:i+2], 16) for i in (1, 3, 5))
def over(rgba, base):
    r, g, b, a = [float(x) for x in re.findall(r"[\d.]+", rgba)]
    return tuple(a * c + (1 - a) * d for c, d in zip((r, g, b), base))
def lum(c):
    f = lambda v: (v / 255 / 12.92) if v / 255 <= 0.03928 else ((v / 255 + 0.055) / 1.055) ** 2.4
    return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
def ratio(a, b):
    x, y = sorted((lum(a), lum(b)), reverse=True); return (x + 0.05) / (y + 0.05)
TEXT = ["text", "muted", "accent", "good", "bad", "bad-soft", "bot-sky", "bot-violet", "bot-teal", "bot-rose", "bot-lime",
        "bot-orchid", "mark-heading", "mark-code", "mark-link", "code-keyword", "code-name", "code-string", "code-number"]
for name, t in (("dark", dark), ("light", light)):
    canvas = rgb(t["canvas"])
    grounds = {"canvas": canvas, "panel": rgb(t["panel"]), "raised": rgb(t["raised"]), "glass": over(t["glass"], canvas)}
    print(f"\n{name}: role, then contrast on " + ", ".join(grounds))
    for r in TEXT:
        vals = [ratio(rgb(t[r]), g) for g in grounds.values()]
        print(f"  {r:13} {t[r]}  " + "  ".join(f"{v:5.2f}" for v in vals) + ("   UNDER 4.5" if min(vals) < 4.5 else ""))
    print(f"  on-accent on accent-fill {ratio(rgb(t['on-accent']), rgb(t['accent-fill'])):.2f}")
    print(f"  on-stage on stage        {ratio(rgb(t['on-stage']), rgb(t['stage'])):.2f}")
    print(f"  edge on canvas {ratio(rgb(t['edge']), canvas):.2f}, on panel {ratio(rgb(t['edge']), grounds['panel']):.2f} (needs 3)")
    print(f"  rule on canvas {ratio(rgb(t['rule']), canvas):.2f} (a hairline, not needed to read anything)")
    print(f"  accent-fill on canvas {ratio(rgb(t['accent-fill']), canvas):.2f}, on panel {ratio(rgb(t['accent-fill']), grounds['panel']):.2f} (needs 3)")
