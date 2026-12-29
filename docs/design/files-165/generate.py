"""Build local, inert HTML drawings. No viewers, browser automation or app calls."""
import argparse
from html import escape
import json
from pathlib import Path

from layout import drawing
from scenes import REPRESENTATIVES, SCENES

ROOT = Path(__file__).resolve().parent
CSP = "default-src 'none'; style-src 'self' 'unsafe-inline'; img-src 'self'; base-uri 'none'; form-action 'none'"


def variants():
    result = [(name, width, height, mode) for name in SCENES
              for width, height in [(80, 24), (140, 32)] for mode in ['color', 'no-color']]
    result += [(name, width, height, mode) for name in REPRESENTATIVES
               for width, height in [(60, 20), (120, 32)] for mode in ['color', 'no-color']]
    return result


def head(title, css):
    return ('<!doctype html>\n<html lang="en"><head><meta charset="utf-8">'
            '<meta name="viewport" content="width=device-width, initial-scale=1">'
            f'<meta http-equiv="Content-Security-Policy" content="{escape(CSP, quote=True)}">'
            f'<title>{escape(title)}</title><link rel="stylesheet" href="{css}"></head>')


KEYS = """<details><summary>Drawing key — proposed keyboard, mouse, focus and return</summary>
<p>All controls inside the frame are inert spans, not working links. ↑/↓ selects without opening;
Enter or an underlined filename would safely open in an eligible default viewer, or reveal an unsafe/unknown
kind in Finder. r is separate Finder reveal on Files/Knowledge; on a failed source read it is r retry.
o uses an exact recorded source message; card-only uses o card. #85 is an ordinary card link, not an external file.
No source means no source action. pgup/pgdn and home/end read the preview; v shows source and facts,
not a version browser. tab focuses the existing composer; esc follows the existing outward route.</p>
<p>Clicking the rest of a row selects only. The wheel reads its pane; overflow rows would be clickable.
No click sends a message, answers a request, starts a bot or changes a routine. /open would list only registered
conversation outputs, never paths parsed from prose. Both picker specimens originate on card #83:
the board header and card prompt remain, and esc card restores that card's scroll and draft.
This command, source navigation, output indexing,
viewer opening and Finder reveal are future proposals, not shipped features.</p>
<p>Source jumps open the real card/chat in read focus with a muted “from files” line before the source author.
esc files restores selection, list/preview positions and draft. Deliberately choosing another place ends
that return. A changed maintained text returns at its newest version and nearest valid reading position;
the source jump stays bound to the invoked version. External viewer return leaves Forge's selection,
preview, focus and draft unchanged. No old keypress can answer an ask.</p>
<p>Knowledge remains shared in the factory, before factory in the sidebar; its prompt writes to lead.
Existing space pin and t folder view are unchanged and unwired. About is project routines and tokens,
not the factory used page or account limits. Prompt wrapping and growth stay on #139.</p></details>"""


def document(title, grid, mode, meta):
    description = SCENES.get(title, 'Escaped data sample.')
    geometry = f'{grid.width}×{grid.height} · {"NO_COLOR" if mode == "no-color" else "Theme color"}'
    return (head(f'#165 · {title} · {geometry}', '../terminal.css') +
            f'<body class="sheet {mode}"><header class="caption"><a href="../index.html">Local index</a>'
            f'<h1>{escape(title)}</h1><p>{escape(geometry)} — static drawing only; future behavior is proposed.</p>'
            f'<p>{escape(description)}</p></header>' +
            f'<main><div class="terminal {mode}" role="img" aria-label="{escape(title)}; {geometry}" '
            f'data-cols="{grid.width}" data-rows="{grid.height}" style="--cols:{grid.width};--rows:{grid.height}">\n' +
            grid.html() + '</div></main>' + KEYS +
            '<p class="caption">Discrete base/end/target states, not a working scroll view. '
            'No native behavior or visual approval is claimed.</p></body></html>\n')


def standin(which):
    viewer = which == 'mac-default-viewer'
    title = 'Mac default viewer — drawing only.' if viewer else 'Show in Finder — drawing only.'
    if viewer:
        contents = ('<div class="system-title">Preview · orders.png</div>'
                    '<div class="preview"><img src="orders.svg" alt="Existing fictional shop Orders mock A, Export CSV in the toolbar"></div>')
    else:
        contents = ('<div class="system-title">Finder · Forge exported copies</div>'
                    '<div class="finder"><aside>Favorites<br><br>Recents<br>Desktop<br>Downloads</aside>'
                    '<div><p>Name　　　　　　　　　Kind</p><p class="finder-selected">orders.png　　　　　PNG image</p>'
                    '<p class="system-note">Exported copy selected</p></div></div>')
    return (head(title, 'terminal.css') + '<body class="system-sheet"><header class="caption"><a href="index.html">Local index</a>'
            f'<h1>{title}</h1><p>Proposed future behavior. Static system stand-in, not a terminal pane.</p></header>'
            '<figure class="system-window">' + contents + '</figure>'
            '<p class="caption">Forge remains on its selected orders.png item behind this window. '
            'Returning preserves selection, preview position, focus and draft. Nothing here opens, exports, '
            'reveals or executes any file. The drawing reuses only the fictional asset already in the iPhone mockups.</p>'
            '<p class="caption">Opening requires verified supported bytes and an eligible safe viewer. Unknown kinds, '
            'active content, executables and executable associations would be shown in Finder instead. '
            'An extension alone is not enough. No file handling policy is implemented.</p></body></html>\n')


def outputs():
    result = {}
    manifest = []
    for name, width, height, mode in variants():
        grid, meta = drawing(name, width, height, mode)
        path = f'{width}x{height}-{mode}/{name}.html'
        result[path] = document(name, grid, mode, meta)
        manifest.append({'path': path, 'scene': name, 'width': width, 'height': height, 'mode': mode, **meta})
    for which in ['mac-default-viewer', 'mac-reveal-finder']:
        result[which + '.html'] = standin(which)
    intro = (head('#165 terminal drawings · local index', 'terminal.css') +
             '<body class="index"><h1>#165 · terminal Files, Knowledge and About</h1>'
             '<p>Local static drawings from designer run 832, corrected after run 838 and the three-row selection check, on base 141172fa. '
             'Not an implementation, specification amendment or visual sign-off.</p>'
             '<p>Every state: 80×24 and 140×32, Theme color and NO_COLOR. Representative 60×20 and 120×32 states follow. '
             'Sidebar starts at 110; split starts at 140 (64/1/45 page cells); otherwise stacked. '
             'Files list ≤ one third of reserved body, Knowledge ≤ one half.</p>'
             '<p>Use the browser at 100% zoom with a system monospace font; the frames are fixed cell grids, '
             'not responsive phone drawings. Captions and instructions are outside each measured frame.</p>'
             '<p><a href="mac-default-viewer.html">Mac default viewer — drawing only</a> · '
             '<a href="mac-reveal-finder.html">Finder — drawing only</a> · '
             '<a href="README.md">Scope, current/future and remaining gaps</a> · '
             '<a href="review-838.md">Correction evidence and Rust comparison</a> · '
             '<a href="coverage.json">Exact coverage manifest</a></p><table><thead><tr>'
             '<th>State</th><th>Coverage</th><th>Drawings</th></tr></thead><tbody>')
    rows = []
    for name, description in SCENES.items():
        entries = [entry for entry in manifest if entry['scene'] == name]
        links = ' · '.join(f'<a href="{entry["path"]}">{entry["width"]}×{entry["height"]} {entry["mode"]}</a>' for entry in entries)
        rows.append(f'<tr><th>{name}</th><td>{escape(description)}</td><td>{links}</td></tr>')
    result['index.html'] = intro + '\n'.join(rows) + '</tbody></table>' + KEYS + '</body></html>\n'
    result['coverage.json'] = json.dumps({'base': '141172fa', 'handoff': 'designer run 832',
                                         'corrections': 'designer run 838; operator three-row selection verification',
                                         'structural_matrix': {'scenes': len(SCENES), 'sizes': [[60, 20], [80, 24], [120, 32], [140, 32]],
                                                               'modes': ['color', 'no-color'], 'grids': len(SCENES) * 8},
                                         'status': 'drawing only; no visual sign-off',
                                         'terminal_drawings': manifest,
                                         'system_standins': ['mac-default-viewer.html', 'mac-reveal-finder.html']}, indent=2) + '\n'
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group()
    action.add_argument('--check', action='store_true', help='check without writing')
    action.add_argument('--print', dest='printed', choices=list(SCENES), help='print a fixture grid without writing')
    parser.add_argument('--width', type=int, choices=[60, 80, 120, 140], default=80)
    parser.add_argument('--height', type=int, choices=[20, 24, 32], default=24)
    parser.add_argument('--mode', choices=['color', 'no-color'], default='color')
    args = parser.parse_args()
    if args.printed:
        grid, _ = drawing(args.printed, args.width, args.height, args.mode)
        print('\n'.join(grid.lines()))
        return
    files = outputs()
    failures = []
    for name, content in files.items():
        path = ROOT / name
        if args.check:
            if not path.exists() or path.read_text() != content:
                failures.append(name)
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content)
    if failures:
        raise SystemExit('stale or absent drawings: ' + ', '.join(failures))
    print(f'{"Checked" if args.check else "Generated"} {len(variants())} terminal drawings, 2 system stand-ins, index and coverage manifest.')


if __name__ == '__main__':
    main()
