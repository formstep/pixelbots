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
                grid, meta = generate.drawing(name, width, height)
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
            grid, meta = generate.drawing(name, width, height)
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
            grid, meta = generate.drawing(name, width, height)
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

    def test_selected_file_is_present_even_in_a_four_row_list(self):
        from layout import selected_file
        for name, width, height, mode in generate.variants():
            grid, meta = generate.drawing(name, width, height)
            if meta['kind'] != 'files' or not meta.get('list_rows'):
                continue
            x = meta['page_x']
            selected_rows = [row for row in grid.lines()[meta['body_top']:meta['body_top'] + meta['list_rows']]
                             if row[x + 1] == '›']
            self.assertEqual(len(selected_rows), 1, (name, width, height, mode))
            expected = selected_file(name)
            self.assertIn(expected.name[:20], selected_rows[0])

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
            grid, meta = generate.drawing(name, width, height)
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

    def test_generated_files_match_generator(self):
        for path, expected in generate.outputs().items():
            self.assertEqual((Path(__file__).parent / path).read_text(), expected, path)


if __name__ == '__main__':
    unittest.main()
