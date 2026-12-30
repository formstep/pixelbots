"""Fictional, fixed drawing data from designer run 832; never live project data."""
from dataclasses import dataclass


SCENES = {
    'project-files': 'Newest maintained text; bot, date, recorded exact message source.',
    'project-files-many': 'Three months; viewport counts omit items, not headings.',
    'project-files-many-end': 'Oldest item and its complete final date.',
    'project-files-empty': 'Files remains available without month headings or preview divider (proposed).',
    'project-files-loading-initial': 'First 200 ms: blank body, no fake rows.',
    'project-files-loading': 'After 200 ms: loading… only.',
    'project-files-failed': 'First list failure: actual database-busy reason, no fake content.',
    'project-files-stale-failed': 'List failure retains loaded rows and preview.',
    'project-files-off': 'Loaded content retained; terminal offline footer.',
    'project-files-hidden-prompt': 'Existing hidden prompt; two rows returned to the body.',
    'project-files-typing': 'Existing composer focused with an unchanged one-line draft; Enter is text send, not file open.',
    'project-file-markdown': 'Heading, paragraphs and hanging bullets; document edge, not controls.',
    'project-file-markdown-middle': 'Code and quote at an intermediate reading position.',
    'project-file-markdown-end': 'Table and final complete bullet, above composer.',
    'project-file-literal': 'Literal HTML/JSON: escaped display, no browser, no active content.',
    'project-file-long-name': 'Author then time give way before filename; full identity above preview.',
    'project-file-outside': 'Pinned whole untrusted warning while reading.',
    'project-file-outside-end': 'Same warning still pinned at the reading end.',
    'project-file-empty': 'Successful empty text, not a failed read.',
    'project-file-loading': 'Selected identity retained while text loads.',
    'project-file-failed': 'First text read failed; identity and recorded source remain.',
    'project-file-stale-failed': 'Text read failed with previously loaded content retained.',
    'project-file-removed-before': 'Selected maintained text before removal.',
    'project-file-removed': 'Next text selected; exact prompt-rule notice; draft not transferred.',
    'project-file-removed-last': 'Last text removed: return to board; Files still available.',
    'project-file-details': 'Complete source of the preview fixture and run/card/version facts; no version browser.',
    'project-file-details-end': 'Same complete Markdown source at its actual end; truthful wrapped-row counts.',
    'project-picture': 'Image metadata only; no pixels or terminal image protocol.',
    'project-picture-outside': 'qa attribution and whole outside-content explanation.',
    'project-picture-gone': 'Confirmed expiry; name/source retained, no open or Finder.',
    'project-file-unsupported': 'Unknown kind: Finder only; no execution or HTML browser opening.',
    'project-file-open-failed': 'Actual eligible-viewer failure; no success claim.',
    'project-file-card-only': 'Card-only provenance: show card #83 / o card, not show in chat.',
    'project-file-no-source': 'No recorded source: no source action or o hint; run is not evidence.',
    'file-source-card': 'Real card scaffold and adjacent messages; from files mark; esc files.',
    'file-source-chat': 'Project chat scaffold and adjacent messages; project prompt destination.',
    'file-source-missing': 'Confirmed absence, exact return route retained.',
    'file-source-failed': 'Timeout is a failure, not gone; retry route retained.',
    'named-files-picker': 'Future /open: registered references in message order, never arbitrary paths.',
    'named-files-picker-empty': 'No files named here. Return preserves conversation, scroll and draft.',
    'knowledge': 'Shared Git documents, Decisions and Specs; no delivery/trust metadata.',
    'knowledge-pinned': 'Pinned first; no duplicate Glossary under Documents; kind above preview.',
    'knowledge-document-end': 'Final Knowledge text above prompt, faithful document edge.',
    'knowledge-empty': 'Shared Knowledge empty, no preview divider.',
    'knowledge-failed': 'First Knowledge failure with an actual reason.',
    'knowledge-stale-failed': 'Previously loaded Knowledge retained on failure.',
    'knowledge-document-gone': 'Confirmed missing Git document; no project-file retention claim.',
    'project-about': 'Project routines, next/trigger/start facts, whole failure status and usage.',
    'project-about-long': 'Long routine breaks at separators; persistent pause reason above.',
    'project-about-failed': 'Routine failure independent of stale usage failure.',
    'project-about-routines-failed': 'Routine failure does not replace known usage with zero.',
    'project-about-usage-failed': 'Usage failure does not hide known routines.',
    'project-about-zero': 'Nothing today; nonzero week, no budget percentage.',
    'project-about-zero-week': 'Nothing this week; no routines row when none.',
}

REPRESENTATIVES = [
    'project-files', 'project-files-many-end', 'project-files-hidden-prompt', 'project-files-stale-failed',
    'project-picture', 'project-file-outside-end', 'project-file-long-name',
    'project-file-markdown-end', 'file-source-card', 'knowledge-pinned',
    'knowledge-document-end', 'project-about', 'project-about-long',
]


@dataclass(frozen=True)
class File:
    name: str
    by: str
    date: str
    month: str = 'december 2026'
    card: str = ''
    source: str = 'message'
    outside: bool = False

    def facts(self):
        return ' · '.join(p for p in [self.by, self.date, self.card] if p)


FILES = [
    File('orders.png', 'designer', 'today 10:18', card='#40'),
    File('export-notes.md', 'developer', 'today 10:12', card='#83'),
    File('websites.md', 'lead', 'yesterday 15:20', outside=True),
    File('contacted.csv', 'lead', '22 dec 09:10'),
    File('receipt-and-order-export-review-notes.md', 'developer', '30 nov 16:20', 'november 2026'),
    File('till-notes.txt', 'mobile', '28 nov 11:06', 'november 2026'),
    File('contacted-october.csv', 'lead', '31 oct 14:10', 'october 2026'),
]

KNOWLEDGE = [
    ('Documents', 'Glossary', 'lead · yesterday'),
    ('Documents', 'Product', 'Onur · 21 dec'),
    ('Documents', 'Design', 'designer · 23 dec'),
    ('Decisions', '1. Orders keep the price they were sold at', 'Onur · 3 dec'),
    ('Decisions', '2. SQLite on each till', 'Onur · 4 dec'),
    ('Specs', 'CSV export', 'lead · yesterday'),
]

# Semantic fixture blocks produce both literal source and illustrative preview.
# This is not a Markdown parser; no arbitrary document is interpreted here.
MARKDOWN = [
    ('heading', 'Checking the export'),
    ('text', 'Open the CSV in Excel. Every amount is in cents, and the fields are separated by semicolons.'),
    ('text', ''),
    ('text', 'The check uses an order with two items and one refund. The total must stay the same after export.'),
    ('text', ''),
    ('heading', 'Still to check'),
    ('bullet', "A customer's name with an accent and an order with two different tax rates."),
    ('bullet', 'An order with no email address.'),
    ('text', ''),
    ('code', 'amount_cents = 1200\nseparator = ";"'),
    ('text', ''),
    ('quote', 'Keep every total unchanged.'),
    ('text', ''),
    ('table', [('Case', 'Expected'), ('Refund', '-1200 cents'), ('Accent', 'José')]),
    ('text', ''),
    ('bullet', 'Final check: an order with no email address.'),
]

def markdown_source(blocks):
    """Spell the fixed semantic fixture as Markdown, without a second text copy."""
    lines = []
    for role, content in blocks:
        if role == 'code':
            lines += ['```text', *content.splitlines(), '```']
        elif role == 'table':
            head, *body = content
            row = lambda values: '| ' + ' | '.join(values) + ' |'
            lines += [row(head), row(['---'] * len(head)), *(row(values) for values in body)]
        else:
            prefix = {'heading': '# ', 'bullet': '- ', 'quote': '> ', 'text': ''}[role]
            lines.append(prefix + content)
    return lines


KNOWLEDGE_TEXT = [
    ('text', 'The words of the shop, and what each one means.'),
    ('text', ''),
    ('heading', 'Order'),
    ('text', 'What one customer buys at once, paid or not.'),
    ('text', ''),
    ('heading', 'Refund'),
    ('text', 'Money given back for an order, whole or in part. An order of its own.'),
    ('text', ''),
    ('heading', 'Till'),
    ('text', 'A device that takes orders in a shop. It has a name and one shop.'),
    ('text', ''),
    ('heading', 'Pairing'),
    ('text', 'Making a phone or a printer known to a till, once.'),
    ('text', ''),
    ('heading', 'Customer'),
    ('text', 'Somebody whose name is on an order. An order needs none.'),
]
