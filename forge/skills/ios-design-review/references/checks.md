# The checks, one by one

Open the native app picture and current reference together with `read_file`.
Use iPhone 18 Pro at 402 points and normal text size. Compare in points: a 3x app picture has
three pixels per point; `render.sh` pictures have two. Current measures and component names
come from [DESIGN.md](../../../../apps/ios/DESIGN.md), not historical screenshots.

## Color and type

| Check | How to inspect it |
|---|---|
| Accent | Find each use and compare it with the platform's current rules: Chat's question count, waiting mark and ready send button on the phone; the Mac also has its documented first-answer and selection treatments. |
| Status | The mark carries color; the word stays in its text role. A state is never color alone. |
| Answers | Phone answers have equal width, height, fill and weight; the Mac's first answer follows its own design. |
| Bot hue | It belongs to the bot's face and named author, not its prose. Picture stages use dark hues even in light appearance. |
| Roles | Inspect light appearance for leftover dark-only colors. Text needs 4.5 to 1 contrast unless the control is disabled. |
| Typography | Compare each line with current phone or Mac Type rules; do not require the retired serif. Names in lists remain regular unless DESIGN.md says otherwise. |
| Monospace | Commands, paths, branches, code, diffs and pairing digits use the documented monospaced face. |
| Case and digits | Compare case with the spec; align times and numeric columns. |
| Icons | App icons follow current Fluent mappings; system controls use their native symbols. |

## Space, rows and faces

Use the current named measures in DESIGN.md's Phone, Space, Work, Projects and Bots sections.
Measure against those values rather than retaining another numeric table here.

| Check | How to inspect it |
|---|---|
| Alignment | Trace the named margin and text edges; center narrower icons in the lead column. |
| Gaps | Compare message, ask, row and section spacing with the relevant component. State whether a discrepancy is measured or judged by eye. |
| Shared rows | Compare Chat, Projects and Bots where they share a component, without forcing different components into one old row shape. |
| Decoration | No unexplained lines, shadows or boxed rows may replace the documented hierarchy. |
| Content | Titles wrap where required, timestamps occupy their specified place and arrows appear only where designed. |
| Faces | Use the Mac-supplied face and hue, sharp whole pixels, with room to the text and edge; no invented badge or state-dependent shape change. |
| Page heads | Chat has its lead head; Projects and Bots have the titles in their specified bars. |
| Repetition | No summary repeats the list below it; board columns keep their documented counts. |

## Scroll edges, tabs and prompt

Inspect partway down, at the end, in Chat and in light appearance.
Use the system scroll-edge treatment, with solid ground behind readable controls; do not add
historical app-drawn fades. Nothing readable crosses titles, recipient previews or bottom controls.
The final content can be scrolled clear of them, including with a tall draft or question panel.
Check Reduce Transparency's ground as well.

Chat, Projects and Bots are the phone's tabs on supported pages. Only Chat has a prompt.
Talk returns there with the relevant prefix and preserved draft, sending nothing.
Check the current prompt height, inset, discs, question panel and tabs against DESIGN.md's
named measures. The chosen tab uses its filled form and documented ground; other tabs remain
neutral outlines. Chat's question count disappears when nothing waits.

With the keyboard up, inspect the tabs' documented disappearance, prompt position, growth and
scrolling. The recipient preview identifies the actual bot, including unknown-recipient errors,
and stays on readable ground. Mention choices have full hit targets. After sending, the UI must
not claim a message went somewhere else or that unsent Talk text was sent.

## States

| State | Required inspection |
|---|---|
| First load | Show the correct frame immediately, then the specified still loading placeholders and delay. |
| Empty | Show the spec's single sentence in its documented place. |
| Failed | Keep useful existing content with the Mac's exact failure and an available next action, not a fabricated success or alert. |
| Mac away | Show the reach line, stop stale counters and faces, disable answers and Stop with a reason, and preserve writable Chat. |
| Not known or gone | Use the specified words and unavailable behavior rather than a blank or misleading state. |

## Exact asks and answers

| Check | How to inspect it |
|---|---|
| Order | Compare head, warning, box, facts, answers and the line under them. |
| Authorship | Only bot or command text and the documented fact labels belong in the box; Pixelbots' own words remain distinct. |
| Whole content | Compare with the fixture character for character, including warnings, paths and visible hidden characters; no ellipsis, fold or sideways scroll. |
| Literal text | Do not interpret Markdown or turn numbers, addresses or other ask text into tappable links. |
| Content before answers | At the initial scroll position, answers to a long ask remain after its content, never pinned over it. |
| Signature | Both signed answers carry Face ID; unsigned questions and mentions carry none. |
| Disabled answers | Show the reason and current disabled styling, including the required delay after a changed ask. |
| Unavailable answers | Answered and Mac-only states show why they cannot be answered here. |
| Stable identity | Queue insertions, removals and answers elsewhere cannot retarget the answer being read or pressed; require a UI test. |

## Native parts and privacy

Navigation, back, sheet detents and grabber, menu, confirmation, progress and keyboard are native.
Do not reject them for differing from mockup stand-ins. Apply current bar titles rather than
requiring an empty center everywhere. Factory-switching indicators follow DESIGN.md.
No content may leak into notifications, the lock screen, behind the app lock or the app switcher.

Every phone hit target measures at least 44 by 44 points, or 132 by 132 pixels at 3x.
For small visible marks, ask for the hit-tested frame rather than assuming the ink is the target.

## What pictures cannot prove

Ask app-developer for behavior and UI tests covering:

- VoiceOver's row and control readings, heading semantics, tab traits and selected position.
- Tabs' long-press labels, remembered positions and reselection returning to their first page and top.
- Keyboard-following motion and dismissal that preserves the draft.
- Recipient-preview announcements on changes, not on every letter.
- Stable selection without distracting tab motion.
- Reduce Motion using fades and still faces, plus the documented haptics.
- The delay before answers become available after a change.
- Exact answer identity despite queue changes, and privacy during backgrounding and lock.
