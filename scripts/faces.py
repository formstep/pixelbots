#!/usr/bin/env python3
"""Print the bots' faces, to see whether this terminal draws them.

    python3 scripts/faces.py            # one screen, in Forge's colors
    python3 scripts/faces.py --plain    # the same without color
    python3 scripts/faces.py --move     # developer looks left and right, until ^c

For card #195: nobody has checked that sextants draw in iTerm2, Terminal.app and Ghostty. It writes no
file, and goes once the faces are in crates/forge/src/tui/view/avatar.rs.
"""

import argparse
import os
import shutil
import sys
import time
from collections import namedtuple
from itertools import cycle, zip_longest

WIDTH = 100

# As in crates/forge/src/tui/theme.rs.
CANVAS, PANEL = (0x10, 0x11, 0x14), (0x1B, 0x1D, 0x22)
TEXT, MUTED, ACCENT = (0xD9, 0xDB, 0xE0), (0x8E, 0x92, 0x9B), (0xD9, 0xA5, 0x5B)
GOOD, BAD = (0x86, 0xC7, 0x9A), (0xE3, 0x91, 0x87)
HUES = [(0x7F, 0xB4, 0xE0), (0xB7, 0x9B, 0xE8), (0x6F, 0xC7, 0xC1),
        (0xE5, 0x9B, 0xC0), (0xB5, 0xC8, 0x6A), (0xD9, 0x7F, 0xD9),
        (0x8E, 0x8E, 0xBE), (0xA3, 0xED, 0xF7), (0xF2, 0xF0, 0x6E),
        (0xA8, 0x82, 0xA6), (0x8D, 0x96, 0x07), (0xC8, 0xC8, 0xF8)]

# The order is part of the design: a bot's id picks by number.
Face = namedtuple("Face", "name top feet sextants quadrants")
FACES = [
    Face("robot", "######", "##..##", "\U0001FB34\U0001FB0E\U0001FB38", "█▀█"),
    Face("hound", "#....#", "##..##", "\U0001FB32\U0001FB0B\U0001FB37", "▙█▟"),
    Face("mouse", "##..##", ".#..#.", "\U0001FB25\U0001FB0B\U0001FB19", "▚▀▞"),
    Face("cat", "#....#", ".####.", "\U0001FB23\U0001FB39\U0001FB18", "▚▄▞"),
    Face("block", "######", ".####.", "\U0001FB25\u2588\U0001FB19", "▜█▛"),
    Face("squid", ".####.", "#....#", "\U0001FB14\U0001FB0E\U0001FB27", "▞▀▚"),
    Face("bear", "##..##", "######", "\U0001FB34\U0001FB39\U0001FB38", "█▄█"),
    Face("fox", "##..##", "..##..", "\U0001FB06\U0001FB39\U0001FB0A", "▀▄▀"),
    Face("chick", ".####.", ".#..#.", "\U0001FB24\U0001FB0E\U0001FB17", "▐▀▌"),
    Face("dome", ".####.", "######", "\U0001FB33\u2588\U0001FB36", "▟█▙"),
    Face("bug", ".#..#.", ".####.", "\U0001FB24\U0001FB39\U0001FB17", "▐▄▌"),
    Face("beetle", ".#..#.", "##..##", "\U0001FB33\U0001FB0B\U0001FB36", "▞▄▚"),
]

STILL, LOOKS = "#.##.#", ("####.#", "#.####")
# Two of the TUI's ticks for each of the four.
LOOKING, SECONDS = (STILL, LOOKS[0], STILL, LOOKS[1]), 0.44

BOTS = ["lead", "designer", "developer", "domain-expert", "ios-designer", "ios-developer", "qa", "retro-bot", "reviewer"]

# Some cells of a row. A face in a lit row isn't reversed where there's no color.
Cells = namedtuple("Cells", "text color bold lit face", defaults=(TEXT, False, False, False))


def small(face, eyes):
    """A face in sextants, three cells."""
    cells = []
    for at in (0, 2, 4):
        pixels = face.top[at:at + 2] + eyes[at:at + 2] + face.feet[at:at + 2]
        bits = sum(1 << i for i, pixel in enumerate(pixels) if pixel == "#")
        # Four of the 64 are older characters, and have no place among the sextants.
        older = {0: " ", 21: "▌", 42: "▐", 63: "█"}
        cells.append(older.get(bits) or chr(0x1FB00 + bits - 1 - (bits > 21) - (bits > 42)))
    return "".join(cells)


def big(face):
    """A face in half blocks, two rows of six cells."""
    halves = {"##": "█", "#.": "▀", ".#": "▄", "..": " "}
    return ["".join(halves[a + b] for a, b in zip(*rows)) for rows in ((face.top, STILL), (face.feet, "......"))]


def looks_of(bots):
    """Each bot's face and hue, picked as forge-core/src/face.rs does: from its id, or the next free one."""
    def around(start, count):
        return [(start + n) % count for n in range(count)]

    def free(numbers, taken):
        return next((n for n in numbers if n not in taken), numbers[0])

    faces, hues = [], []
    for bot in sorted(bots):
        h = 0xCBF29CE484222325
        for byte in bot.encode():
            h = (h ^ byte) * 0x100000001B3 % 2**64
        h %= 1_000_003
        faces.append(free(around(h, 12), faces))
        six = around(h // 12, 6)
        hues.append(free(six + [n + 6 for n in six], hues))
    return {bot: (FACES[face], HUES[hue]) for bot, face, hue in zip(sorted(bots), faces, hues)}


def pad(row, width, lit=False):
    return [*row, Cells(" " * (width - sum(len(cells.text) for cells in row)), lit=lit)]


def beside(*blocks):
    """Blocks of rows next to each other, each given with its width."""
    rows = zip_longest(*(rows for rows, _ in blocks), fillvalue=[])
    return [[cells for row, (_, width) in zip(parts, blocks) for cells in pad(row, width)] for parts in rows]


def said(words, color=MUTED):
    return [Cells(words, color)]


def the_twelve():
    bar = Cells("│", MUTED)
    rows = [said("   the twelve still   looks           quadrants")]
    for n, face in enumerate(FACES):
        row = [Cells(f"   {face.name:<11}")]
        for text in (face.sextants, *(small(face, eyes) for eyes in LOOKS), face.quadrants):
            row += [bar, Cells(text, HUES[n]), bar, Cells("   ")]
        rows.append(row)
    large = [said("big, in half blocks")]
    for first in range(0, 12, 4):
        four = list(enumerate(FACES))[first:first + 4]
        large.append([Cells(f"{face.name:<11}", MUTED) for _, face in four])
        large += [[Cells(f"{big(face)[row]:<11}", HUES[n]) for n, face in four] for row in (0, 1)]
        large.append([])
    return beside((rows, 54), (large[:-1], WIDTH - 54))


def every_sextant():
    rows = ["".join(chr(0x1FB00 + n) for n in range(first, first + 30)) for first in (0, 30)]
    return [[Cells(f"   {label:<11}", MUTED), Cells(row), Cells("│", MUTED)] for label, row in zip(("all 60", ""), rows)]


def the_sidebar(team, eyes):
    def row(bot, sextants):
        face, hue = team[bot]
        lit = bot == "developer"
        shown = small(face, eyes if lit else STILL) if sextants else face.quadrants
        cells = [Cells(" › " if lit else "   ", ACCENT, lit=lit), Cells(shown, hue, lit=lit, face=True),
                 Cells(f" {bot}", bold=lit, lit=lit)]
        return [*pad(cells, 29, lit), Cells("│", MUTED)]

    spaced = [said("a blank row between")]
    for bot in BOTS[:4]:
        spaced += [row(bot, True), []]
    return beside(([said("   sidebar, sextants"), *(row(bot, True) for bot in BOTS)], 33),
                  ([said("   sidebar, quadrants"), *(row(bot, False) for bot in BOTS)], 33),
                  (spaced[:-1], WIDTH - 66))


def in_use(team):
    def face(bot):
        return Cells(team[bot][0].sextants, team[bot][1])

    marks = [said("   what a bot is doing")]
    for bot, mark, color in (("developer", "●", GOOD), ("qa", "…", MUTED), ("reviewer", "■", BAD), ("lead", " ", TEXT)):
        marks.append([Cells("   "), face(bot), Cells(f" {mark} ", color), Cells(bot)])
    working = Cells("● working", GOOD)
    card = [said("a card"), said("#83 Semicolons, not commas", TEXT), [face("developer"), Cells(" "), working]]
    head = [said("over a message"), [face("developer"), Cells(" "), Cells("developer", team["developer"][1], bold=True),
                                     Cells("  "), working]]
    return beside((marks, 33), (card, 33), (head, WIDTH - 66))


def screen(eyes=STILL):
    size = shutil.get_terminal_size()
    names = ("TERM_PROGRAM", "TERM_PROGRAM_VERSION", "TERM")
    about = "   ".join([*(f"{name} {os.environ.get(name) or 'not set'}" for name in names), f"{size.columns}×{size.lines}"])
    team = looks_of(BOTS)
    return [said(f"   {about}"[:WIDTH]), [], *the_twelve(), [], *every_sextant(), [], *the_sidebar(team, eyes), [], *in_use(team)]


def drawn(rows, plain):
    def color(kind, rgb):
        return f"{kind};2;{rgb[0]};{rgb[1]};{rgb[2]}"

    def cells(c):
        codes = ["1"] if c.bold else []
        if not plain:
            codes += [color(38, c.color), color(48, PANEL if c.lit else CANVAS)]
        elif c.lit and not c.face:
            codes.append("7")
        return f"\x1b[{';'.join(codes)}m{c.text}\x1b[0m" if codes else c.text

    return "".join("".join(map(cells, pad(row, WIDTH))) + "\n" for row in rows)


def move(plain):
    """Draw it again and again on the terminal's other screen, and give yours back."""
    try:
        sys.stdout.write("\x1b[?1049h\x1b[?25l\x1b[2J")
        for eyes in cycle(LOOKING):
            sys.stdout.write("\x1b[H" + drawn(screen(eyes), plain))
            sys.stdout.flush()
            time.sleep(SECONDS)
    except KeyboardInterrupt:
        pass
    finally:
        sys.stdout.write("\x1b[0m\x1b[?25h\x1b[?1049l")
        sys.stdout.flush()


def main():
    options = argparse.ArgumentParser(description="Print the bots' faces, to see whether this terminal draws them.")
    options.add_argument("--plain", action="store_true", help="without color")
    options.add_argument("--move", action="store_true", help="developer looks left and right, until ^c")
    options = options.parse_args()
    for face in FACES:
        assert small(face, STILL) == face.sextants, f"{face.name}'s characters aren't its pixels"

    rows = screen()
    if sys.stdout.isatty():
        # A row more for the prompt that comes after it.
        size, high = shutil.get_terminal_size(), len(rows) + 1
        if size.columns < WIDTH or size.lines < high:
            sys.exit(f"Make the window at least {WIDTH}×{high} first: it's {size.columns}×{size.lines}.")
    elif options.move:
        sys.exit("--move needs a terminal.")
    if options.move:
        move(options.plain)
    else:
        sys.stdout.write(drawn(rows, options.plain))


if __name__ == "__main__":
    main()
