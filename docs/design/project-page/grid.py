"""A character grid drawn as the TUI's own pictures are: one span for each cell.

Text is written with marks: `<b>bold</>`, `<m>muted</>`, `<a>accent</>`; several
join with `+` (`<sky+b>`). `u` underlines, `i` is italic. A row is lit with `lit`.
Writing past the right edge raises, so nothing is cut unseen.
"""
import html
import re

CANVAS, PANEL, RULE = "#101114", "#1b1d22", "#24272d"
COLORS = {
    "t": "#d9dbe0", "m": "#8e929b", "a": "#d9a55b", "g": "#86c79a", "r": "#e39187",
    "sky": "#7fb4e0", "violet": "#b79be8", "teal": "#6fc7c1", "rose": "#e59bc0",
    "lime": "#b5c86a", "orchid": "#d97fd9", "h": "#a4b4f4", "c": "#8ccbda",
    "rule": RULE,
}
MARK = re.compile(r"<([a-z+/]*)>")


class Grid:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.cells = [[(" ", COLORS["t"], CANVAS, "") for _ in range(w)] for _ in range(h)]

    def put(self, x, y, text, base="t"):
        """Write marked `text` from column x of row y; the column after it."""
        style = base
        at = 0
        for found in list(MARK.finditer(text)) + [None]:
            end = found.start() if found else len(text)
            x = self._plain(x, y, text[at:end], style)
            if found:
                style = base if found.group(1) == "/" else found.group(1)
                at = found.end()
        return x

    def _plain(self, x, y, text, style):
        parts = style.split("+")
        color = next((COLORS[p] for p in parts if p in COLORS), COLORS["t"])
        extra = ""
        if "b" in parts:
            extra += ";font-weight:700"
        if "i" in parts:
            extra += ";font-style:italic"
        if "u" in parts:
            extra += ";text-decoration:underline"
        for ch in text:
            if not (0 <= x < self.w and 0 <= y < self.h):
                raise ValueError(f"row {y}: {text!r} passes the edge at column {x}")
            _, _, bg, _ = self.cells[y][x]
            self.cells[y][x] = (ch, color, bg, extra)
            x += 1
        return x

    def right(self, x_end, y, text, base="t"):
        """Write `text` so that it ends before column x_end."""
        width = len(MARK.sub("", text))
        self.put(x_end - width, y, text, base)

    def lit(self, y, x0, x1, bg=RULE):
        for x in range(x0, x1):
            ch, color, _, extra = self.cells[y][x]
            self.cells[y][x] = (ch, color, bg, extra)

    def bar(self, x, y, color):
        """A solid bar of one cell: a background, as Theme::solid draws it."""
        self.cells[y][x] = (" ", color, color, "")

    def rule(self, y, thick=None):
        self.put(0, y, "─" * self.w, "rule")
        if thick:
            self.put(thick[0], y, "━" * (thick[1] - thick[0]), "a")

    def html(self):
        css = (
            "body{margin:0;background:#101114}"
            "pre{margin:0;font:13px/20px 'JetBrains Mono',Menlo,monospace;font-variant-ligatures:none}"
            "div{height:20px;white-space:pre}"
            "span{display:inline-block;height:20px;vertical-align:top;width:7.8px;overflow:visible}"
        )
        out = [f'<!DOCTYPE html><meta charset="utf-8"><style>{css}</style><pre>']
        for row in self.cells:
            assert len(row) == self.w
            spans = "".join(
                f'<span style="color:{c};background:{bg}{extra}">{html.escape(ch)}</span>'
                for ch, c, bg, extra in row
            )
            out.append(f"<div>{spans}</div>")
        assert len(self.cells) == self.h
        return "".join(out) + "</pre>"

    def text(self):
        return "\n".join("".join(c[0] for c in row).rstrip() for row in self.cells)
