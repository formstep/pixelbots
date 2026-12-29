"""Cell-grid primitives for these static mockups only; no terminal or file APIs."""
from dataclasses import dataclass
from html import escape
import textwrap
import unicodedata


def cells(text):
    return sum(0 if unicodedata.combining(c) else
               2 if unicodedata.east_asian_width(c) in ('F', 'W') else 1 for c in text)


def wrapped(text, width):
    """Fixture words wrap with no inserted hyphens; not Forge's shared wrapper."""
    if cells(text) != len(text):
        raise ValueError('mock fixture must use single-cell characters')
    return textwrap.wrap(text, width, break_long_words=True, break_on_hyphens=False) or ['']


@dataclass(frozen=True)
class Part:
    text: str
    role: str = 'text'
    # Inline fixture styles: start/end character offsets, then a Theme role.
    styles: tuple[tuple[int, int, str], ...] = ()

    def prefixed(self, prefix):
        return Part(prefix + self.text, self.role,
                    tuple((start + len(prefix), end + len(prefix), role) for start, end, role in self.styles))


class Grid:
    def __init__(self, width, height, mode='color'):
        self.width = width
        self.height = height
        self.mode = mode
        self.rows = [[(' ', 'text') for _ in range(width)] for _ in range(height)]

    def put(self, x, y, text, role='text'):
        if x < 0 or y < 0 or y >= self.height or x + cells(text) > self.width:
            raise ValueError(f'grid overflow at {x},{y}: {text!r} in {self.width}x{self.height}')
        if cells(text) != len(text):
            raise ValueError('mock fixture must use single-cell characters')
        for at, char in enumerate(text, x):
            previous = self.rows[y][at][1].split()
            background = next((r for r in previous if r in ['picked', 'sidebar-picked', 'panel']), None)
            combined = f'{background} {role}' if background and background not in role.split() else role
            self.rows[y][at] = (char, combined)

    def rule(self, x, y, width):
        self.put(x, y, '─' * width, 'rule')

    def lines(self):
        return [''.join(c for c, _ in row) for row in self.rows]

    def html(self):
        lines = []
        for row in self.rows:
            runs = []
            last = None
            text = ''
            for char, role in row + [('', None)]:
                if role != last and text:
                    runs.append(f'<span class="{last}" style="width:{len(text)}ch">{escape(text)}</span>')
                    text = ''
                last = role
                text += char
            lines.append('<div class="line">' + ''.join(runs) + '</div>')
        return '\n'.join(lines)


def prose(text, width, role='text', prefix=''):
    return [Part(prefix + line, role) for line in wrapped(text, width - cells(prefix))]


def window(lines, height, position='base'):
    """A discrete scroll drawing, with truthful counts of undisplayed fixture rows."""
    if len(lines) <= height:
        return lines
    if height < 3:
        raise ValueError('preview has no reading room')
    if position == 'end':
        skipped = len(lines) - height + 1
        return [Part(f'… {skipped} lines above · pgup', 'muted')] + lines[-(height - 1):]
    if position == 'middle':
        first = max(1, (len(lines) - height) // 2)
        count = height - 2
        return ([Part(f'… {first} lines above · pgup', 'muted')] + lines[first:first + count] +
                [Part(f'… {len(lines) - first - count} more lines · pgdn', 'muted')])
    return lines[:height - 1] + [Part(f'… {len(lines) - height + 1} more lines · pgdn', 'muted')]
