"""Draws the read-only Forge mockups on the TUI's own grid of cells.

Each screen is a grid of cells, 7.8 x 20 px, as scripts/tui_pages.sh draws
the real ones: nothing here is anything a terminal can't show.

    python3 draw.py <folder for the pages>
"""

import html
import sys
from pathlib import Path

CANVAS, PANEL, RULE = "#101114", "#1B1D22", "#24272D"
TEXT, MUTED, ACCENT = "#D9DBE0", "#8E929B", "#D9A55B"
GOOD, BAD = "#86C79A", "#E39187"
SKY, VIOLET, TEAL, ROSE, LIME, ORCHID = (
    "#7FB4E0",
    "#B79BE8",
    "#6FC7C1",
    "#E59BC0",
    "#B5C86A",
    "#D97FD9",
)
CODE = "#8CCBDA"
# A bot's spark and hue.
BOTS = {
    "lead": ("◇", SKY),
    "developer": ("✢", LIME),
    "designer": ("✦", ROSE),
    "reviewer": ("❖", VIOLET),
    "qa": ("❋", TEAL),
    "ops": ("✧", ORCHID),
}
MARGIN = 3
# The factory and the project the header names.
WHERE = "acme / shop"


class Screen:
    def __init__(self, width, height, title):
        self.w, self.h, self.title = width, height, title
        self.cells = [[(" ", TEXT, False, None) for _ in range(width)] for _ in range(height)]

    def put(self, row, col, text, fg=TEXT, bold=False):
        """`text` from `col` on; returns the column after it."""
        for ch in text:
            if 0 <= col < self.w and 0 <= row < self.h:
                bg = self.cells[row][col][3]
                self.cells[row][col] = (ch, fg, bold, bg)
            col += 1
        return col

    def parts(self, row, col, *parts):
        """Parts of one line, each `(text, fg)` or `(text, fg, bold)`."""
        for part in parts:
            text, fg, bold = (*part, False)[:3]
            col = self.put(row, col, text, fg, bold)
        return col

    def right(self, row, end, *parts):
        """Parts that end before column `end`."""
        width = sum(len(p[0]) for p in parts)
        return self.parts(row, end - width, *parts)

    def fill(self, row, col, width, bg):
        for c in range(max(col, 0), min(col + width, self.w)):
            ch, fg, bold, _ = self.cells[row][c]
            self.cells[row][c] = (ch, fg, bold, bg)

    def page(self):
        rows = []
        for cells in self.cells:
            runs, at = [], 0
            while at < len(cells):
                ch, fg, bold, bg = cells[at]
                end = at + 1
                # A glyph that isn't ASCII keeps a cell of its own, so a
                # font without it can't move what follows.
                if ch.isascii():
                    while end < len(cells) and cells[end][1:] == (fg, bold, bg) and cells[end][0].isascii():
                        end += 1
                text = "".join(c[0] for c in cells[at:end])
                style = f"width:{(end - at) * 7.8:g}px"
                if text.strip():
                    style += f";color:{fg}"
                    if bold:
                        style += ";font-weight:600"
                if bg:
                    style += f";background:{bg}"
                runs.append(f'<span style="{style}">{html.escape(text)}</span>')
                at = end
            rows.append("<div>" + "".join(runs) + "</div>")
        body = "".join(rows)
        return f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Forge: {html.escape(self.title)}</title>
<link rel="preconnect" href="https://fonts.googleapis.com">
<link rel="preconnect" href="https://fonts.gstatic.com" crossorigin="anonymous">
<link href="https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;600&amp;display=swap" rel="stylesheet">
<style>
body{{margin:0;background:{CANVAS}}}
pre{{margin:0;width:{self.w * 7.8:g}px;background:{CANVAS};color:{TEXT};font:13px/20px 'JetBrains Mono',ui-monospace,Menlo,monospace;font-variant-ligatures:none}}
div{{height:20px;white-space:pre}}
span{{display:inline-block;height:20px;vertical-align:top;overflow:visible}}
</style>
</head>
<body>
<pre>{body}</pre>
</body>
</html>
"""


TABS = ["chat", "board", "files", "git", "factory", "settings"]


def chrome(s, tab, waiting, keys, state="● Forge is on · 1 bot working"):
    """The header, its rule, the footer's rule and the footer."""
    col = s.put(0, MARGIN, "forge", bold=True) + 3
    s.put(1, 0, "─" * s.w, RULE)
    for name in TABS:
        here = name == tab
        end = s.put(0, col, name, TEXT if here else MUTED, here)
        if here:
            s.put(1, col, "━" * len(name), ACCENT)
        col = end + 2
    # The factory's and the project's names go first where the tabs need the room.
    where = [(WHERE, MUTED)] if s.w >= 100 else []
    if waiting:
        count = [("◆ ", ACCENT), (f"{waiting}", ACCENT), (" waiting", TEXT)]
    else:
        count = [("◆ 0 waiting", MUTED)]
    if where:
        count.append(("   ", TEXT))
    s.right(0, s.w - MARGIN, *count, *where)
    s.put(s.h - 2, 0, "─" * s.w, RULE)
    col = MARGIN
    for key, does in keys:
        col = s.parts(s.h - 1, col, (key, TEXT, True), (" " + does, MUTED)) + 3
    dot, rest = state[0], state[1:]
    first, _, more = rest.partition(" ·")
    tone = ACCENT if dot == "◆" else GOOD
    tail = [(" ·" + more, MUTED)] if more else []
    s.right(s.h - 1, s.w - MARGIN, (dot, tone), (first, tone), *tail)


def prompt(s, says, lit=False, about=None, note=None, rows=3):
    """The prompt over the footer's rule: a field while the keys are its own."""
    bottom = s.h - 3
    top = bottom - rows + 1
    text = top + rows // 2
    if lit:
        for row in range(top, bottom + 1):
            s.fill(row, MARGIN, s.w - 2 * MARGIN, PANEL)
        if about and rows == 3:
            s.put(top, MARGIN + 2, about, MUTED)
        end = s.put(text, MARGIN + 2, says, TEXT)
        s.fill(text, end, 1, TEXT)
    else:
        s.put(text, MARGIN + 2, says, MUTED)
    if note:
        s.parts(top - 1, MARGIN + 2, *note)
    return top


def picked(s, row, start, end):
    """The row the keys are on, lit across its pane."""
    s.fill(row, start, end - start, RULE)
    s.put(row, start + 1, "›", ACCENT)


EDGE, MARK = 5, 3  # a pane's text edge, and the marks before it
WHEN, STATE = 24, 46  # the left pane's second and third columns


def cut(parts, width):
    """`parts` in at most `width` columns, `…` where they're cut."""
    out = []
    for part in parts:
        text = part[0]
        if len(text) > width:
            out.append((text[: max(width - 1, 0)] + "…", *part[1:]))
            break
        out.append(part)
        width -= len(text)
    return out
SPLIT = 66  # where the right pane starts
RIGHT = SPLIT + 3

AUTOMATIONS = [
    ("review-on-commit", "on a commit to main", "last 09:40", None),
    ("test-on-commit", "on a commit to main", "last 09:40", None),
    ("nightly-e2e", "every night at 02:00", "next 02:00", None),
    ("board-summary", "weekdays at 17:45", "next 17:45", None),
    ("heal-incident", "on a Sentry error", "off after failing", "×"),
]
GMAIL = ("gmail-billing", "on mail from Stripe", "no mail yet", None)

STATUS = {
    "lead": [],
    "developer": [("● working", GOOD), (" · #61 Export endpoint GET /orders.csv", MUTED)],
    "designer": [("◆ asking you", ACCENT), (" · #62 Export button", MUTED)],
    "reviewer": [],
    "qa": [("queued", MUTED), (" · after developer", MUTED)],
    "ops": [("× failed", BAD), (" · heal-incident, 08:12", MUTED)],
}


def factory_list(s, pick, automations=AUTOMATIONS, status=STATUS, wide=True):
    """The factory's parts down the left pane, as the page was before ADR 41. Returns each part's rows."""
    end = SPLIT if wide else s.w
    gap = 1 if s.h >= 30 else 0
    row = 2 + gap
    s.parts(row, MARGIN, ("acme", TEXT, True), (" · 6 bots · 1 working · 1 asking you", MUTED))
    row += 1 + gap
    at = {}

    def label(text, note=None):
        nonlocal row
        s.put(row, MARK, text, MUTED)
        if note:
            s.right(row, end - 2, (note, MUTED))
        row += 1

    def line(key):
        nonlocal row
        at[key] = row
        if key == pick:
            picked(s, row, 0, end)
        row += 1
        return row - 1

    label("bots")
    for name, (spark, hue) in BOTS.items():
        r = line(name)
        s.put(r, MARK, spark, hue)
        s.put(r, EDGE, name, TEXT, True)
        s.parts(r, WHEN, *cut(status[name], end - 2 - WHEN))
    row += gap
    on = sum(1 for a in automations if a[3] is None)
    label("automations", f"{on} on · {len(automations) - on} off")
    for name, when, state, mark in automations:
        r = line(name)
        if mark:
            s.put(r, MARK, mark, BAD)
        s.put(r, EDGE, name, TEXT, name == pick)
        s.put(r, WHEN, when, MUTED)
        s.put(r, STATE, state, BAD if mark else MUTED)
    row += gap
    label("connections")
    for name, state, mark in [("github", "connected", None), ("sentry", "connected", None)]:
        r = line(name)
        s.put(r, EDGE, name, TEXT)
        s.put(r, WHEN, state, MUTED)
    row += gap
    label("usage")
    periods = [
        ("today", "today", [("412k", TEXT), (" of 2M tokens", MUTED)]),
        ("week", "this week", [("2.9M", TEXT), (" tokens", MUTED)]),
    ]
    # Where rows are few the week is a key away, under today's.
    for key, name, says in periods if gap else periods[:1]:
        r = line(key)
        s.put(r, EDGE, name, TEXT, key == pick)
        s.parts(r, WHEN, *says)
    return at


def automation_detail(s):
    """What's picked, in the right pane: an automation and its firings."""
    row = 3
    s.put(row, RIGHT, "review-on-commit", TEXT, True)
    s.put(row + 1, RIGHT, "on a commit to main of shop · starts reviewer", MUTED)
    row += 3
    facts = [
        ("does", [("Reviews the diff against the coding standards and the card's spec.", TEXT)]),
        ("cost", [("41k", TEXT), (" tokens today · 12 firings · 1 failed", MUTED)]),
    ]
    for name, value in facts:
        s.put(row, RIGHT, name, MUTED)
        s.parts(row, RIGHT + 9, *value)
        row += 1
    row += 1
    s.put(row, RIGHT, "today", MUTED)
    row += 1
    firings = [
        ("09:40", "✓", GOOD, [("4db8966", TEXT), (" clean", TEXT)], [("· 6 steps", MUTED)]),
        (
            "09:06",
            "✓",
            GOOD,
            [("3c1bf2d", TEXT), (" 1 finding, sent to developer", TEXT)],
            [("· 9 steps · ", MUTED), ("! tainted", ACCENT)],
        ),
        (
            "08:39",
            "×",
            BAD,
            [("5d17791", TEXT), (" failed: the tests timed out", BAD)],
            [("· 4 steps · ", MUTED), ("1 failed", BAD)],
        ),
        ("08:02", "✓", GOOD, [("023af69", TEXT), (" clean", TEXT)], [("· 5 steps", MUTED)]),
        ("07:37", "✓", GOOD, [("f7703ea", TEXT), (" 2 findings, sent to designer", TEXT)], [("· 11 steps", MUTED)]),
    ]
    for when, mark, tone, says, fold in firings:
        s.put(row, RIGHT, when, MUTED)
        s.put(row, RIGHT + 7, mark, tone)
        end = s.parts(row, RIGHT + 9, *says)
        s.parts(row, end + 1, *fold)
        row += 1
    s.put(row, RIGHT + 9, "7 more today", MUTED)
    row += 2
    s.put(row, RIGHT, "yesterday", MUTED)
    row += 1
    for when, says, fold in [
        ("21:22", "9c0d1e4 clean", "· 6 steps"),
        ("16:20", "71aa0b3 1 finding, sent to developer", "· 8 steps"),
    ]:
        s.put(row, RIGHT, when, MUTED)
        s.put(row, RIGHT + 7, "✓", GOOD)
        end = s.put(row, RIGHT + 9, says)
        s.put(row, end + 1, fold, MUTED)
        row += 1
    s.put(row, RIGHT + 9, "14 more", MUTED)


FACTORY_KEYS = [("↑/↓", "pick"), ("space", "on/off"), ("^p", "pause all"), ("v", "details"), ("tab", "write"), ("esc", "screens")]
ASK_LEAD = "Ask lead about {} · @ another bot · / commands"


# What goes on, by group (ADR 41): a mark, whose line it is, and why it's there.
GOES_ON = [
    ("needs a look", [
        ("×", BAD, "ops", "10:22", [("failed · cargo test exited 101", BAD)]),
        ("×", BAD, "heal-incident", None, [("switched itself off after failing", BAD)]),
        ("!", ACCENT, "sentry", None, [("needs connecting on this Mac", ACCENT)]),
    ]),
    ("now", [
        ("◆", ACCENT, "designer", None, [("#62 Export button", TEXT), (" · ", MUTED), ("asks you", ACCENT)]),
        ("●", GOOD, "developer", None, [("#61 Export endpoint GET /orders.csv", TEXT), (" · 9 min", MUTED)]),
    ]),
    ("next", [
        (None, None, "board-summary", "17:45", [("lead", MUTED)]),
        (None, None, "nightly-e2e", "tomorrow 02:00", [("qa", MUTED)]),
    ]),
    ("done lately", [
        ("✓", MUTED, "reviewer", "09:40", [("The commit is fine as it is.", TEXT)]),
        ("✓", MUTED, "qa", "02:14", [("All 41 checks passed, none was skipped.", TEXT)]),
    ]),
    ("factory", [
        (None, None, name, None, [("412k of 2M tokens", TEXT)] if name == "usage" else [])
        for name in ["bots", "routines", "connections", "usage", "runs", "log"]
    ]),
]


def overview(s, pick):
    """What goes on in the factory, down the left pane."""
    end = SPLIT if s.w >= 110 else s.w
    gap = 1 if s.h >= 30 else 0
    says = 22
    last = s.h - 4 - 2 * gap
    row = 2 + gap
    left = 0
    for name, lines in GOES_ON:
        if row <= last:
            s.put(row, MARGIN, name, MUTED)
            row += 1
        times = max((len(line[3]) + 2 for line in lines if line[3]), default=0)
        for mark, tone, who, when, why in lines:
            if row >= last:
                left += 1
                continue
            if who == pick:
                picked(s, row, 0, end)
            if mark:
                s.put(row, MARGIN + 1, mark, tone)
            s.put(row, MARGIN + 4, who, TEXT, True)
            if when:
                s.put(row, says, when, MUTED)
            s.parts(row, says + (times if when else 0), *cut(why, end - 2 - says))
            row += 1
        row += gap
    if left:
        s.put(last, MARGIN, f"↓ {left} more", MUTED)


def failed_run(s):
    """The failed run, in the right pane: what for, and its newest steps."""
    row = 3
    s.put(row, RIGHT, "run #150", TEXT, True)
    for name, says in [("asked", "put the docs online"), ("took", "4 min")]:
        row += 1
        s.put(row, RIGHT, name, MUTED)
        s.put(row, RIGHT + 9, says, TEXT)
    row += 2
    s.put(row, RIGHT, "newest steps", MUTED)
    for n, does, what, failed in [
        ("4", "run", "cargo test", True),
        ("3", "edit", "docs/export.md", False),
        ("2", "read", "docs/export.md", False),
        ("1", "model", "Claude Code (sonnet)", False),
    ]:
        row += 1
        s.put(row, RIGHT, n, MUTED)
        s.put(row, RIGHT + 4, does, MUTED)
        at = s.put(row, RIGHT + 13, what, MUTED if does == "model" else TEXT)
        if failed:
            s.parts(row, at, (" · ", MUTED), ("failed", BAD))


OVERVIEW_KEYS = [("↑/↓", "pick"), ("⏎", "all steps"), ("tab", "ask"), ("p", "pause all"), ("esc", "screens")]


def factory():
    s = Screen(164, 40, "factory")
    chrome(s, "factory", 1, OVERVIEW_KEYS, "● Forge is on")
    overview(s, "ops")
    failed_run(s)
    prompt(s, "Ask lead about run #150 · @ another bot")
    return s


SAID = "@lead when a mail from Stripe billing lands in my Gmail, have ops check the invoice against our orders"


def factory_prompt():
    s = Screen(164, 40, "factory, writing to a bot")
    chrome(s, "factory", 1, [("⏎", "send"), ("alt+⏎", "new line"), ("esc", "back to the page")])
    factory_list(s, "review-on-commit")
    automation_detail(s)
    prompt(s, SAID, lit=True, about="from factory · review-on-commit")
    return s


def factory_sent():
    s = Screen(164, 40, "factory, after asking")
    chrome(s, "factory", 1, FACTORY_KEYS + [("o", "lead's chat")], "● Forge is on · 2 bots working")
    status = dict(STATUS, lead=[("● working", GOOD), (" · what you asked here, 10:42", MUTED)])
    factory_list(s, "review-on-commit", status=status)
    automation_detail(s)
    note = [("◇", SKY), (" lead", SKY, True), (" is on it", MUTED), (" · its answer is in lead's chat", MUTED)]
    prompt(s, ASK_LEAD.format("review-on-commit"), note=note)
    return s


def usage():
    s = Screen(164, 40, "factory, usage")
    keys = [("↑/↓", "pick"), ("v", "details"), ("tab", "write"), ("esc", "screens")]
    chrome(s, "factory", 1, keys)
    factory_list(s, "today")
    row = 3
    s.put(row, RIGHT, "Usage today", TEXT, True)
    s.parts(row + 1, RIGHT, ("412k", TEXT), (" of 2M tokens · 21% of the day's budget", MUTED))
    row += 3
    name, tokens, share, runs = RIGHT, RIGHT + 48, RIGHT + 57, RIGHT + 65

    def table(title, last, lines):
        nonlocal row
        s.put(row, name, title, MUTED)
        s.right(row, tokens, ("tokens", MUTED))
        s.right(row, share, ("share", MUTED))
        if last:
            s.right(row, runs, (last, MUTED))
        row += 1
        for line in lines:
            who, used, part, count = (*line, None)[:4]
            lead = s.w
            if isinstance(who, tuple):
                spark, hue, who = who
                s.put(row, name - 2, spark, hue)
            s.put(row, name, who, TEXT)
            s.right(row, tokens, (used, TEXT))
            s.right(row, share, (part, MUTED))
            if count:
                s.right(row, runs, (count, MUTED))
            row += 1
        row += 1

    bot = lambda n: (BOTS[n][0], BOTS[n][1], n)
    table(
        "by bot",
        "runs",
        [(bot("developer"), "238k", "58%", "14"), (bot("designer"), "121k", "29%", "9"),
         (bot("reviewer"), "41k", "10%", "12"), (bot("qa"), "12k", "3%", "1")],
    )
    table(
        "by what started it",
        "runs",
        [("you, in a chat or on a card", "359k", "87%", "23"), ("review-on-commit", "41k", "10%", "12"),
         ("nightly-e2e", "12k", "3%", "1")],
    )
    table(
        "by card",
        None,
        [("#61 Export endpoint GET /orders.csv", "164k", "40%"), ("#85 Footer keys on a narrow terminal", "96k", "23%"),
         ("#62 Export button on the orders page", "58k", "14%"), ("no card", "94k", "23%")],
    )
    s.put(row, name, "this week", MUTED)
    s.right(row, tokens, ("tokens", MUTED))
    s.right(row, share + 6, ("of the budget", MUTED))
    row += 1
    for day, used, part in [("mon dec 21", "1.3M", "65%"), ("tue dec 22", "1.2M", "60%"), ("today", "412k", "21%")]:
        s.put(row, name, day, TEXT)
        s.right(row, tokens, (used, TEXT))
        s.right(row, share, (part, MUTED))
        row += 1
    row += 1
    s.parts(row, name, ("needed you", MUTED), ("   3 asks today, answered in 4 min on average", TEXT))
    s.parts(row + 1, name, ("went wrong", MUTED), ("   ", TEXT), ("2 runs failed", BAD),
            (" · 1 automation switched itself off", TEXT))
    prompt(s, ASK_LEAD.format("today's usage"))
    return s


def small():
    s = Screen(80, 24, "factory, 80x24")
    chrome(s, "factory", 1, [(k, "open" if k == "⏎" else d) for k, d in OVERVIEW_KEYS], "● on")
    overview(s, "ops")
    prompt(s, "Ask lead about run #150 · @ another bot", rows=1)
    return s


# What waits, as Waiting lists it: kind, what, who and when.
ITEMS = [
    ("proposal", "add the automation gmail-billing", "lead · 10:43"),
    ("proposal", "connect gmail", "lead · 10:43"),
    ("permission", "run cargo test --workspace --locked", "developer · 10:31"),
    ("question", "which mock to build for #62", "designer · 10:20"),
]
CARD = 102  # the most columns a card has
LABEL = 9  # the column a fact's name has


def waiting(title, at, keys, whole=True):
    """Waiting with item `at` picked. Returns the screen, the card's left
    column and the row it starts on. A tall card leaves the list one row
    and a count."""
    s = Screen(164, 40, title)
    chrome(s, "chat", len(ITEMS), keys, f"◆ {len(ITEMS)} waiting on you")
    side = 31
    picked(s, 3, 0, side)
    s.parts(3, MARGIN, ("◆", ACCENT), (" waiting", TEXT, True))
    s.right(3, side - 3, (f"{len(ITEMS)}", ACCENT))
    s.put(5, MARGIN, "channels", MUTED)
    s.parts(6, MARGIN, ("#", MUTED), (" all", TEXT))
    s.put(8, MARGIN, "bots", MUTED)
    row = 9
    words = {"lead": ("asking you", ACCENT), "developer": ("asking you", ACCENT), "designer": ("asking you", ACCENT)}
    for name, (spark, hue) in BOTS.items():
        s.put(row, MARGIN + 1, spark, hue)
        s.put(row, MARGIN + 4, name, TEXT, True)
        if name in words:
            row += 1
            s.put(row, MARGIN + 4, *words[name])
        row += 1
    left = side + 3
    edge = left + 2
    s.parts(3, edge, ("Waiting for you", TEXT, True), (f" · {len(ITEMS)}", MUTED))
    row = 5
    shown = list(enumerate(ITEMS)) if whole else [(at, ITEMS[at])]
    for n, (kind, what, where) in shown:
        here = n == at
        if here:
            s.fill(row, left, CARD, RULE)
            s.put(row, edge, "›", ACCENT)
        s.put(row, edge + 2, kind, ACCENT if here else MUTED)
        s.put(row, edge + 14, what, TEXT, here)
        s.right(row, left + CARD - 2, (where, MUTED))
        row += 1
    if not whole:
        s.put(row, edge + 2, f"{len(ITEMS) - 1} more", MUTED)
        row += 1
    return s, left, row + 1


def changed(number, sign, text):
    """A line of a diff: its number, `+` or `-` in its color, the line."""
    tone = {"+": GOOD, "-": BAD}.get(sign, TEXT)
    return [(f"{number:>3} ", MUTED), (f"{sign or ' '} ", tone), (text, tone)]


def card(s, top, left, head, box, facts, warning, answers):
    """An ask: its head, the box with what isn't Forge's, the facts, the
    answers. One blank row stands between its parts, inside the box's top
    and bottom, and inside the panel's."""
    edge = left + 2
    height = 3 + len(box) + 2 + 1 + len(facts) + (1 if warning else 0) + 1 + len(answers) + 1
    if not facts and not warning:
        height -= 1
    for r in range(top, top + height):
        s.fill(r, left, CARD, PANEL)
    row = top + 1
    s.parts(row, edge, ("◆", ACCENT), (" " + head, TEXT, True))
    row += 2
    for r in range(row, row + len(box) + 2):
        s.fill(r, left + 1, CARD - 2, CANVAS)
    row += 1
    for line in box:
        s.parts(row, edge, *line)
        row += 1
    row += 2
    for name, value in facts:
        s.put(row, edge, name, MUTED)
        s.parts(row, edge + LABEL, *value)
        row += 1
    if warning:
        s.parts(row, edge, ("!", BAD), (" " + warning, TEXT))
        row += 1
    if facts or warning:
        row += 1
    for key, does, more, best in answers:
        s.put(row, edge + 2, key, ACCENT if best else MUTED)
        end = s.put(row, edge + 5, does, TEXT)
        if best:
            end = s.parts(row, end, (" · ", MUTED), ("recommended", ACCENT))
        s.put(row, end, more, MUTED)
        row += 1
    return top + height


def plain(text):
    return [(text, TEXT)]


def proposal():
    keys = [("↑/↓", "item"), ("y", "add it"), ("n", "don't"), ("e", "say what to change"), ("o", "its message"), ("esc", "back to the chat")]
    s, left, top = waiting("waiting, a bot proposes an automation", 0, keys, whole=False)
    box = [
        [("automations/gmail-billing.toml", TEXT), (" · new file", MUTED)],
        [],
        plain("[automation]"),
        plain('name = "gmail-billing"'),
        [],
        plain("[trigger]"),
        plain('on = "mail"'),
        plain('from = ["billing@stripe.com"]'),
        [],
        plain("[action]"),
        plain('bot = "ops"'),
        plain('instruction = "Check the invoice against this month\'s orders. Post what differs in #all."'),
        [],
        plain("[guards]"),
        plain("daily_tokens = 50_000"),
    ]
    facts = [
        ("starts", plain("ops, on its own, for each mail that says it's from billing@stripe.com")),
        ("may", plain("read and comment · 50k tokens a day")),
    ]
    warning = "A sender can be faked: whoever writes such a mail starts ops, and ops reads what they wrote."
    answers = [("y", "add it", " · it starts once gmail is connected", False), ("n", "don't", "", False),
               ("e", "say what to change", "", False)]
    card(s, top, left, "lead wants to add an automation", box, facts, warning, answers)
    return s


def ask_connect():
    keys = [("↑/↓", "item"), ("y", "connect it"), ("n", "don't"), ("e", "say what to change"), ("o", "its message"), ("esc", "back to the chat")]
    s, left, top = waiting("waiting, a bot proposes a connection", 1, keys)
    box = [
        plain("mcp/servers.toml"),
        [],
        changed(14, "", "[servers.sentry]"),
        changed(15, "", 'url = "https://mcp.sentry.dev/mcp"'),
        changed(16, "+", ""),
        changed(17, "+", "[servers.gmail]"),
        changed(18, "+", 'url = "https://mcp.example.com/gmail"'),
        changed(19, "+", 'secret = "GMAIL_TOKEN"'),
        changed(20, "+", 'bots = ["lead", "ops"]'),
    ]
    facts = [
        ("gives", plain("lead and ops: read your mail, nothing else")),
        ("needs", plain("GMAIL_TOKEN · you type it in Settings, and it never reaches a bot")),
    ]
    warning = "What a mail says is outside content: a run that read one can't widen its permissions."
    answers = [("y", "connect it", "", False), ("n", "don't", "", False), ("e", "say what to change", "", False)]
    card(s, top, left, "lead wants to connect gmail", box, facts, warning, answers)
    return s


def ask_command():
    keys = [("↑/↓", "item"), ("1–4", "allow"), ("y", "allow for this run"), ("n", "deny"), ("e", "edit command"), ("o", "its message"), ("esc", "back to the chat")]
    s, left, top = waiting("waiting, a bot asks to run a command", 2, keys)
    box = [
        [("$ ", MUTED), ("cargo test --workspace --locked", TEXT)],
        [],
        [("in".ljust(LABEL), MUTED), ("~/code/shop", TEXT)],
        [("why".ljust(LABEL), MUTED), ("check the fix", TEXT)],
    ]
    facts = [("runs", plain("as you, on this Mac"))]
    answers = [
        ("1", "allow once", "", False),
        ("2", "allow for this run", "", True),
        ("3", "always allow cargo test … for developer, on this Mac", "", False),
        ("4", "always allow, and share with the team", " · changes developer's bot.toml", False),
        ("n", "deny", "", False),
        ("e", "edit the command first", "", False),
    ]
    card(s, top, left, "developer wants to run a command it isn't allowed yet", box, facts, None, answers)
    return s


def ask_question():
    keys = [("↑/↓", "item"), ("1–2", "answer"), ("e", "answer in words"), ("o", "its message"), ("esc", "back to the chat")]
    s, left, top = waiting("waiting, a bot asks a question", 3, keys)
    box = [
        plain("Two mocks for the export button are in Files › designs. A puts it in the toolbar, where"),
        plain("the filters are. B puts it in each row's menu. Which should developer build?"),
    ]
    facts = [("holds", plain("#62 Export button, until you answer"))]
    answers = [("1", "A, in the toolbar", "", False), ("2", "B, in each row's menu", "", False),
               ("e", "answer in words", "", False)]
    card(s, top, left, "designer asks which mock to build", box, facts, None, answers)
    return s


def git():
    s = Screen(164, 40, "git")
    keys = [("↑/↓", "pick"), ("pgup/pgdn", "read"), ("v", "details"), ("tab", "write"), ("esc", "screens")]
    chrome(s, "git", 1, keys)
    end = SPLIT
    s.parts(3, MARGIN, ("shop", TEXT, True), (" · on main · 3 files changed · 2 bots at work", MUTED))
    row = 5

    def label(text, note=None):
        nonlocal row
        s.put(row, MARK, text, MUTED)
        if note:
            s.right(row, end - 2, (note, MUTED))
        row += 1

    def count(r, added, removed):
        parts = [(f"+{added}", GOOD)]
        if removed:
            parts += [(" ", TEXT), (f"−{removed}", BAD)]
        s.right(r, end - 2, *parts)

    label("your changes", "not committed")
    for mark, name, added, removed in [("M", "src/checkout/retry.rs", 4, 2), ("M", "tests/common.rs", 1, 9), ("?", "notes.md", 12, 0)]:
        s.put(row, MARK, mark, MUTED)
        s.put(row, EDGE, name, TEXT)
        count(row, added, removed)
        row += 1
    row += 1
    label("bots' work", "each in its own worktree")
    work = [
        ("developer", "#61 Export endpoint GET /orders.csv", [("● working", GOOD)], 212, 18, True),
        ("designer", "#62 Export button on the orders page", [("◆ asking you", ACCENT)], 64, 3, False),
        ("qa", "#61 end-to-end test for the export", [("queued", MUTED)], 0, 0, False),
    ]
    for bot, what, state, added, removed, here in work:
        if here:
            for r in (row, row + 1):
                s.fill(r, 0, end, RULE)
            s.put(row, 1, "›", ACCENT)
        s.put(row, MARK, BOTS[bot][0], BOTS[bot][1])
        s.put(row, EDGE, what, TEXT, here)
        if added:
            count(row, added, removed)
        s.parts(row + 1, EDGE, (bot, MUTED), (" · ", MUTED), *state)
        row += 2
    row += 1
    label("pull requests", "2 open")
    for number, title, state in [
        ("#232", "Export endpoint GET /orders.csv", [("✓", GOOD), (" checks pass · reviewer is reading it", MUTED)]),
        ("#231", "Paginate GET /orders", [("×", BAD), (" 1 check failed", BAD), (" · developer is on it", MUTED)]),
    ]:
        s.parts(row, EDGE, (number, MUTED), (" " + title, TEXT))
        s.parts(row + 1, EDGE, *state)
        row += 2
    row += 1
    label("branches")
    for name, says in [
        ("main", "2 ahead of origin"),
        ("forge/61-export-endpoint", "PR #232"),
        ("forge/62-export-button", "no pull request yet"),
        ("forge/58-paginate", "PR #231"),
    ]:
        s.put(row, EDGE, name, TEXT)
        s.put(row, 34, says, MUTED)
        row += 1
    # What's picked: its files, then each file's changes.
    row = 3
    s.put(row, RIGHT, "#61 Export endpoint GET /orders.csv", TEXT, True)
    s.parts(row + 1, RIGHT, ("developer · 5 files against main · ", MUTED), ("+212", GOOD), (" ", TEXT), ("−18", BAD),
            (" · PR #232", MUTED))
    row += 3
    for name, added, removed in [
        ("src/orders/export.rs", 148, 0),
        ("src/orders/mod.rs", 3, 1),
        ("src/orders/query.rs", 22, 17),
        ("tests/orders_export.rs", 36, 0),
        ("docs/api.md", 3, 0),
    ]:
        s.put(row, RIGHT, name, TEXT)
        parts = [(f"+{added}", GOOD)] + ([(" ", TEXT), (f"−{removed}", BAD)] if removed else [])
        s.right(row, RIGHT + 44, *parts)
        row += 1
    row += 1
    s.put(row, RIGHT, "src/orders/query.rs", TEXT, True)
    row += 2
    for line in [
        changed(41, "", "pub fn paid(day: NaiveDate) -> Query {"),
        changed(42, "-", "    let rows = orders::table.filter(orders::paid_on.eq(day)).load(conn)?;"),
        changed(43, "-", "    rows.into_iter().map(Order::from).collect()"),
        changed(42, "+", "    orders::table"),
        changed(43, "+", "        .filter(orders::paid_on.eq(day))"),
        changed(44, "+", "        .order(orders::id.asc())"),
        changed(45, "", "}"),
        [("    ⋯ 12 unchanged lines", MUTED)],
        changed(58, "+", "/// One page of a day's paid orders, oldest first, for the export to stream."),
        changed(59, "+", "pub fn page(day: NaiveDate, after: OrderId, size: i64) -> Query {"),
        changed(60, "+", "    paid(day).filter(orders::id.gt(after)).limit(size)"),
        changed(61, "+", "}"),
    ]:
        s.parts(row, RIGHT, *line)
        row += 1
    row += 1
    s.put(row, RIGHT, "… 3 more files · pgdn", MUTED)
    prompt(s, ASK_LEAD.format("#61's changes"))
    return s


def board():
    s = Screen(164, 40, "board, read-only")
    keys = [("←/→", "column"), ("↑/↓", "card"), ("⏎", "open"), ("c", "comment"), ("v", "details"), ("tab", "write"), ("esc", "screens")]
    chrome(s, "board", 1, keys)
    s.parts(3, MARGIN, ("shop", TEXT, True), (" · 5 cards", MUTED))
    cols = [MARGIN + 32 * i for i in range(5)]
    heads = [("backlog", "2"), ("ready", "1"), ("in progress", "1"), ("review", ""), ("done", "1")]
    for col, (name, count) in zip(cols, heads):
        s.parts(5, col, (name, TEXT, True), (" " + count, MUTED))

    def card(col, row, number, title, who, says, here=False, done=False):
        lines = title if isinstance(title, list) else [title]
        height = len(lines) + 1
        if here:
            for r in range(row, row + height):
                s.fill(r, col - 3, 32, RULE)
            s.put(row, col - 2, "›", ACCENT)
        end = s.put(row, col, number, MUTED)
        for n, line in enumerate(lines):
            s.put(row + n, end + 1, line, MUTED if done else TEXT, not done)
        r = row + len(lines)
        if who in BOTS:
            s.put(r, col + 1, BOTS[who][0], BOTS[who][1])
            end = s.put(r, col + 4, who, MUTED)
        else:
            end = s.put(r, col, who, MUTED)
        s.parts(r, end, *says)
        return row + height + 1

    r = card(cols[0], 7, "#64", "Rotate JWT signing keys", "lead", [(" · writing its spec", MUTED)])
    card(cols[0], r, "#65", "Audit session cookies", "no bot yet", [])
    card(cols[1], 7, "#63", "Document the CSV columns", "developer", [(" · waits for #61", MUTED)])
    card(cols[2], 7, "#61", ["Export endpoint GET", "/orders.csv"], "developer", [(" · ", MUTED), ("● working", GOOD)], here=True)
    s.put(7, cols[3], "nothing in review", MUTED)
    card(cols[4], 7, "#58", "Paginate GET /orders", "developer", [], done=True)
    top = prompt(s, ASK_LEAD.format("#61"))
    # What's picked, in words, over the prompt.
    row = top - 6
    s.put(row - 1, 0, "─" * s.w, RULE)
    s.put(row + 1, MARGIN, "#61 Export endpoint GET /orders.csv", TEXT, True)
    s.parts(row + 2, MARGIN, ("now", MUTED), ("       ", TEXT), ("● working", GOOD),
            (" · developer, since 09:40 · 164k tokens today", MUTED))
    s.parts(row + 3, MARGIN, ("then", MUTED), ("      #63 starts when #61 is done", TEXT))
    return s


def settings():
    s = Screen(164, 40, "settings, read-only")
    chrome(s, "settings", 1, [("↑/↓", "setting"), ("⏎", "switch on"), ("tab", "write"), ("esc", "screens")])
    row = 3
    value = 30

    def part(title, lines):
        nonlocal row
        s.put(row, MARGIN, title, TEXT, True)
        row += 2
        for name, says, here in lines:
            if here:
                picked(s, row, 0, s.w)
            s.put(row, MARGIN, name, TEXT, here)
            s.parts(row, value, *says)
            row += 1
        row += 1

    part("This Mac", [
        ("details", [("off", TEXT), ("   each step, run numbers, ids, paths and tokens, on every screen", MUTED)], True),
        ("colors", [("on", TEXT)], False),
        ("the mouse", [("Forge takes it", TEXT)], False),
        ("the sidebar's width", [("30 columns", TEXT)], False),
    ])
    part("Projects", [
        ("shop", [("default", MUTED)], False),
        ("docs", [], False),
    ])
    part("Secrets", [
        ("STRIPE_TEST_KEY", [("set", TEXT), (" · given to qa's test commands", MUTED)], False),
        ("GMAIL_TOKEN", [("◆", ACCENT), (" lead asks for it, to connect gmail", TEXT), (" · ⏎ to type it here", MUTED)], False),
    ])
    s.put(row, MARGIN, "Everything else is the factory's own files, in ~/factories/acme.", MUTED)
    s.put(row + 1, MARGIN, "Ask a bot to change them, or open them in your editor.", MUTED)
    prompt(s, "Ask lead to change the factory · @ another bot · / commands")
    return s


PAGES = {
    "Factory": factory,
    "FactoryUsage": usage,
    "FactoryPrompt": factory_prompt,
    "FactorySent": factory_sent,
    "FactorySmall": small,
    "Proposal": proposal,
    "AskConnect": ask_connect,
    "AskCommand": ask_command,
    "AskQuestion": ask_question,
    "Git": git,
    "Board": board,
    "Settings": settings,
}

if __name__ == "__main__":
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for name, draw in PAGES.items():
        screen = draw()
        (out / f"{name}.html").write_text(screen.page())
        print(name, f"{screen.w}x{screen.h}")
