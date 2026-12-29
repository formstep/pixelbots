"""Structural checks for inert drawings, not tests of Forge's behavior."""
import unittest
from html.parser import HTMLParser
from pathlib import Path

import generate
from grid import Grid, cells
from scenes import SCENES


class Markup(HTMLParser):
    def __init__(self):
        super().__init__()
        self.tags = []
        self.attributes = []

    def handle_starttag(self, tag, attrs):
        self.tags.append(tag)
        self.attributes.extend(attrs)


class Drawings(unittest.TestCase):
    def test_every_required_state_has_normal_and_narrow_in_both_modes(self):
        variants = generate.variants()
        for name in SCENES:
            for size in [(80, 24), (140, 32)]:
                for mode in ['color', 'no-color']:
                    self.assertIn((name, *size, mode), variants)
        self.assertIn(('project-picture', 60, 20, 'color'), variants)
        self.assertIn(('project-files', 120, 32, 'no-color'), variants)

    def test_exact_grids_and_reserved_composer(self):
        for name, width, height, mode in generate.variants():
            with self.subTest(name=name, width=width, mode=mode):
                grid, meta = generate.drawing(name, width, height, mode)
                self.assertEqual(len(grid.lines()), height)
                self.assertTrue(all(cells(line) == width for line in grid.lines()))
                self.assertEqual(meta['page_x'], 30 if width >= 110 else 0)
                self.assertEqual(meta['split'], width >= 140 and meta['kind'] in ['files', 'knowledge'])
                if meta.get('list_rows') and not meta['split']:
                    divisor = 2 if meta['kind'] == 'knowledge' else 3
                    self.assertLessEqual(meta['list_rows'], meta['body_rows'] // divisor)
                if meta['prompt_row'] is not None:
                    prompt = grid.lines()[meta['prompt_row']]
                    self.assertIn('Check the refund too.' if name == 'project-files-typing' else 'Write to ', prompt)
                    self.assertLess(meta['content_end'], meta['prompt_row'])
                if meta['split']:
                    self.assertEqual(meta['pane_columns'], [64, 1, 45])

    def test_overflow_is_an_error_not_silent_clipping(self):
        grid = Grid(4, 2)
        with self.assertRaises(ValueError):
            grid.put(0, 0, '12345')
        with self.assertRaises(ValueError):
            grid.put(0, 2, 'x')

    def test_sidebar_and_split_breakpoints_are_independent(self):
        for width in [109, 110, 120, 139, 140]:
            _, meta = generate.drawing('project-files', width, 32)
            self.assertEqual(meta['page_x'], 30 if width >= 110 else 0)
            self.assertEqual(meta['split'], width >= 140)

    def test_expired_or_unread_bytes_have_no_open_or_finder_hint(self):
        for name in ['project-picture-gone', 'project-file-loading', 'project-file-failed']:
            grid, meta = generate.drawing(name, 80, 24)
            text = '\n'.join(grid.lines())
            self.assertFalse(meta['retained'])
            self.assertNotIn('show in Finder', text)
            self.assertNotIn('⏎ open', text)
            x = meta['page_x']
            row = next(row for row in grid.rows if row[x + 1][0] == '›')
            self.assertTrue(all('action' not in role for _, role in row))

    def test_standins_reuse_only_the_local_fictional_asset(self):
        for name in ['mac-default-viewer', 'mac-reveal-finder']:
            html = generate.standin(name)
            markup = Markup()
            markup.feed(html)
            self.assertIn('drawing only.', html)
            self.assertNotIn('script', markup.tags)
            for attr, value in markup.attributes:
                self.assertFalse(attr.startswith('on'))
                if attr in ['href', 'src']:
                    self.assertIn(value, ['index.html', 'terminal.css', 'orders.svg'])
        css = (Path(__file__).parent / 'terminal.css').read_text()
        self.assertNotIn('@import', css)
        self.assertNotIn('url(', css)

    def test_data_is_escaped_and_pages_have_no_live_actions(self):
        grid = Grid(80, 24)
        grid.put(0, 0, '<script>alert("x")</script>&')
        html = generate.document('escaped sample', grid, 'color', {})
        self.assertIn('&lt;script&gt;', html)
        for name, width, height, mode in generate.variants():
            grid, meta = generate.drawing(name, width, height, mode)
            markup = Markup()
            markup.feed(generate.document(name, grid, mode, meta))
            self.assertNotIn('script', markup.tags)
            self.assertNotIn('iframe', markup.tags)
            self.assertNotIn('button', markup.tags)
            for attr, value in markup.attributes:
                self.assertFalse(attr.startswith('on'))
                self.assertNotIn('file:', value or '')
                self.assertNotIn('javascript:', value or '')
                if attr == 'href':
                    self.assertIn(value, ['../index.html', '../terminal.css'])

    def test_semantics_and_end_targets(self):
        def shown(name, width=80, height=24):
            grid, _ = generate.drawing(name, width, height)
            return '\n'.join(grid.lines())
        for width, height in [(60, 20), (80, 24), (120, 32), (140, 32)]:
            for name in ['project-about', 'project-about-long']:
                self.assertIn('off after failing', shown(name, width, height))
            self.assertIn('31 oct 14:10', shown('project-files-many-end', width, height))
            self.assertIn('qa can use the same order on #85.', shown('file-source-card', width, height))
            self.assertIn('esc files', shown('file-source-card', width, height))
            self.assertIn('│', shown('project-file-markdown-end', width, height))
            self.assertIn('no email address.', shown('project-file-markdown-end', width, height))
        self.assertIn('december 2026', shown('project-files-many', 140, 32))
        self.assertIn('november 2026', shown('project-files-many', 140, 32))
        self.assertIn('october 2026', shown('project-files-many', 140, 32))
        self.assertIn('<script>', shown('project-file-literal'))
        self.assertNotIn('show in Finder', shown('project-picture-gone'))
        self.assertNotIn('⏎ open', shown('project-picture-gone'))
        self.assertNotIn('Written after', shown('knowledge'))
        pinned, _ = generate.drawing('knowledge-pinned', 140, 32)
        list_text = '\n'.join(line[30:94] for line in pinned.lines())
        self.assertNotIn('Glossary', list_text.split('Documents')[1].split('Decisions')[0])
        self.assertIn('that file was removed · its versions stay 30 days', shown('project-file-removed'))

    def test_composer_mark_and_recipient_keep_the_existing_text_column(self):
        for name, width, height, mode in generate.variants():
            grid, meta = generate.drawing(name, width, height, mode)
            if meta['prompt_row'] is None:
                self.assertNotIn('❯', '\n'.join(grid.lines()))
                continue
            x, y = meta['page_x'], meta['prompt_row']
            with self.subTest(name=name, width=width, mode=mode):
                self.assertEqual(grid.lines()[y][x:x + 3], ' ❯ ')
                self.assertEqual(grid.rows[y][x + 1][1].split()[-1],
                                 'accent' if name == 'project-files-typing' else 'muted')
                self.assertTrue(grid.lines()[y][x + 3:].startswith(
                    'Check the refund too.' if name == 'project-files-typing' else 'Write to '))
                if name != 'project-files-typing':
                    recipient = 'lead' if meta['kind'] == 'knowledge' else 'shop'
                    start = grid.lines()[y].index(recipient, x + 3)
                    self.assertTrue(all('text' in role.split() for _, role in grid.rows[y][start:start + len(recipient)]))
        from layout import composer
        for state in ['hidden', 'form']:
            grid = Grid(80, 24)
            composer(grid, 0, 21, 'Your answer', state)
            self.assertNotIn('❯', '\n'.join(grid.lines()))
            if state == 'form':
                self.assertTrue(grid.lines()[21][3:].startswith('Your answer'))

    def test_selected_item_is_present_in_every_populated_list_at_every_size(self):
        from layout import selected_file
        for name in SCENES:
            for width, height in [(60, 20), (80, 24), (120, 32), (140, 32)]:
                for mode in ['color', 'no-color']:
                    grid, meta = generate.drawing(name, width, height, mode)
                    if not meta.get('list_rows'):
                        continue
                    with self.subTest(name=name, width=width, height=height, mode=mode):
                        x = meta['page_x']
                        selected_rows = [row for row in grid.lines()[meta['body_top']:meta['body_top'] + meta['list_rows']]
                                         if row[x + 1] == '›']
                        self.assertEqual(len(selected_rows), 1)
                        expected = selected_file(name).name if meta['kind'] == 'files' else 'Glossary'
                        self.assertIn(expected[:20], selected_rows[0])

    def test_three_row_list_retains_month_selection_and_true_item_counts(self):
        from layout import list_window, listed
        from scenes import FILES
        rows = listed(FILES)
        for selected in FILES:
            shown = list_window(rows, selected, 3)
            self.assertLessEqual(len(shown), 3)
            self.assertIn(selected, shown)
            self.assertIn(selected.month, shown)
        shown = list_window(rows, FILES[1], 3)
        self.assertEqual(shown[-1].text, '↑ 1 above · ↓ 5 more')
        for mode in ['color', 'no-color']:
            grid, meta = generate.drawing('project-files-stale-failed', 60, 20, mode)
            self.assertEqual(meta['list_rows'], meta['body_rows'] // 3)
            self.assertIn('› export-notes.md', '\n'.join(grid.lines()))
            self.assertIn('↑ 1 above · ↓ 5 more', '\n'.join(grid.lines()))

    def test_long_name_wraps_whole_above_preview(self):
        from layout import selected_file
        for width, height in [(60, 20), (80, 24), (120, 32), (140, 32)]:
            grid, meta = generate.drawing('project-file-long-name', width, height)
            file = selected_file('project-file-long-name')
            self.assertGreater(len(file.name), 74)
            x = 98 if meta['split'] else meta['page_x'] + 3
            lines = grid.lines()
            preview = lines[meta['body_top']:] if meta['split'] else lines[meta['body_top'] + meta['list_rows'] + 1:]
            full = ''.join(line[x:].strip() for line in preview[:3])
            name_room = 58 if meta['split'] else meta['page_width'] - 6
            if len(file.name) > name_room:
                self.assertTrue(full.startswith(file.name), (width, full))
            else:
                self.assertIn(file.name, '\n'.join(lines))
                self.assertTrue(full.startswith(file.facts()), (width, full))

    def test_selection_background_includes_title_mark_and_metadata(self):
        for name, width, height, mode in generate.variants():
            if name.startswith(('file-source', 'project-about')):
                continue
            grid, meta = generate.drawing(name, width, height, mode)
            pane_width = 64 if meta['split'] else meta['page_width']
            x = meta['page_x']
            for row in grid.rows[:meta['content_end'] + 1]:
                if row[x + 1][0] == '›':
                    with self.subTest(name=name, width=width, mode=mode):
                        self.assertTrue(all('picked' in role.split() for _, role in row[x:x + pane_width]))
                        text = ''.join(char for char, _ in row[x:x + pane_width])
                        if name in ['project-files', 'knowledge']:
                            self.assertIn('developer' if name == 'project-files' else 'lead', text)
        from layout import drawing
        grid, _ = drawing('knowledge', 140, 32)
        self.assertTrue(all('sidebar-picked' in role.split() for _, role in grid.rows[15][:29]))

    def test_hidden_prompt_reclaims_exactly_two_rows(self):
        _, normal = generate.drawing('project-files', 80, 24)
        _, hidden = generate.drawing('project-files-hidden-prompt', 80, 24)
        self.assertIsNone(hidden['prompt_row'])
        self.assertEqual(hidden['body_rows'], normal['body_rows'] + 2)

    def test_both_named_pickers_keep_card_context_and_return(self):
        for name, width, height, mode in generate.variants():
            if name in ['named-files-picker', 'named-files-picker-empty']:
                grid, meta = generate.drawing(name, width, height, mode)
                self.assertIn('Write to shop on #83', grid.lines()[meta['prompt_row']])
                self.assertIn('esc card', grid.lines()[-1])
                self.assertNotIn('esc chat', grid.lines()[-1])
                at = grid.lines()[0].index('board')
                self.assertEqual(grid.lines()[1][at:at + 5], '━━━━━')

    def test_source_failure_has_a_keyboard_retry_and_files_return(self):
        grid, _ = generate.drawing('file-source-failed', 80, 24)
        self.assertIn('r retry', '\n'.join(grid.lines()))
        self.assertIn('r retry', grid.lines()[-1])
        self.assertIn('esc files', grid.lines()[-1])
        self.assertNotIn('/open files', grid.lines()[-1])

    def test_markdown_source_is_the_complete_preview_fixture(self):
        from layout import file_body, selected_file
        expected = '''# Checking the export
Open the CSV in Excel. Every amount is in cents, and the fields are separated by semicolons.

The check uses an order with two items and one refund. The total must stay the same after export.

# Still to check
- A customer's name with an accent and an order with two different tax rates.
- An order with no email address.

```text
amount_cents = 1200
separator = ";"
```

> Keep every total unchanged.

| Case | Expected |
| --- | --- |
| Refund | -1200 cents |
| Accent | José |

- Final check: an order with no email address.'''
        source = file_body('project-file-details', selected_file('project-file-details'), 200)
        self.assertEqual('\n'.join(line.text.removeprefix('│ ') for line in source), expected)
        from scenes import MARKDOWN, markdown_source
        self.assertEqual(markdown_source(MARKDOWN), expected.splitlines())
        from layout import markdown
        preview = '\n'.join(line.text for line in markdown(MARKDOWN, 200))
        for text in ['separator = ";"', 'Keep every total unchanged.', '-1200 cents', 'José', 'Final check:']:
            self.assertIn(text, preview)
        from unittest.mock import patch
        with patch('layout.MARKDOWN', [*MARKDOWN, ('text', 'A change shared by both views.')]):
            for name in ['project-file-markdown', 'project-file-details']:
                changed = file_body(name, selected_file(name), 200)
                self.assertIn('A change shared by both views.', '\n'.join(line.text for line in changed))

    def test_source_base_and_end_have_truthful_wrapped_overflow_counts(self):
        from layout import file_body, selected_file
        self.assertIn('project-file-details-end', SCENES)
        for width, height in [(80, 24), (140, 32)]:
            for name, position in [('project-file-details', 'base'), ('project-file-details-end', 'end')]:
                grid, meta = generate.drawing(name, width, height)
                room = 39 if meta['split'] else width - 6
                full = file_body(name, selected_file(name), room)
                # Independently count wrapped rows: two action rows and one
                # fixed fact row, then one overflow row replace document space.
                visible_rows = meta['preview_rows'] - 3 - 1
                skipped_rows = len(full) - visible_rows
                self.assertGreater(skipped_rows, 0)
                expected_count = (f'… {skipped_rows} more lines · pgdn' if position == 'base' else
                                  f'… {skipped_rows} lines above · pgup')
                shown = '\n'.join(grid.lines())
                self.assertIn(expected_count, shown)
                if position == 'end':
                    self.assertIn('no email address.', shown)
                    self.assertIn('run #412 · card #83 · version 9', shown)

    def test_removed_file_selects_its_actual_next_untrusted_neighbor(self):
        for width, height in [(60, 20), (80, 24), (120, 32), (140, 32)]:
            grid, meta = generate.drawing('project-file-removed', width, height)
            x = meta['page_x']
            row = next(line for line in grid.lines() if line[x + 1] == '›')
            self.assertIn('! websites.md', row)
            preview_x = 98 if meta['split'] else x + 3
            preview = ' '.join(line[preview_x:width - 3].strip()
                               for line in grid.lines()[meta['body_top']:meta['content_end'] + 1])
            self.assertIn('! Written after its run read untrusted content', preview)
            self.assertNotIn('about this file', grid.lines()[meta['prompt_row']])

    def test_quote_bullet_and_table_use_existing_markdown_roles(self):
        from layout import markdown
        from scenes import MARKDOWN
        from layout import paint
        lines = markdown(MARKDOWN, 74)
        grid = Grid(80, len(lines))
        paint(grid, 0, 0, 80, lines)
        shown = grid.lines()
        quote = next(i for i, line in enumerate(shown) if 'Keep every total unchanged.' in line)
        self.assertEqual(shown[quote][1:5], '│ ▎ ')
        self.assertEqual(grid.rows[quote][3][1], 'theirs')
        for y, line in enumerate(shown):
            if '•' in line:
                self.assertEqual(grid.rows[y][line.index('•')][1], 'marker')
        head = next(i for i, line in enumerate(shown) if 'Expected' in line)
        self.assertTrue(all(role == 'strong' for _, role in grid.rows[head][3:7]))
        self.assertEqual(grid.rows[head + 1][3][1], 'muted')
        css = (Path(__file__).parent / 'terminal.css').read_text()
        self.assertIn('.marker { color: #a4b4f4;', css)

    def test_split_gutter_is_space_in_color_and_a_line_without_color(self):
        for name in ['project-files', 'knowledge']:
            for mode in ['color', 'no-color']:
                grid, meta = generate.drawing(name, 140, 32, mode)
                gutter = [row[94][0] for row in grid.rows[meta['body_top']:meta['content_end'] + 1]]
                self.assertEqual(set(gutter), {' ' if mode == 'color' else '│'})
                if mode == 'color':
                    selected = next(row for row in grid.rows if row[31][0] == '›')
                    self.assertIn('picked', selected[94][1])

    def test_provenance_bars_fill_cells_only_in_color(self):
        css = (Path(__file__).parent / 'terminal.css').read_text()
        self.assertIn('.theirs { color: #24272d; background: #24272d; }', css)
        self.assertIn('.no-color .line span { color: inherit; background: transparent; }', css)
        grid, _ = generate.drawing('project-file-markdown', 80, 24)
        for row in grid.rows:
            if row[1][0] == '│':
                self.assertEqual(row[1][1], 'theirs')

    def test_short_source_chat_ends_immediately_above_the_prompt(self):
        for width, height in [(60, 20), (80, 24), (120, 32), (140, 32)]:
            grid, meta = generate.drawing('file-source-chat', width, height)
            x = meta['page_x']
            self.assertIn('qa can use the same order on #85.', grid.lines()[meta['content_end']][x:])
            self.assertNotIn('you', grid.lines()[meta['body_top']][x:])

    def test_card_reference_is_a_card_link_not_an_external_file(self):
        for name in ['file-source-card', 'file-source-chat']:
            grid, _ = generate.drawing(name, 80, 24)
            y = next(i for i, line in enumerate(grid.lines()) if '#85' in line)
            x = grid.lines()[y].index('#85')
            self.assertEqual([role for _, role in grid.rows[y][x:x + 3]], ['card-link'] * 3)
            self.assertNotEqual(grid.rows[y][x + 3][1], 'card-link')
        css = (Path(__file__).parent / 'terminal.css').read_text()
        self.assertIn('.card-link', css)

    def test_empty_and_first_failed_surfaces_only_offer_available_actions(self):
        for name in ['project-files-empty', 'project-files-loading-initial', 'project-files-loading', 'project-files-failed']:
            grid, meta = generate.drawing(name, 80, 24)
            self.assertNotIn('about this file', grid.lines()[meta['prompt_row']])
            self.assertNotIn('↑/↓ file', grid.lines()[-1])
            self.assertNotIn('⏎ open', grid.lines()[-1])
        for name in ['knowledge-empty', 'knowledge-failed']:
            grid, _ = generate.drawing(name, 80, 24)
            self.assertNotIn('↑/↓ document', grid.lines()[-1])
            self.assertNotIn('⏎ open', grid.lines()[-1])
        grid, _ = generate.drawing('named-files-picker-empty', 80, 24)
        self.assertNotIn('↑/↓ file', grid.lines()[-1])

    def test_missing_eligible_viewer_offers_finder_fallback_not_open(self):
        grid, meta = generate.drawing('project-file-open-failed', 80, 24)
        self.assertTrue(meta['finder_only'])
        self.assertIn('⏎ Finder', grid.lines()[-1])
        self.assertNotIn('⏎ open', grid.lines()[-1])
        self.assertIn('no eligible viewer is available', '\n'.join(grid.lines()))

    def test_service_status_shortens_before_useful_hints_are_dropped(self):
        for name in ['project-files', 'project-files-off']:
            grid, _ = generate.drawing(name, 80, 24)
            footer = grid.lines()[-1]
            for hint in ['↑/↓ file', '⏎ open', 'o source', 'r Finder', 'pgdn read', 'tab ask', 'esc back']:
                self.assertIn(hint, footer)
            self.assertIn('× off' if name.endswith('off') else '● on', footer)
        grid, _ = generate.drawing('project-files-off', 140, 32)
        self.assertIn('× Forge stopped · waiting for it…', grid.lines()[-1])

    def test_every_scene_fits_all_four_sizes_in_both_modes(self):
        for name in SCENES:
            for width, height in [(60, 20), (80, 24), (120, 32), (140, 32)]:
                for mode in ['color', 'no-color']:
                    with self.subTest(name=name, width=width, height=height, mode=mode):
                        grid, meta = generate.drawing(name, width, height, mode)
                        self.assertEqual(len(grid.lines()), height)
                        self.assertTrue(all(cells(line) == width for line in grid.lines()))
                        if meta.get('list_rows') and not meta['split']:
                            divisor = 2 if meta['kind'] == 'knowledge' else 3
                            self.assertLessEqual(meta['list_rows'], meta['body_rows'] // divisor)
                        prompt_rule = height - 2 if meta['prompt_row'] is None else meta['prompt_row'] - 1
                        self.assertLess(meta['content_end'], prompt_rule)
                        from layout import scaffold
                        chrome, _ = scaffold(name, width, height, mode)
                        for y in [*range(meta['body_top']), *range(prompt_rule, height - 1)]:
                            self.assertEqual(grid.rows[y], chrome.rows[y], f'content overwrote chrome row {y}')
                        for row in grid.rows[meta['body_top']:meta['content_end'] + 1]:
                            page = ''.join(char for char, _ in row[meta['page_x']:])
                            if page == '─' * meta['page_width']:
                                continue  # A full-width divider is intentional, never document text.
                            self.assertEqual(page[-3:], '   ', 'content crossed the right margin')
                            if meta['split'] and meta.get('list_rows'):
                                self.assertEqual(page[61:64], '   ', 'list text crossed into its gutter')

    def test_all_local_links_and_svg_dependencies_are_self_contained(self):
        import xml.etree.ElementTree as ET
        from pathlib import PurePosixPath
        files = generate.outputs()
        for path, html in files.items():
            if not path.endswith('.html'):
                continue
            markup = Markup()
            markup.feed(html)
            for attr, value in markup.attributes:
                if attr in ['href', 'src']:
                    self.assertNotIn(':', value)
                    target = Path(__file__).parent / PurePosixPath(path).parent / value
                    self.assertTrue(target.is_file(), (path, value))
        svg = ET.fromstring((Path(__file__).parent / 'orders.svg').read_text())
        for node in svg.iter():
            self.assertNotIn(node.tag.rsplit('}', 1)[-1], ['script', 'foreignObject', 'image', 'use'])
            for attr, value in node.attrib.items():
                self.assertFalse(attr.startswith('on'))
                self.assertNotIn('href', attr)
                self.assertNotIn('url(', value)

    def test_generated_files_match_generator(self):
        for path, expected in generate.outputs().items():
            self.assertEqual((Path(__file__).parent / path).read_text(), expected, path)


if __name__ == '__main__':
    unittest.main()
