#!/usr/bin/env python3
"""Drive the Forge TUI in a pseudo-terminal and print what it draws.

Usage:
    python3 scripts/drive_tui.py <forge binary> [step ...]

Steps, in order:
    "text"       type the text (escapes like "\\r" for Enter and "\\x1b" for Esc work)
    "wait:1.5"   let the screen update for 1.5 seconds
    "show:name"  print the screen under a heading; with FORGE_TUI_SHOTS=<folder> also
                 write it there as <name>.html, in the colors the TUI painted
    "until:text" let the screen update until it shows the text (at most 60 seconds)

Example (with a development daemon, never your real one):
    export FORGE_HOME=$(mktemp -d) FORGE_NO_LAUNCHD=1 FORGE_FAKE_DELAY_MS=50
    export FORGE_CLAUDE=$PWD/target/debug/forge-fake-claude
    target/debug/forge factory init /tmp/acme --bots all
    python3 scripts/drive_tui.py target/debug/forge "@developer hi" "\\r" "\\r" "wait:3" "show:reply"

Needs pyte (pip install pyte). The size is 90x26 unless FORGE_TUI_SIZE=WxH is set.

The HTML uses the design canvas's type (JetBrains Mono, else Menlo, 13px on 20px lines), so
it can be put beside docs/design/*.html. A cell the TUI didn't color gets the terminal's
own colors, which the TUI doesn't choose: FORGE_TUI_TERM_FG and FORGE_TUI_TERM_BG stand in
for them (set the background to something loud to find cells the TUI left unpainted).
"""

import fcntl
import html
import inspect
import os
import pty
import select
import signal
import struct
import sys
import termios
import time

import pyte


# The sixteen named colors, for the few cells that use them.
NAMED = {
    "black": "#1b1d23", "red": "#e06c75", "green": "#98c379", "brown": "#e5c07b",
    "blue": "#61afef", "magenta": "#c678dd", "cyan": "#56b6c2", "white": "#d7dae0",
    "brightblack": "#5c6370", "brightred": "#ef8a92", "brightgreen": "#b5e890",
    "brightbrown": "#f0d197", "brightblue": "#86c3f5", "brightmagenta": "#d99ee8",
    "brightcyan": "#7fd0db", "brightwhite": "#ffffff",
}
# How much taller a 20px line is than the font's own box characters (1.32em of 13px).
STRETCH = 1.17
PAGE = """<!DOCTYPE html><html><head><meta charset="utf-8">
<link href="https://fonts.googleapis.com/css2?family=JetBrains+Mono:wght@400;600&display=swap" rel="stylesheet">
<style>
body{{margin:0;background:{bg}}}
pre{{margin:0;font:13px/20px 'JetBrains Mono',Menlo,monospace;color:{fg};background:{bg};
font-variant-ligatures:none}}
pre div{{height:20px;white-space:pre;overflow:hidden}}
pre span{{display:inline-block;height:20px;vertical-align:top}}
pre span.box{{transform:scaleY({stretch})}}
</style></head><body><pre>{rows}</pre></body></html>
"""


def css_color(name: str, default: str) -> str:
    if name == "default":
        return default
    if name in NAMED:
        return NAMED[name]
    return "#" + name if len(name) == 6 else default


def write_html(screen: "pyte.Screen", path: str) -> None:
    """The screen as a page: one span per run of cells with the same look."""
    term_fg = os.environ.get("FORGE_TUI_TERM_FG", "#d7dae0")
    term_bg = os.environ.get("FORGE_TUI_TERM_BG", "#1b1d23")
    rows = []
    for y in range(screen.lines):
        line = screen.buffer[y]
        spans: list[tuple[tuple, str]] = []
        for x in range(screen.columns):
            cell = line[x]
            fg, bg = css_color(cell.fg, term_fg), css_color(cell.bg, term_bg)
            if cell.reverse:
                fg, bg = bg, fg
            look = (fg, bg, cell.bold, cell.underscore)
            text = cell.data or " "
            # A terminal draws box characters to fill the cell, so rules join
            # from row to row; a font on a taller line needs stretching.
            if "\u2500" <= text <= "\u257f":
                look = look + ("box",)
            if spans and spans[-1][0] == look:
                spans[-1] = (look, spans[-1][1] + text)
            else:
                spans.append((look, text))
        cells = []
        for look, text in spans:
            fg, bg, bold, underline = look[:4]
            style = f"color:{fg};background:{bg}"
            if bold:
                style += ";font-weight:600"
            if underline:
                style += ";text-decoration:underline"
            box = ' class="box"' if len(look) > 4 else ""
            cells.append(f'<span{box} style="{style}">{html.escape(text)}</span>')
        rows.append("<div>" + "".join(cells) + "</div>")
    with open(path, "w", encoding="utf-8") as page:
        page.write(PAGE.format(fg=term_fg, bg=term_bg, stretch=STRETCH, rows="".join(rows)))


def knowing_private(screen: pyte.Screen) -> pyte.Screen:
    """Make `screen` ignore the private sequences pyte doesn't take.

    pyte hands a private sequence (`CSI ? … m`, which an editor sends to set how keys are
    reported) to the handler of the public one with `private=True`, and most handlers,
    colors among them, don't take that argument: the TypeError would end the drive. A
    private sequence never means what the public one does, so it's left out.
    """

    def public_only(handler):
        def handle(*args, private=False, **more):
            if not private:
                handler(*args, **more)

        return handle

    for name in set(pyte.Stream.csi.values()):
        handler = getattr(screen, name)
        takes = inspect.signature(handler).parameters.values()
        if not any(p.name == "private" or p.kind is p.VAR_KEYWORD for p in takes):
            setattr(screen, name, public_only(handler))
    return screen


def main() -> None:
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    width, height = (int(n) for n in os.environ.get("FORGE_TUI_SIZE", "90x26").split("x"))
    env = dict(os.environ, TERM="xterm-256color", COLORTERM="truecolor")
    shots = os.environ.get("FORGE_TUI_SHOTS")

    pid, fd = pty.fork()
    if pid == 0:
        os.execvpe(sys.argv[1], [sys.argv[1]], env)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
    os.kill(pid, signal.SIGWINCH)

    screen = knowing_private(pyte.Screen(width, height))
    stream = pyte.ByteStream(screen)

    def pump(seconds: float) -> None:
        end = time.time() + seconds
        while time.time() < end:
            ready, _, _ = select.select([fd], [], [], 0.05)
            if ready:
                try:
                    stream.feed(os.read(fd, 65536))
                except OSError:
                    return

    pump(2.0)
    for step in sys.argv[2:]:
        if step.startswith("show:"):
            print(f"===== {step[5:]}")
            for line in screen.display:
                print(line.rstrip())
            if shots:
                write_html(screen, os.path.join(shots, step[5:] + ".html"))
        elif step.startswith("until:"):
            end = time.time() + 60
            while step[6:] not in "\n".join(screen.display):
                if time.time() > end:
                    sys.exit(f"the screen never showed {step[6:]!r}")
                pump(0.1)
        elif step.startswith("wait:"):
            pump(float(step[5:]))
        else:
            os.write(fd, step.encode().decode("unicode_escape").encode())
            pump(0.4)
    os.kill(pid, signal.SIGTERM)


if __name__ == "__main__":
    main()
