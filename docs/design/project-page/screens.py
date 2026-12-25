"""The drawings of the study: python3 screens.py <out-dir> writes one HTML page each."""
import sys
from pathlib import Path

from grid import PANEL, Grid

NEW_TABS = ["<sky>✹</> Travis", "projects", "files", "factory", "settings"]
OLD_TABS = ["chat", "board", "files", "factory", "settings"]
ON = "● Forge is on"


def plain(s):
    import re
    return re.sub(r"<[a-z+/]*>", "", s)


def frame(g, tabs, active, waiting, place, prompt, keys, state, said=None, jump=False):
    """Header, the prompt between its rules, the footer. Returns the body's rows."""
    g.put(3, 0, "<b>forge</>")
    x = 11
    thick = None
    for i, tab in enumerate(tabs):
        on = i == active
        start = x
        x = g.put(x, 0, tab, "b" if on else "m")
        if on:
            thick = (start, x)
        x += 2
    right = (f"<a>◆</> <b>{waiting}</> waiting" if waiting else "<m>◆ 0 waiting</>")
    right += (" <m>^o</>" if jump and g.w >= 100 else "") + f"   <m>{place}</>"
    g.right(g.w - 3, 0, right)
    g.rule(1, thick)
    h = g.h
    if h >= 38:
        top, at = h - 6, h - 4
    else:
        top, at = h - 4, h - 3
    g.rule(top)
    if said:
        g.put(2, top, " " + said + " ")
    g.put(3, at, prompt, "m")
    g.rule(h - 2)
    g.put(3, h - 1, keys, "m")
    g.right(g.w - 3, h - 1, state)
    return range(2, top)


def key(*pairs):
    return "   ".join(f"<b>{k}</> <m>{what}</>" for k, what in pairs)


def state(short=None):
    return "<g>● on</>" if short else "<g>●</> <g>Forge is on</>"


def you(g, m, y, when, lines, note=None):
    g.bar(m, y, "#d9a55b")
    g.put(m + 2, y, f"<a+b>you</> <m>{when}</>" + (f" <m>· {note}</>" if note else ""))
    for i, line in enumerate(lines, 1):
        g.bar(m, y + i, "#d9a55b")
        g.put(m + 2, y + i, line)
    return y + len(lines) + 2


def bot(g, m, y, spark, hue, name, when, lines, did=None):
    g.put(m, y, f"<{hue}>{spark}</> <{hue}+b>{name}</> <m>{when}</>")
    for i, line in enumerate(lines, 1):
        g.bar(m, y + i, "#24272d")
        g.put(m + 2, y + i, line)
    y += len(lines) + 1
    if did:
        g.put(m + 2, y, f"<m>· {did}</>")
        y += 1
    return y + 1


def ask(g, m, y, width, head, when, box, facts, answers):
    """An open ask: a panel, and in it a box on the canvas's color."""
    rows = 1 + len(box) + len(facts) + len(answers)
    for r in range(rows):
        g.lit(y + r, m, m + width, PANEL)
    g.put(m + 2, y, f"<a>◆</> <b>{head}</>")
    g.right(m + width - 2, y, f"<m>{when}</>")
    y += 1
    for line in box:
        g.lit(y, m + 1, m + width - 1, "#101114")
        g.put(m + 2, y, line)
        y += 1
    for line in facts:
        g.put(m + 2, y, line, "m")
        y += 1
    for k, what, recommended in answers:
        g.put(m + 4, y, f"<{'a+b' if recommended else 'b'}>{k}</>  {what}")
        y += 1
    return y


def waits(g, m, y, width, what, when):
    g.put(m + 2, y, f"<a>◆</> {what}")
    g.right(m + width - 2, y, f"<m>{when}</>")
    return y + 1


# ---- the rail: a project's cards, one under the other ----

CARDS = [
    ("backlog", []),
    ("ready", [(63, "Document the CSV columns", "✢", "lime", "developer", "waits for #61", "")]),
    ("in progress", [
        (61, "Export endpoint GET /orders.csv", "✢", "lime", "developer", "<a>◆ asks you</>", "<a>◆</>"),
        (62, "Export button", "✺", "violet", "designer", "<a>◆ asks you</>", "<a>◆</>"),
    ]),
    ("review", []),
    ("done", [(58, "Paginate GET /orders", "✢", "lime", "developer", "", "")]),
]


def cut(s, n):
    return s if len(s) <= n else s[: n - 1] + "…"


def rail(g, p, y, picked, keys_here=False, tall=False):
    """The project's row, then its cards under their columns. `picked` is None for
    the project's own chat, or a card's number."""
    def light(row, rows=1):
        for r in range(rows):
            g.lit(row + r, 0, p)
        if keys_here:
            g.put(1, row, "<a>›</>")

    if picked is None:
        light(y)
    g.put(3, y, "<b>csv-export</>")
    y += 2
    for column, cards in CARDS:
        g.put(3, y, f"<b>{column}</> <m>{len(cards)}</>")
        y += 1
        for n, title, spark, hue, who, how, mark in cards:
            done = column == "done"
            style = "m" if done else "t"
            if tall:
                if picked == n:
                    light(y, 2)
                g.put(3, y, f"<m>#{n}</> <{style}>{cut(title, p - 9)}</>")
                facts = f"<{hue}>{spark}</>  <m>{who}</>" + (f" <m>·</> {how}" if how else "")
                g.put(4, y + 1, facts, "m")
                y += 3
            else:
                if picked == n:
                    light(y)
                marks = f"<{hue}>{spark}</> " + (mark or " ")
                room = p - 3 - 4 - len(plain(marks)) - 2
                g.put(3, y, f"<m>#{n}</> <{style}>{cut(title, room)}</>")
                g.right(p - 1, y, marks)
                y += 1
        if not tall or not cards:
            y += 1
    return y


# ---- the recommended layout ----

def travis(w, h):
    g = Grid(w, h)
    wide = w >= 120
    body = frame(
        g, NEW_TABS, 0, 3, "acme",
        "Answer above, or press <b>esc</> to write to Travis",
        key(("↑/↓", "pick"), ("1–3" if wide else "1–2", "allow"), ("n", "deny"), ("tab", "next"), ("esc", "later")),
        state(),
    )
    m, y = 3, body.start + (1 if wide else 0)
    width = min(102, w - 6)
    if wide:
        y = you(g, m, y, "10:02", ["Customers should be able to export their orders. What would that take?"])
        y = bot(g, m, y, "✹", "sky", "Travis", "10:04", [
            "I'd make a project of it, <c>csv-export</>, with three cards:",
            "",
            "<h>•</> the endpoint, <c>GET /orders.csv</>, for developer",
            "<h>•</> the button on the orders page, for designer",
            "<h>•</> the columns written down, once the endpoint is in",
            "",
            "Is the file for Excel? Then it matters which separator it has.",
        ], "read 6 files")
        y = you(g, m, y, "10:30", ["Yes, Excel. How far is it?"])
        y = bot(g, m, y, "✹", "sky", "Travis", "10:33", [
            "csv-export is halfway: the endpoint works, and designer is on the button. <a+u>#63</> waits for <a+u>#61</>.",
            "order-search hasn't started: its first card has no bot yet.",
        ], "read 4 files")
    else:
        y = you(g, m, y, "10:30", ["How far is the export?"])
        y = bot(g, m, y, "✹", "sky", "Travis", "10:33", [
            "csv-export is halfway: the endpoint works, and designer is on the",
            "button. <a+u>#63</> waits for <a+u>#61</>.",
        ])
    y = ask(
        g, m, y, width, "developer wants to run a command", "10:31",
        ["<m>$</> cargo test --workspace --locked",
         "<m>in</>       ~/code/shop",
         "<m>reason</>   check the fix"],
        ["asked on <a+u>#61</> in csv-export · as you, on this Mac"],
        [("1", "allow once", False),
         ("2", "allow for this run <m>· recommended</>", True)]
        + ([("3", "always allow <c>cargo test …</> for developer, on this Mac", False)] if wide else [])
        + [("n", "deny", False)],
    )
    y = waits(g, m, y, width, "designer asks which mock to build for <a+u>#62</>", "10:20")
    y = waits(g, m, y, width, "Forge · 4 new tools of gmail", "09:12")
    return g


def project(w, h, card=None):
    g = Grid(w, h)
    wide = w >= 120
    p = 46 if wide else 26
    m = p + 4
    t = m + 2
    if card is None:
        prompt = "Ask Travis for something in csv-export · @ another bot · / commands"
        keys = key(("⏎", "send"), ("esc", "its cards"), ("^j/^k", "next project"), ("↑", "your last message"))
        if not wide:
            keys = key(("⏎", "send"), ("esc", "its cards"), ("^j/^k", "next project"))
        said = None
    else:
        prompt = "Write to developer: it reads it when its run ends · @ another bot"
        if not wide:
            prompt = "Write to developer: it reads it when its run ends"
        keys = key(("↑/↓", "scroll"), ("tab", "write"), ("^c", "stop"), ("v", "steps"), ("esc", "its cards"))
        said = None
    body = frame(g, NEW_TABS, 1, 3, "acme", prompt, keys, state(), said, jump=True)
    y0 = body.start + 1
    rail(g, p, y0, card, keys_here=False, tall=wide)
    y = y0
    if card is None:
        if wide:
            g.put(m, y, "Customers can export their orders as CSV, so that their bookkeeping opens them without work by hand.", "m")
            g.put(m, y + 1, "Semicolons, not commas. It begins with one shop's orders of a month.", "m")
            y += 3
            g.put(t, y, "<m>✓</> <m>#58 done ·</> <lime>✢</> <m>developer · yesterday 15:20</>")
            g.bar(m, y + 1, "#24272d")
            g.put(t, y + 1, "Paginated GET /orders, with 3 tests.")
            y += 3
        else:
            g.put(m, y, "Customers can export their orders as CSV, so", "m")
            g.put(m, y + 1, "that their bookkeeping opens them… <m+u>more</>", "m")
            y += 3
            g.put(t, y, "<m>✓ #58 done ·</> <lime>✢</> <m>developer</>")
            g.bar(m, y + 1, "#24272d")
            g.put(t, y + 1, "Paginated GET /orders, with 3 tests.")
            y += 3
        y = you(g, m, y, "09:10", ["Excel here needs semicolons, not commas."])
        lines = (["I put it on <a+u>#61</>. <a+u>#62</> and <a+u>#63</> aren't touched by it."] if wide
                 else ["I put it on <a+u>#61</>. <a+u>#62</> and <a+u>#63</> aren't touched", "by it."])
        y = bot(g, m, y, "✹", "sky", "Travis", "09:12", lines, "3 steps")
        if wide:
            g.put(t, y, "<g>●</> <a+u>#61</> <m>started ·</> <lime>✢</> <m>developer · 10:28</>")
            y += 1
            g.put(t, y, "<g>●</> <a+u>#62</> <m>started ·</> <violet>✺</> <m>designer · 10:29</>")
            y += 2
        if not wide:
            g.put(t, y, "<g>●</> <a+u>#61</> <m>started ·</> <lime>✢</> <m>developer · 10:28</>")
            g.put(t, y + 1, "<g>●</> <a+u>#62</> <m>started ·</> <violet>✺</> <m>designer · 10:29</>")
    else:
        g.put(m, y, "<m>#61</> <b>Export endpoint GET /orders.csv</>")
        g.put(m, y + 1, "<m>in progress ·</> <lime>✢</> <m>developer · then</> <a+u>#63</> <m>starts</>")
        y += 2
        if wide:
            g.put(m, y, "<m>branch</> <c>card-61</> <m>· 3 files changed · try it with</> <c>cargo run -- export</>")
            y += 2
            y = bot(g, m, y, "✹", "sky", "Travis", "09:12", [
                "An endpoint that gives a shop's orders as CSV, for the same filters as the list.",
                "",
                "<h>•</> <c>GET /orders.csv</>, with the list's <c>from</>, <c>to</> and <c>status</>",
                "<h>•</> semicolons between fields, and quotes around a field that has one",
                "<h>•</> it streams: a shop with 200k orders mustn't run out of memory",
            ])
        else:
            y += 1
        lines = (["The export read every order into memory first. It streams them now, 500 at a time."] if wide
                 else ["The export read every order into memory", "first. It streams them now, 500 at a time."])
        y = bot(g, m, y, "✢", "lime", "developer", "10:33", lines, "1 edit · 2 commands · 9 reads")
        y = you(g, m, y, "10:40", ["Keep the comma for the API: only the download"
                                    + (" changes." if wide else ""),] + ([] if wide else ["changes."]),
                "developer reads it when its run ends" if wide else "read when its run ends")
        if wide:
            y = ask(g, m, y, 102, "developer wants to run a command", "10:41",
                    ["<m>$</> cargo test --workspace --locked",
                     "<m>in</>       ~/code/shop",
                     "<m>reason</>   check the fix"],
                    ["as you, on this Mac"],
                    [("1", "allow once", False), ("2", "allow for this run <m>· recommended</>", True),
                     ("n", "deny", False)])
        else:
            y = ask(g, m, y, w - 3 - m, "developer wants to run a command", "10:41",
                    ["<m>$</> cargo test --workspace --locked"], [],
                    [("1", "allow once", False), ("2", "allow for this run <m>· recommended</>", True),
                     ("n", "deny", False)])
    return g


PROJECTS = [
    ("csv-export", "Customers can export their orders as CSV, so that their bookkeeping opens them without work by hand.",
     "ready 1 · in progress 2 · done 1", "<a>◆ asks you</>",
     "<lime>✢</> <m>developer on</> <a+u>#61</> <m>·</> <violet>✺</> <m>designer on</> <a+u>#62</>", "10:40"),
    ("shop", "What belongs to no feature: small fixes, and the upkeep of the shop itself.",
     "backlog 2 · ready 1 · review 1 · done 37", "",
     "<teal>❋</> <m>qa on</> <a+u>#59</>", "10:12"),
    ("order-search", "Find an order by its customer, its number or what was bought.",
     "backlog 4", "", "<m>no bot yet</>", "yesterday"),
    ("refunds", "A shop gives the money back for an order, whole or in part.",
     "backlog 1 · in progress 1", "", "<lime>✢</> <m>developer on</> <a+u>#66</> <m>· waits for</> <a+u>#61</>", "yesterday"),
]


def overview(w, h):
    g = Grid(w, h)
    wide = w >= 120
    body = frame(
        g, NEW_TABS, 1, 3, "acme",
        "Ask Travis for something · @ another bot · / commands",
        key(("↑/↓", "project"), ("⏎", "open"), ("b", "all cards in columns"), ("tab", "ask"), ("←/→", "screens")) if wide
        else key(("↑/↓", "project"), ("⏎", "open"), ("b", "columns"), ("tab", "ask"), ("←/→", "screens")),
        state("● on") if not wide else state(), jump=True,
    )
    y = body.start + (1 if wide else 0)
    span = min(w, 106)
    for i, (name, about, cards, says, now, when) in enumerate(PROJECTS):
        if i == 0:
            for r in range(3):
                g.lit(y + r, 0, span)
            g.put(1, y, "<a>›</>")
        g.put(3, y, f"<b>{name}</>")
        if says:
            g.right(span - 3, y, says)
        g.put(3, y + 1, cut(about, span - 6), "m")
        g.put(3, y + 2, cards)
        if wide:
            g.right(span - 3, y + 2, now + f" <m>· {when}</>")
        else:
            g.right(span - 3, y + 2, cut_now(now))
        y += 4
    g.put(3, y, "<m>4 quiet</>")
    return g


def cut_now(now):
    """At 80 columns: who's on it, without the second bot."""
    first = now.split(" <m>·</> ")[0]
    return first.split(" <m>· waits")[0]


# ---- the alternatives, at the wide size ----

def sidebar(g, y, p, travis_row, picked):
    if travis_row:
        g.put(3, y, "<sky>✹</> <sky+b>Travis</>")
        g.right(p - 1, y, "<a>asks you</>")
        y += 2
    g.put(3, y, "projects", "m")
    y += 1
    for name, tail in [("shop", "4 left"), ("csv-export", ""), ("order-search", "4 left"), ("refunds", "2 left")]:
        if name == picked:
            g.lit(y, 0, p)
        g.put(3, y, name)
        if tail:
            g.right(p - 1, y, f"<m>{tail}</>")
        y += 1
    g.put(3, y, "4 quiet", "m")
    y += 2
    g.put(3, y, "its bots", "m")
    y += 1
    for spark, hue, name, tail in [("✢", "lime", "developer", "<a>◆ #61</>"), ("✺", "violet", "designer", "<a>◆ #62</>")]:
        g.put(3, y, f" <{hue}>{spark}</>  <b>{name}</>")
        g.right(p - 1, y, tail)
        y += 1


def chat_lines(g, m, y, asks=True):
    t = m + 2
    y = you(g, m, y, "09:10", ["Excel here needs semicolons, not commas."])
    y = bot(g, m, y, "✹", "sky", "Travis", "09:12",
            ["I put it on <a+u>#61</>. <a+u>#62</> and <a+u>#63</> aren't touched by it."], "3 steps")
    g.put(t, y, "<g>●</> <a+u>#61</> <m>started ·</> <lime>✢</> <m>developer · 10:28</>")
    g.put(t, y + 1, "<g>●</> <a+u>#62</> <m>started ·</> <violet>✺</> <m>designer · 10:29</>")
    y += 3
    if asks:
        g.put(t, y, "<a>◆</> designer asks you on <a+u>#62</>")
        g.put(t, y + 1, "<a>◆</> developer asks you on <a+u>#61</>")
    return y + 3


def alt_linked(w, h):
    """A: the tabs stay; a row of the project's cards stands over its chat."""
    g = Grid(w, h)
    p = 30
    m = p + 4
    body = frame(
        g, OLD_TABS, 0, 3, "acme",
        "Ask Travis for something · @ another bot · / commands · ! shell",
        key(("⏎", "send"), ("esc", "screens, projects"), ("→", "its board"), ("↑", "your last message")),
        state(),
    )
    y = body.start + 1
    sidebar(g, y, p, True, "csv-export")
    g.put(m, y, "Customers can export their orders as CSV, so that their bookkeeping opens them without work by hand.", "m")
    g.put(m, y + 1, "Semicolons, not commas. It begins with one shop's orders of a month.", "m")
    y += 3
    g.put(m, y, "<b>ready</>  <a+u>#63</>      <b>in progress</>  <a+u>#61</> <a>◆</>  <a+u>#62</> <a>◆</>      <b>done</>  <a+u>#58</>")
    y += 2
    g.put(m + 2, y, "<m>✓ #58 done ·</> <lime>✢</> <m>developer · yesterday 15:20</>")
    g.bar(m, y + 1, "#24272d")
    g.put(m + 2, y + 1, "Paginated GET /orders, with 3 tests.")
    y += 3
    chat_lines(g, m, y)
    return g


BOARD = [
    ("backlog", []),
    ("ready", [(63, ["Document the CSV", "columns"], "<lime>✢</>  <m>waits for #61</>")]),
    ("in progress", [
        (61, ["Export endpoint GET", "/orders.csv"], "<lime>✢</>  <m>developer ·</> <a>◆ asks you</>"),
        (62, ["Export button"], "<violet>✺</>  <m>designer ·</> <a>◆ asks you</>"),
    ]),
    ("review", []),
    ("done", [(58, ["Paginate GET /orders"], "<lime>✢</>  <m>developer</>")]),
]


def alt_stacked(w, h):
    """B: a project is one page, its board in columns over its chat."""
    g = Grid(w, h)
    p = 30
    m = p + 4
    body = frame(
        g, NEW_TABS, 1, 3, "acme",
        "Ask Travis for something in csv-export · @ another bot · / commands",
        key(("⏎", "send"), ("esc", "its board, projects"), ("^j/^k", "next project")),
        state(),
    )
    y = body.start + 1
    sidebar(g, y, p, False, "csv-export")
    each = (w - 3 - m) // 5
    for i, (column, cards) in enumerate(BOARD):
        x = m + i * each
        g.put(x, y, f"<b>{column}</> <m>{len(cards)}</>")
        row = y + 2
        for n, title, facts in cards:
            done = column == "done"
            for j, line in enumerate(title):
                if j == 0:
                    g.put(x, row, f"<m>#{n}</> " + (f"<m>{line}</>" if done else f"<b>{line}</>"))
                else:
                    g.put(x + 4, row + j, f"<b>{line}</>")
            g.put(x + 1, row + len(title), facts)
            row += len(title) + 2
    y += 10
    g.put(m, y, "─" * (w - 3 - m), "rule")
    y += 2
    g.put(m, y, "Customers can export their orders as CSV, so that their bookkeeping opens them without work by hand.", "m")
    g.put(m, y + 1, "Semicolons, not commas. It begins with one shop's orders of a month.", "m")
    y += 3
    chat_lines(g, m, y, asks=False)
    return g


PAGES = {
    "r1-travis": travis,
    "r2-project": project,
    "r3-card": lambda w, h: project(w, h, 61),
    "r4-projects": overview,
}
ALTS = {"a-linked-tabs": alt_linked, "b-board-over-chat": alt_stacked}

if __name__ == "__main__":
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    made = []
    for name, draw in PAGES.items():
        for w, h in [(80, 24), (164, 44)]:
            made.append((f"{name}-{w}x{h}", draw(w, h)))
    for name, draw in ALTS.items():
        made.append((f"{name}-164x44", draw(164, 44)))
    for name, g in made:
        (out / f"{name}.html").write_text(g.html())
        (out / f"{name}.txt").write_text(g.text() + "\n")
        print(name, g.w, g.h)
