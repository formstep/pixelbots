"""Static cell compositions for #165, not the app renderer or an input handler."""
from dataclasses import replace

from grid import Grid, Part, prose, window, wrapped
from scenes import FILES, KNOWLEDGE, KNOWLEDGE_TEXT, MARKDOWN, File, markdown_source


FACES = [('▟█▙', 'lead'), ('▙█▟', 'developer'), ('▚█▞', 'mobile'),
         ('▛█▜', 'qa'), ('▜█▛', 'reviewer'), ('▛▀▜', 'designer')]


def page_kind(name):
    if name.startswith('knowledge'):
        return 'knowledge'
    if name.startswith('project-about'):
        return 'about'
    if name.startswith('file-source'):
        return 'source'
    if name.startswith('named-files'):
        return 'picker'
    if name == 'project-file-removed-last':
        return 'board'
    return 'files'


def sidebar(grid, kind):
    for y in range(grid.height - 2):
        grid.put(29, y, '│', 'rule')
    rows = [('◆ waiting               3', 'accent'), ('', 'text'),
            ('projects', 'muted'), ('shop           ◆ asks you', 'strong'),
            ('checkout       ◆ asks you', 'text'), ('mobile till', 'text'),
            ('', 'text'), ('bots', 'muted')]
    rows += [(f'{face} {name}', f'bot-{name}') for face, name in FACES]
    rows += [('', 'text'), ('knowledge', 'text'), ('factory              acme', 'muted'), ('settings', 'text')]
    for y, (text, role) in enumerate(rows):
        selected = y == (15 if kind == 'knowledge' else 3)
        if selected:
            grid.put(0, y, ' ' * 29, 'sidebar-picked')
            grid.put(1, y, '›', 'accent')
        grid.put(3, y, text, role if not selected else 'strong')


def composer(grid, x, row, text, state='idle'):
    """Drawing-only correction requested in review; never changes shared compose.rs."""
    if state == 'hidden':
        return
    if state == 'typing':
        grid.put(x, row, ' ' * (grid.width - x), 'panel')
    if state in ['idle', 'typing']:
        grid.put(x + 1, row, '❯', 'accent' if state == 'typing' else 'muted')
    grid.put(x + 3, row, text, 'text' if state == 'typing' else 'muted')
    if state == 'idle' and text.startswith('Write to '):
        recipient = text[len('Write to '):].split(' ', 1)[0]
        grid.put(x + 3 + len('Write to '), row, recipient, 'text')


EMPTY_FILES = {'project-files-empty', 'project-files-loading', 'project-files-loading-initial', 'project-files-failed'}
CARD_CONTEXT = {'file-source-card', 'file-source-missing', 'file-source-failed',
                'named-files-picker', 'named-files-picker-empty'}


def scaffold(name, width, height, mode='color'):
    grid = Grid(width, height, mode)
    kind = page_kind(name)
    x = 30 if width >= 110 else 0
    page = width - x
    if x:
        sidebar(grid, kind)
    header = not (x and kind == 'knowledge')
    if header:
        title = 'knowledge' if kind == 'knowledge' else ('board   chat   files   about' if x else 'shop   board  chat  files  about')
        grid.put(x + 3, 0, title, 'muted')
        if not x:
            waiting = '◆ 3 waiting ^o' if width >= 80 else '◆ 3 ^o'
            grid.put(width - 3 - len(waiting), 0, waiting, 'accent')
        grid.rule(x, 1, page)
        if x:
            grid.put(29, 1, '├', 'rule')
        active = {'files': 'files', 'about': 'about', 'source': 'board' if name != 'file-source-chat' else 'chat',
                  'board': 'board', 'picker': 'board'}.get(kind)
        if active:
            at = x + 3 + title.index(active)
            grid.put(at, 0, active, 'strong')
            grid.put(at, 1, '━' * len(active), 'accent')
    top = 2 if header else 0
    if height >= 30:
        top += 1
    hidden = name == 'project-files-hidden-prompt'
    bottom = height - (2 if hidden else 4)
    if not hidden:
        grid.rule(x, height - 4, page)
        if x:
            grid.put(29, height - 4, '├', 'rule')
        prompt = ('Write to lead · @ another bot' if kind == 'knowledge' else
                  'Write to shop on #83 · @ a bot' if name in CARD_CONTEXT else
                  'Write to shop about this file · @ a bot' if kind == 'files' and width >= 80 and
                  name not in EMPTY_FILES and name != 'project-file-removed' else
                  'Write to shop · @ a bot')
        composer(grid, x, height - 3,
                 'Check the refund too. ▏' if name == 'project-files-typing' else prompt,
                 'typing' if name == 'project-files-typing' else 'idle')
        if name in ['project-file-removed', 'project-file-removed-last']:
            grid.put(x + 3, height - 4, 'that file was removed · its versions stay 30 days', 'muted')
    grid.rule(0, height - 2, width)
    if x:
        grid.put(29, height - 2, '┴', 'rule')
    return grid, {'kind': kind, 'page_x': x, 'page_width': page, 'body_top': top,
                  'body_rows': bottom - top, 'content_end': bottom - 1,
                  'prompt_row': None if hidden else height - 3,
                  'split': width >= 140 and kind in ['files', 'knowledge'],
                  'pane_columns': [64, 1, 45] if width >= 140 and kind in ['files', 'knowledge'] else None}


def paint(grid, x, y, width, lines):
    for index, line in enumerate(lines):
        skip = 2 if line.text.startswith(('› ', '│ ', '▌ ')) else 0
        if line.text.startswith('› '):
            grid.put(x, y + index, ' ' * width, 'picked')
            grid.put(x + 1, y + index, '›', 'accent')
        elif line.text.startswith(('│ ', '▌ ')):
            grid.put(x + 1, y + index, line.text[0], 'theirs' if line.text[0] == '│' else 'mine')
        grid.put(x + 3, y + index, line.text[skip:], line.role)
        for start, end, role in line.styles:
            if not skip <= start < end <= len(line.text):
                raise ValueError('inline fixture style is outside its text')
            grid.put(x + 3 + start - skip, y + index, line.text[start:end], role)


def split_edge(grid, x, top, height):
    """chrome::edge: space in color, picked row fills up to it; a line in plain."""
    for y in range(top, top + height):
        picked = 'picked' in grid.rows[y][x - 1][1].split()
        grid.put(x, y, '│' if grid.mode == 'no-color' else ' ',
                 'rule' if grid.mode == 'no-color' else 'picked' if picked else 'text')


def markdown(data, width, mode='color'):
    """Draw only semantic fixtures, with the existing words.rs / Theme roles."""
    result = []
    for role, text in data:
        if role == 'bullet':
            parts = wrapped(text, width - 2)
            result += [Part(('• ' if at == 0 else '  ') + line, 'text',
                            ((0, 1, 'marker'),) if at == 0 else ()) for at, line in enumerate(parts)]
        elif role == 'quote':
            result += [Part('▎ ' + line, 'text', ((0, 1, 'theirs'),)) for line in wrapped(text, width - 2)]
        elif role == 'code':
            # A named fence has a muted language row; code is inset two cells.
            edge = '│ ' if mode == 'no-color' else '  '
            result += [Part(edge + 'text', 'muted')]
            for line in text.splitlines():
                result += [Part(edge + part, 'code', ((0, 2, 'muted'),)) for part in wrapped(line, width - 4)]
        elif role == 'table':
            sizes = [max(len(row[i]) for row in text) for i in range(len(text[0]))]
            for at, row in enumerate(text):
                result += [Part('  '.join(cell.ljust(size) for cell, size in zip(row, sizes)).rstrip(),
                                'strong' if at == 0 else 'text')]
                if at == 0:
                    result += [Part('  '.join('─' * size for size in sizes), 'muted')]
        else:
            result += prose(text, width, role)
    return [line.prefixed('│ ') for line in result]


def list_row(grid, x, y, width, file, picked, openable=True):
    """Whole facts give way before the one-row name; the preview restores them."""
    room = width - 6
    name = ('! ' if file.outside else '') + file.name
    candidates = [file.facts(), ' · '.join(p for p in [file.date, file.card] if p), file.date, '']
    facts = next((facts for facts in candidates if len(name) + (2 + len(facts) if facts else 0) <= room), '')
    cut = len(name) > room
    shown = name[:room - 1] + '…' if cut else name
    if picked:
        grid.put(x, y, ' ' * width, 'picked')
        grid.put(x + 1, y, '›', 'accent')
    role = ('selected-action' if picked else 'action') if openable else ('strong' if picked else 'text')
    grid.put(x + 3, y, shown, role)
    if file.outside:
        grid.put(x + 3, y, '! ', 'accent')
    if facts:
        grid.put(x + width - 3 - len(facts), y, facts, 'muted')
    return cut, facts != file.facts()


def listed(files):
    rows = []
    group = None
    for file in files:
        if file.month != group:
            if group is not None:
                rows.append(None)
            rows.append(file.month)
            group = file.month
        rows.append(file)
    return rows


def list_window(rows, selected, height):
    """Month heading remains with the selection. Counts are fixture item counts."""
    at = rows.index(selected)
    if len(rows) <= height:
        return rows
    if at < height - 1:
        tail = sum(isinstance(row, File) for row in rows[height - 1:])
        return rows[:height - 1] + [Part(f'↓ {tail} more', 'muted')]
    group = at
    while group and not isinstance(rows[group], str):
        group -= 1
    before = sum(isinstance(row, File) for row in rows[:group])
    chunk = rows[group:]
    result = ([Part(f'↑ {before} above', 'muted')] if before else [])
    if len(chunk) + len(result) <= height:
        return result + chunk
    if height < 3:
        raise ValueError('file list needs room for its month, selection and overflow')
    if height == 3:
        # A retained-data error can leave only three list rows. Combine the
        # two item counts, never replace the selected row with an overflow row.
        before = sum(isinstance(row, File) for row in rows[:at])
        after = sum(isinstance(row, File) for row in rows[at + 1:])
        counts = ' · '.join(p for p in [f'↑ {before} above' if before else '',
                                       f'↓ {after} more' if after else ''] if p)
        return [rows[group], selected, Part(counts, 'muted')]
    # Very long single month: keep its heading and selected row, counting both tails.
    first = max(group + 1, at - height + 4)
    before = sum(isinstance(row, File) for row in rows[:first])
    result = [Part(f'↑ {before} above', 'muted'), rows[group]]
    room = height - len(result)
    tail = rows[first:first + room]
    if first + room < len(rows):
        tail[-1] = Part(f'↓ {sum(isinstance(row, File) for row in rows[first + room - 1:])} more', 'muted')
    return result + tail


def selected_file(name):
    if name.startswith('project-picture'):
        return replace(FILES[0], by='qa', outside=True) if 'outside' in name else FILES[0]
    if name in ['project-files-many-end']:
        return FILES[-1]
    if name == 'project-file-long-name':
        return replace(FILES[4], name='receipt-and-order-export-review-notes-for-the-november-refund-and-accent-check.md')
    if 'outside' in name:
        return FILES[2]
    if name == 'project-file-literal':
        return File('sample.html', 'developer', 'today 10:12', card='#83')
    if name == 'project-file-unsupported':
        return File('report.unknown', 'developer', 'today 10:12', card='#83')
    if name == 'project-file-card-only':
        return replace(FILES[1], source='card')
    if name == 'project-file-no-source':
        return replace(FILES[1], source='', card='')
    if name == 'project-file-removed':
        return FILES[2]
    return FILES[1]


def actions(file, gone=False):
    route = ('show in chat' if file.source == 'message' else
             f'show card {file.card}' if file.source == 'card' else '')
    return '   '.join(p for p in [route, '' if gone else 'show in Finder'] if p)


def file_body(name, file, width, mode='color'):
    if name.startswith('project-picture'):
        if name.endswith('gone'):
            return prose('This picture is no longer kept.', width, 'muted')
        result = prose('PNG · 1170×2532 · 412 kB', width, 'muted')
        explanation = ('qa made this picture after reading content from outside. Forge never asks you anything inside one.'
                       if file.outside else 'A bot made this picture. Forge never asks you anything inside one.')
        return result + prose(explanation, width, 'accent' if file.outside else 'text')
    if name == 'project-file-empty':
        return [Part('Nothing in it.', 'muted')]
    if name == 'project-file-loading':
        return [Part('loading…', 'muted')]
    if name == 'project-file-failed':
        return prose("× can't read it: the database is busy", width, 'bad')
    if name == 'project-file-unsupported':
        return prose('Unknown kind · 4 kB', width, 'muted') + prose('This kind of file is shown in Finder, not opened.', width)
    if name == 'project-file-literal':
        return markdown([('text', '<script>alert("not a control")</script>'),
                         ('text', '{"command":"allow", "run":false}'),
                         ('text', '<button>Never a Forge approval</button>'),
                         ('text', '![Example](https://invalid.example/image.png)')], width)
    if name.startswith('project-file-details'):
        return markdown([('text', line) for line in markdown_source(MARKDOWN)], width, mode)
    if file.name.endswith('.csv'):
        return markdown([('text', 'site,asked,answer'), ('text', 'tills.example,oct 31,yes')], width)
    return markdown(MARKDOWN, width, mode)


def files(grid, meta, name):
    x, top, body = meta['page_x'], meta['body_top'], meta['body_rows']
    page = meta['page_width']
    standalone = {
        'project-files-empty': 'Images and files from this project will show here.',
        'project-files-loading-initial': '', 'project-files-loading': 'loading…',
        'project-files-failed': "× can't read the files: the database is busy",
    }
    if name in standalone:
        role = 'bad' if name.endswith('failed') else 'muted'
        paint(grid, x, top, page, prose(standalone[name], page - 6, role))
        return
    file = selected_file(name)
    data = list(FILES)
    index = next((at for at, f in enumerate(data) if f.name == file.name),
                 4 if name == 'project-file-long-name' else 1)
    data[index] = file
    if name == 'project-file-removed':
        data = [f for f in data if f.name != 'export-notes.md']
    retained = name not in ['project-picture-gone', 'project-file-loading', 'project-file-failed']
    split = meta['split']
    list_width = 64 if split else page
    cap = body if split else body // 3
    list_top = top
    if name == 'project-files-stale-failed':
        failures = prose("× can't read the files: the database is busy", list_width - 6, 'bad')
        paint(grid, x, list_top, list_width, failures)
        list_top += len(failures)
        cap -= len(failures)
    rows = list_window(listed(data), file, cap)
    cut, facts_missing = False, False
    for offset, row in enumerate(rows):
        if isinstance(row, File):
            result = list_row(grid, x, list_top + offset, list_width, row, row == file,
                              retained if row == file else True)
            if row == file:
                cut, facts_missing = result
        elif isinstance(row, Part):
            grid.put(x + 3, list_top + offset, row.text, row.role)
        elif row:
            grid.put(x + 3, list_top + offset, row, 'strong')
    meta['list_rows'] = len(rows) + list_top - top
    if split:
        dx, dy, dw, dh = x + 65, top, 45, body
        split_edge(grid, x + 64, top, body)
    else:
        line = list_top + len(rows)
        grid.rule(x, line, page)
        dx, dy, dw, dh = x, line + 1, page, top + body - line - 1
    room = dw - 6
    fixed = []
    if cut:
        fixed += prose(file.name, room, 'strong')
    if facts_missing:
        fixed += prose(file.facts(), room, 'muted')
    fixed += prose(actions(file, not retained), room, 'action') + [Part('')]
    if file.outside and not name.startswith('project-picture'):
        warning = wrapped('Written after its run read untrusted content', room - 2)
        fixed += [Part(('! ' if at == 0 else '  ') + line, 'accent') for at, line in enumerate(warning)] + [Part('')]
    if name.startswith('project-file-details'):
        fixed += prose('run #412 · card #83 · version 9', room, 'muted')
    if name == 'project-file-open-failed':
        fixed += prose("× can't open it: no eligible viewer is available", room, 'bad')
    if name == 'project-file-stale-failed':
        fixed += prose("× can't read it: the database is busy", room, 'bad')
    content = file_body(name, file, room, grid.mode)
    position = 'end' if name.endswith('end') else 'middle' if name.endswith('middle') else 'base'
    # Metadata and warning remain outside the scrolling document portion.
    shown = window(content, dh - len(fixed), position)
    paint(grid, dx, dy, dw, fixed + shown)
    meta['preview_rows'] = dh
    meta['reading'] = len(content) > dh - len(fixed)
    meta['source'] = file.source
    if file.source:
        meta['source_target'] = {'conversation': f'card {file.card}' if file.card else 'shop chat',
                                 'author': file.by, 'time': file.date,
                                 'exact_message': 'fictional-export-message-1012' if file.name == 'export-notes.md' and file.source == 'message' else
                                 'fictional-recorded-message' if file.source == 'message' else None}
    meta['retained'] = retained
    meta['finder_only'] = name in ['project-file-unsupported', 'project-file-literal', 'project-file-open-failed']


def knowledge(grid, meta, name):
    x, top, body, page = meta['page_x'], meta['body_top'], meta['body_rows'], meta['page_width']
    if name in ['knowledge-empty', 'knowledge-failed']:
        text = ("The factory's glossary, its decisions and its specs show here once it has some."
                if name.endswith('empty') else "× can't read knowledge: the repository is unavailable")
        paint(grid, x, top, page, prose(text, page - 6, 'bad' if name.endswith('failed') else 'muted'))
        return
    docs = [File(title, '', facts, group) for group, title, facts in KNOWLEDGE]
    if name == 'knowledge-pinned':
        docs[0] = replace(docs[0], month='Pinned')
    split = meta['split']
    lw = 64 if split else page
    cap = body if split else body // 2
    list_top = top
    if name == 'knowledge-stale-failed':
        failed = prose("× can't read knowledge: the repository is unavailable", lw - 6, 'bad')
        paint(grid, x, top, lw, failed)
        list_top += len(failed)
        cap -= len(failed)
    rows = list_window(listed(docs), docs[0], cap)
    for offset, row in enumerate(rows):
        if isinstance(row, File):
            list_row(grid, x, list_top + offset, lw, row, row == docs[0],
                     name != 'knowledge-document-gone' if row == docs[0] else True)
        elif isinstance(row, Part):
            grid.put(x + 3, list_top + offset, row.text, row.role)
        elif row:
            grid.put(x + 3, list_top + offset, row, 'strong')
    meta['list_rows'] = len(rows) + list_top - top
    if split:
        dx, dy, dw, dh = x + 65, top, 45, body
        split_edge(grid, x + 64, top, body)
    else:
        line = list_top + len(rows)
        grid.rule(x, line, page)
        dx, dy, dw, dh = x, line + 1, page, top + body - line - 1
    room = dw - 6
    fixed = [Part('Documents', 'muted')] if name == 'knowledge-pinned' else []
    gone = name == 'knowledge-document-gone'
    fixed += [Part("Glossary isn't there any more.", 'muted')] if gone else [Part('show in Finder', 'action'), Part('')]
    content = [] if gone else markdown(KNOWLEDGE_TEXT, room, grid.mode)
    paint(grid, dx, dy, dw, fixed + window(content, dh - len(fixed), 'end' if name.endswith('end') else 'base'))
    meta['reading'] = len(content) > dh - len(fixed)
    meta['retained'] = not gone


def source(grid, meta, name):
    meta['source_target'] = {'conversation': 'shop chat' if name == 'file-source-chat' else 'card #83',
                             'exact_message': 'fictional-export-message-1012', 'invoked_version': 9,
                             'return_drawing': 'project-files', 'focus': 'read, never answer'}
    x, top, page = meta['page_x'], meta['body_top'], meta['page_width']
    room = min(100, page - 6)
    lines = []
    if name != 'file-source-chat':
        lines += [Part('#83 Semicolons, not commas', 'strong'), Part('in progress · ▙█▟ developer', 'bot-developer'),
                  Part('work is on its card branch', 'muted'), Part('')]
    lines += [Part('you', 'accent'), Part('▌ Excel here needs semicolons, not commas.'), Part(''), Part('from files', 'muted')]
    if name == 'file-source-missing':
        lines += [Part("This message isn't there any more.", 'muted')]
    elif name == 'file-source-failed':
        lines += prose("× can't read the message: the request timed out", room, 'bad') + [Part('r retry', 'action')]
    else:
        following = 'qa can use the same order on #85.'
        card_at = following.index('#85')
        lines += [Part('▙█▟ developer 10:12', 'bot-developer'), Part('│ The export checks are in the notes.'),
                  Part('│ export-notes.md', 'action'), Part(''), Part('▙█▟ developer 10:13', 'bot-developer'),
                  Part(following, styles=((card_at, card_at + 3, 'card-link'),)).prefixed('│ ')]
    if name == 'file-source-chat':
        top += max(0, meta['body_rows'] - len(lines))
    paint(grid, x, top, page, lines)


def picker(grid, meta, name):
    x, top, page = meta['page_x'], meta['body_top'], meta['page_width']
    meta['origin'] = {'conversation': 'card #83', 'return': 'esc card',
                      'preserve': 'conversation scroll and draft'}
    lines = [Part('#83 Semicolons, not commas', 'strong'),
             Part('Named files · shop on #83', 'muted'), Part('')]
    if name.endswith('empty'):
        lines += [Part('No files named here.', 'muted')]
    else:
        lines += [Part('› export-notes.md', 'selected-action'), Part('developer · today 10:12 · #83', 'muted'),
                  Part('  The export checks are in the notes.'), Part(''), Part('  orders.png', 'action'),
                  Part('designer · today 10:18 · #40', 'muted'), Part('  Mock A: export in the toolbar.')]
    paint(grid, x, top, page, lines)


def about(grid, meta, name):
    x, top, page = meta['page_x'], meta['body_top'], meta['page_width']
    value_width = page - 15
    rows = []

    def fact(label, text, role='text'):
        for at, line in enumerate(wrapped(text, value_width)):
            rows.append((label if at == 0 else '', line, role, 0))

    fact('folder', '~/code/shop', 'action')
    fact('bots', '▟█▙ lead  ▙█▟ developer  ▛▀▜ designer  ▛█▜ qa  ▜█▛ reviewer')
    if name == 'project-about-long':
        fact('', 'All routines are paused.', 'accent')
    routines_fail = name in ['project-about-failed', 'project-about-routines-failed']
    if routines_fail:
        fact('routines', "× can't be read: the database is busy", 'bad')
    elif name != 'project-about-zero-week':
        fact('routines', 'board-summary · today 17:45 · starts lead')
        fact('', 'nightly-e2e · tomorrow 02:00 · starts qa')
        if name == 'project-about-long':
            # Break after a separator, not inside the preserved failure status.
            chunks = ['check-the-export-against-the-refund ·', 'off after failing · qa']
            for at, text in enumerate(chunks):
                for line in wrapped(text, value_width - (2 if at else 0)):
                    rows.append(('', line, 'bad' if at else 'text', 2 if at else 0))
        else:
            text = 'check-the-export · off after failing · qa'
            if len(text) > value_width:
                rows.append(('', 'check-the-export ·', 'text', 0))
                rows.append(('', 'off after failing · qa', 'bad', 2))
            else:
                fact('', text, 'bad')
    if name in ['project-about-failed', 'project-about-usage-failed']:
        fact('used', "× can't be read: the request timed out", 'bad')
        fact('', 'last read: 84k today · 410k this week', 'muted')
    else:
        fact('used', 'nothing this week' if name == 'project-about-zero-week' else
             'nothing today · 410k tokens this week' if name == 'project-about-zero' else
             '84k tokens today · 410k this week', 'muted')
    for at, (label, value, role, indent) in enumerate(rows):
        grid.put(x + 3, top + at, label, 'muted')
        grid.put(x + 12 + indent, top + at, value, role)
        for _, bot in FACES:
            start = value.find(bot)
            if start >= 0 and (value.endswith('· ' + bot) or label == 'bots'):
                grid.put(x + 12 + indent + start, top + at, bot, 'bot-' + bot)
    instructions = prose('What belongs to no feature: small fixes, and the upkeep of the shop itself.', min(100, page - 6))
    instructions += [Part('')] + prose('Prices are kept in the smallest coin, never as decimals. A receipt that was printed never changes.', min(100, page - 6))
    available = meta['body_rows'] - len(rows)
    gap = 1 if available > len(instructions) else 0
    paint(grid, x, top + len(rows) + gap, page, window(instructions, available - gap))


def footer(grid, meta, name):
    kind, width = meta['kind'], grid.width
    if kind == 'files':
        empty = name in EMPTY_FILES
        hints = [] if empty else ['↑/↓ file']
        if meta.get('retained'):
            hints += ['⏎ Finder' if meta.get('finder_only') else '⏎ open']
        if meta.get('source'):
            hints += ['o card' if meta['source'] == 'card' else 'o source']
        if meta.get('retained'):
            hints += ['r Finder']
        if meta.get('reading'):
            hints += ['pgdn read']
        hints += ['tab ask', 'esc back']
    elif kind == 'source':
        hints = (['r retry', 'tab ask', 'esc files'] if name.endswith('failed') else
                 ['tab ask', 'esc files'] if name.endswith('missing') else
                 ['pgup/pgdn read', '/open files', 'tab ask', 'esc files'])
    elif kind == 'picker':
        hints = ['↑/↓ file', '⏎ open', 'r Finder', 'esc card'] if not name.endswith('empty') else ['esc card']
    elif kind == 'knowledge':
        hints = [] if name in ['knowledge-empty', 'knowledge-failed'] else ['↑/↓ document']
        if meta.get('retained'):
            hints += ['⏎ open', 'r Finder']
        if meta.get('reading'):
            hints += ['pgdn read']
        hints += ['tab ask', 'esc back']
    else:
        hints = ['tab ask', 'esc back']
    if name == 'project-files-hidden-prompt':
        hints = ['↑/↓ file', '⏎ open', '⇧tab prompt', 'esc back']
    if name == 'project-files-typing':
        hints = ['⏎ send', 'esc read', '⇧tab hide']
    if width >= 110:
        hints = ['esc projects and bots' if hint == 'esc back' else hint for hint in hints]
    statuses = (['× Forge stopped · waiting for it…', '× Forge is off · waiting for it…', '× off']
                if name == 'project-files-off' else ['● Forge is on', '● on'])
    # Run 838 correction: try every service form before dropping useful hints.
    # Three-cell outer margins and two cells between hints and service, as chrome.rs.
    status = next((state for state in statuses if len('  '.join(hints)) + len(state) + 8 <= width), statuses[-1])
    # Then hide low-priority hints as whole facts, preserving source-specific return.
    while len('  '.join(hints)) + len(status) + 8 > width and len(hints) > 1:
        remove = next((h for h in ['pgdn read', 'tab ask', 'r Finder', '/open files', 'o source', '↑/↓ document'] if h in hints), hints[0])
        hints.remove(remove)
    grid.put(3, grid.height - 1, '  '.join(hints), 'muted')
    grid.put(width - 3 - len(status), grid.height - 1, status, 'bad' if name == 'project-files-off' else 'good')


def drawing(name, width, height, mode='color'):
    grid, meta = scaffold(name, width, height, mode)
    kind = meta['kind']
    if kind == 'files':
        files(grid, meta, name)
    elif kind == 'knowledge':
        knowledge(grid, meta, name)
    elif kind == 'source':
        source(grid, meta, name)
    elif kind == 'picker':
        picker(grid, meta, name)
    elif kind == 'about':
        about(grid, meta, name)
    elif kind == 'board':
        paint(grid, meta['page_x'], meta['body_top'], meta['page_width'],
              [Part('in progress 1', 'strong'), Part('#83 Semicolons, not commas'), Part('▙█▟ developer · working', 'bot-developer')])
    footer(grid, meta, name)
    return grid, meta
