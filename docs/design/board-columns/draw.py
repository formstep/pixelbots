"""Draws the board with a project's own columns (ADR 39), on the grid and
with the parts of the read-only mockups.

    python3 docs/design/board-columns/draw.py <folder for the pages>
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "read-only"))
sys.dont_write_bytecode = True

import draw  # noqa: E402
from draw import ACCENT, MARGIN, MUTED, RULE, TEXT  # noqa: E402

draw.WHERE = "birddog / prospects"
draw.BOTS = {
    "lead": ("◇", draw.SKY),
    "customer-scout": ("✢", draw.LIME),
    "link-scout": ("✦", draw.ROSE),
    "reddit-scout": ("❖", draw.VIOLET),
    "ai-watcher": ("❋", draw.TEAL),
    "writer": ("✧", draw.ORCHID),
}
draw.ITEMS = [("proposal", "change the columns of prospects", "lead · 10:43")]

# The narrowest a column gets before one is left out: five fit in 120, as today.
NARROWEST = 24
# A column: its name, what coming into it starts, how many cards it holds,
# whether it counts as done, and the cards that show: number, title, who.
COLUMNS = [
    ("Found", "", 4, False, [
        ("#47", "Northwind Accounting", "unassigned"),
        ("#46", "Fabrikam Automation", "unassigned"),
        ("#45", "Contoso Legal", "unassigned"),
        ("#44", "Tailspin HR", "unassigned"),
    ]),
    ("Draft it", "starts writer", 1, False, [("#42", "Wingtip Onboarding", "unassigned")]),
    ("To send", "", 2, False, [
        ("#41", "Litware Agency", "you"),
        ("#39", "Adatum Payroll", "you"),
    ]),
    ("Sent", "", 3, False, [
        ("#36", "Proseware Studio", "you"),
        ("#35", "Woodgrove Advisors", "you"),
        ("#33", "Lucerne Clinics", "you"),
    ]),
    ("Follow up", "starts writer", 1, False, [("#29", "Trey Research", "unassigned")]),
    ("Customer", "", 2, True, [
        ("#24", "Alpine Ski House", "you"),
        ("#17", "Margie's Travel", "you"),
    ]),
    ("Declined", "", 9, True, []),
]
KEYS = [("←/→", "column"), ("↑/↓", "card"), ("⏎", "open"), ("c", "comment"), ("v", "details"), ("tab", "write")]


def shown(current, width):
    """The first column shown and how many: as many as fit, never fewer than
    a narrow terminal shows today, the current one near the middle."""
    least = 3 if width >= 60 else 1
    count = min(max(width // NARROWEST, least), len(COLUMNS))
    first = min(max(current - count // 2, 0), len(COLUMNS) - count)
    return first, count


def columns(s, top, current, pad):
    """The columns from row `top` on, the first card of `current` picked."""
    first, count = shown(current, s.w)
    even, spare = divmod(s.w, count)
    x = 0
    for i in range(count):
        name, starts, cards, done, listed = COLUMNS[first + i]
        width = even + (i < spare)
        edge = x + MARGIN
        end = edge
        if i == 0 and first > 0:
            end = s.put(top, end, "‹ ", MUTED)
        end = s.parts(top, end, (name, TEXT, True), (f" {cards}", MUTED))
        if i == count - 1 and first + count < len(COLUMNS):
            s.put(top, end, " ›", MUTED)
        s.put(top + 1, edge, starts, MUTED)
        row = top + 2 + pad
        for n, (number, title, who) in enumerate(listed):
            if first + i == current and n == 0:
                s.fill(row, x, width, RULE)
                s.fill(row + 1, x, width, RULE)
                s.put(row, x + 1, "›", ACCENT)
            after = s.put(row, edge, number + " ", MUTED)
            room = x + width - 1 - after
            assert len(title) <= room, f"{title}: {len(title)} in {room}"
            s.put(row, after, title, MUTED if done else TEXT, not done)
            s.put(row + 1, edge, who, MUTED)
            row += 3
        x += width


def board():
    s = draw.Screen(164, 40, "the board of prospects, with its own columns")
    draw.chrome(s, "board", 1, [*KEYS, ("esc", "screens")], "● Forge is on · no bot working")
    s.parts(3, MARGIN, ("prospects", TEXT, True), (" · 22 cards", MUTED),
            ("   backlinks 14   reddit-signals 8   ai-answers 5", MUTED))
    columns(s, 5, 2, 1)
    top = draw.prompt(s, "Ask lead about #41 · @ another bot · / commands")
    row = top - 7
    s.put(row - 1, 0, "─" * s.w, RULE)
    s.put(row + 1, MARGIN, "#41 Litware Agency", TEXT, True)
    s.parts(row + 2, MARGIN, ("labels".ljust(12), MUTED), ("agency", TEXT))
    s.parts(row + 3, MARGIN, ("last".ljust(12), MUTED), ("writer moved it from Draft it to To send · 09:52", TEXT))
    return s


def small():
    s = draw.Screen(80, 24, "the board of prospects at 80x24")
    draw.chrome(s, "board", 1, KEYS[:4] + KEYS[5:], "● on")
    s.parts(2, MARGIN, ("prospects", TEXT, True), (" · 22 cards · 3 of 4", MUTED))
    columns(s, 3, 3, 0)
    s.put(16, 0, "─" * s.w, RULE)
    s.put(17, MARGIN, "#36 Proseware Studio", TEXT, True)
    s.parts(18, MARGIN, ("last".ljust(12), MUTED), ("you moved it from To send to Sent · dec 19", TEXT))
    draw.prompt(s, "Ask lead about #36 · @ another bot", rows=1)
    return s


def ask():
    keys = [("y", "change them"), ("n", "don't"), ("e", "say what to change"), ("o", "its message"), ("esc", "back to the chat")]
    s, left, top = draw.waiting("waiting, a bot proposes a board's columns", 0, keys)
    box = [
        draw.plain("boards.toml"),
        [],
        draw.changed(12, "", "[[board]]"),
        draw.changed(13, "", 'project = "prospects"'),
        draw.changed(14, "", "columns = ["),
        draw.changed(15, "", '  { name = "Found", as = "backlog" },'),
        draw.changed(16, "", '  { name = "Draft it", as = "ready" },'),
        draw.changed(17, "", '  { name = "To send", as = "in_progress" },'),
        draw.changed(18, "", '  { name = "Sent", as = "review" },'),
        draw.changed(19, "+", '  { name = "Follow up", as = "review" },'),
        draw.changed(20, "-", '  { name = "Closed", as = "done" },'),
        draw.changed(20, "+", '  { name = "Customer", as = "done" },'),
        draw.changed(21, "+", '  { name = "Declined", as = "done", id = "closed" },'),
        draw.changed(22, "", "]"),
    ]
    facts = [
        ("adds", draw.plain("Follow up, a column of its own, and Customer, which counts as done")),
        ("renames", draw.plain("Closed to Declined, with its 11 cards")),
        ("starts", draw.plain("nothing: only Draft it starts a bot, as now")),
    ]
    answers = [("y", "change them", "", False), ("n", "don't", "", False), ("e", "say what to change", "", False)]
    draw.card(s, top, left, "lead wants to change the columns of prospects", box, facts, None, answers)
    return s


PAGES = {"Board": board, "BoardSmall": small, "AskColumns": ask}

if __name__ == "__main__":
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    for name, page in PAGES.items():
        screen = page()
        (out / f"{name}.html").write_text(screen.page())
        print(name, f"{screen.w}x{screen.h}")
