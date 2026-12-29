# #165 — terminal drawings only

Entry: **[index.html](index.html)**. Exact list: **[coverage.json](coverage.json)**.

Local static handoff from **designer run 832**, supplied in full in the card conversation.
Base: `141172fa`, in the existing `forge/card-165` copy. The iPhone direction is approved;
these terminal drawings are **not visually approved**. All changes stay in this directory.
No app, renderer, spec, shared composer, phone drawing or permission changes.

**Correction pass after `d4b3effd`:** all 13 findings from designer run 838 and the operator's
60×20 stale-list selection finding are addressed in the local drawings. Exact corrections,
regression evidence and differences from current Rust: **[review-838.md](review-838.md)**.

## Read / regenerate

No server, package installation, browser automation or external viewer is needed by the generator.
Onur will render and inspect independently. HTML has no scripts, live controls, filesystem links,
application URLs or network assets. Underlined controls **inside frames are inert spans**. Index
links only visit another local drawing. Literal HTML and all fixture data are escaped.
A restrictive CSP prevents scripts, network loads, forms and embedded pages.

From the repository root:

```sh
python3 -B docs/design/files-165/generate.py
python3 -B docs/design/files-165/generate.py --check
python3 -B -m unittest discover -s docs/design/files-165 -p test_drawings.py
python3 -B docs/design/files-165/generate.py --print project-files --width 140 --height 32
```

`scenes.py` owns fictional data and the coverage list. `layout.py` owns shared compositions.
`grid.py` bounds and escapes the cell grids. `generate.py` emits static pages, index and manifest.
`terminal.css` uses the existing Theme roles and system monospace fonts, with no downloads.
Nothing here parses delivered paths, reads the project's kept files, talks to Forge or implements
file handling. Generation writes only known mockup outputs below this directory.

The measured frame excludes its caption and instructions. Use 100% browser zoom. Lines are fixed
20 px high, 14 px system monospace, with explicit `ch` widths on each styled run; no font shrinking,
responsive rearrangement, CSS overflow hiding or layout-changing end probes. The specimen's Unicode
characters are all single-cell. These are illustrative cell grids, not the production text wrapper,
Markdown parser or terminal emulator.

## Coverage

- **54 states × 2 sizes × 2 modes = 216** standard terminal drawings: `80x24-{color,no-color}/`
  and `140x32-{color,no-color}/`.
- **13 representative states × 2 sizes × 2 modes = 52** additional drawings:
  `60x20-{color,no-color}/` and `120x32-{color,no-color}/`.
- **268 terminal frames total**, plus **2 separate system stand-ins**:
  `mac-default-viewer.html` and `mac-reveal-finder.html`.
- Each index row names the state, its purpose and every actual variant. Base, intermediate,
  scroll-end and source-target drawings are separate pages, not simulated scrolling.
- Files: newest maintained text with bot/date/card and recorded message source; three months;
  oldest item and full final date; empty, pre-/post-200 ms loading, first/stale list and text
  failures, offline, hidden prompt and focused typing; Markdown base/middle/end, hanging bullets,
  code, quote and table; literal HTML/JSON; long delivered name; pinned untrusted warning and end;
  successful empty text; removal before/after and last-file return; source/details without a
  version browser; image metadata/outside/expiry; unknown-kind Finder route; viewer failure;
  card-only provenance and no provenance.
- Sources: real card and project chat scaffolds with surrounding messages, muted `from files`
  before the exact fictional source author, explicit `esc files`, confirmed absence and timeout
  with retry. `project-files` pairs with `file-source-card` for export-notes.md's fictional
  developer 10:12 message on #83, invoked at version 9. The manifest names this fixture target;
  these are not real message IDs or an RPC proposal. No nearby-message fallback.
- Future named-files picker: registered references in message order and empty state. Both retain
  their originating card #83, its prompt and `esc card` return. No general filesystem picker.
  Existing conversation draft and scroll would survive return.
- Knowledge: Documents, Decisions and Specs; Pinned before the rest without duplicate Glossary;
  pinned kind and reader end; empty, first/stale failure, confirmed missing document. Git author
  and time, not delivery provenance or invented trust.
- About: project routines/usage, long trigger/status wrapping, persistent global pause reason,
  independent routine/use failures and stale totals, nothing today and nothing this week.
  Whole `off after failing`, failure color and qa attribution remain. No Run now or switches.

### Geometry and focus

Sidebar at **110** terminal columns: 29 cells plus its divider. Split only at **140**, where the
page is **64 / 1 / 45** cells. At 120 it keeps the sidebar and stacks list/preview. Three-cell
margins; marks occupy the margin, document text shares the same left edge. Files' stacked list
is at most **one third of reserved body rows**, Knowledge's at most **one half**, counting headings
and overflow rows. The selected entry and its month stay visible, even in a four-row list;
omitted counts count entries, not headings or spaces. No empty month groups.

The existing one-row prompt reserves its rule and text before laying out content. At these sizes
it needs no extra blank padding rows. The hidden prompt returns exactly two rows. Footer is
separate. Whole names and missing facts appear above the preview when needed; facts give way
before a name is cut. The long-name example is a **future delivered output**, not an ADR 55
maintained name: ADR 55's 40-character name limit is unchanged.

Selected backgrounds cover **every cell** of the pane row, including marker, filename and metadata.
The split gutter is a space in color, continuing the selected row's fill; NO_COLOR shows `│`.
Document/quote bars fill their whole cell in color and retain their glyph without color. Code uses
its existing inset and plain-only edge. NO_COLOR has no hues or panel fills; selection is reversed
with `›` and bold title, links stay underlined, and document/status/trust glyphs remain. Geometry
is identical between modes.

**Review correction from Onur:** ordinary prompts have `❯` in the middle cell of the existing
three-cell margin, muted when idle and accent when typing; text still begins at cell 4 of the
page. Recipient `shop` / `lead` is text, surrounding idle hint muted. Hidden prompts and special
form samples do not gain that mark. In this copy, `compose.rs` and `page_prompt/tests.rs` still
explicitly draw/expect the older unmarked margin. This correction is in **drawings only**, not a
claim that the renderer already does it. Shared wrapping, growth, drafts and sending stay on #139.

Each HTML page has expandable keyboard/mouse/focus/return instructions outside its grid. Those
are descriptions, not event handlers. Typing's Enter says send; visible filenames behind it never
receive Enter. Source navigation starts in read focus, never transfers a keypress to an answer.
External viewer return would leave Forge on the same item. A maintained text returns at its
newest version and nearest valid position, while the invoked source remains version-bound.
No saved draft silently transfers to another file after removal.

### Static Mac stand-ins

Separate from all terminal frames, clearly captioned **drawing only**. Preview fits the existing
fictional shop Orders / Export CSV image whole; Finder shows the exported copy selected. No Forge
composer, source navigation or approval controls appear inside either system window. `orders.svg`
is the unchanged inline SVG from `docs/design/ios/project-file-picture.html` (the fictional asset,
not an actual delivered PNG). No real person's files, materialization, viewer launch or execution.

## Existing versus proposed

**Today:** ADR 55 maintained `.md`, `.txt`, `.csv`, `.json`, `.html` texts live in the database,
not workspace paths. Newest version only on screen; older versions remain available through
existing tools/CLI, not a screen version browser. Existing trust, removal retention, Knowledge
Git groups/pins/folder view, project routines and token summaries remain their own concepts.
Source-code changes stay on cards. Knowledge stays shared, before factory in the sidebar; About
keeps routines and project use. Factory used remains separate.

**Future / drawing proposals, not shipped:** always-available empty Files tab; monthly combined
output index; recorded exact-message source jump and return; bot-posted/retained pictures;
sent immutable attachments; safe default viewer/Finder controls; exported copies of database
texts; named-files `/open` picker. A maintained text appears once at its newest write; a delivered
attachment denotes sent bytes. A mention does not duplicate a maintained file. Never infer
outputs from arbitrary paths, Markdown addresses or filenames in prose. General binary delivery
is not specified. The spec-relay §8 PNG/JPEG retention/rewrite rules do not mean those stores or
bot tools exist. Phone access to kept texts remains refused today.

Opening would require verified supported bytes **and** an eligible safe viewer. Unknown types,
active content, executables and executable associations go to Finder, never execution. Extension
alone is insufficient. HTML stays literal and does not gain browser opening. Type/viewer policy,
export-copy lifecycle and path checks are future reviewed implementation work. An exported text
copy is not the database file and cannot silently write back.

**Proposed amendments only, not edited here:** spec §17.2 Files availability/monthly output model;
§17.3 open/Finder, provenance, named-files picker and Files return; relay §8.6 named picture
controls without inline terminal images; output identity/source/trust/retained metadata; DESIGN.md
project-files paragraph per run 832. No RPC invented, no PRODUCT.md edit for this drawing pass.

## Verification and remaining gaps

The test was introduced before the generator (missing-module failure). The reported missing
composer marker then failed its dedicated test before its fix; text-grid inspection found and
proved a four-row viewport could omit the selected untrusted file, then corrected it. Tests cover
all generated dimensions, sidebar/split boundaries, row caps, reserved prompts, end targets,
full-name restoration, whole-row picked styles including metadata, idle/typing marker placement,
recipient style, hidden/form marker exclusion, static markup, escaped literal content, missing-byte
control omission, local stand-ins and reproducibility. No production deny case was changed.

The correction suite additionally checks all **432** compositions (every state at 60×20, 80×24,
120×32 and 140×32, in both modes), including non-emitted small/medium variants. Every populated list
must retain its selected item, including a three-row stale-failure list. Content may not cross pane
margins or overwrite reserved chrome; selection backgrounds and full-width dividers remain valid.
Complete Markdown source and preview derive from one fixture, with separate source-base/end pages
and truthful wrapped-row overflow counts. Self-contained links and SVG dependencies are checked.

**Remaining:** independent rendering/visual inspection of the final 268 frames and both stand-ins;
font/glyph rasterization across actual terminal fonts; actual terminal input, mouse hit areas,
scrolling, focus/draft/return and accessibility behavior; file storage/indexing, source mapping,
viewer policy, exports and Finder implementation. The drawings cannot verify any of these runtime
behaviors. No functional implementation, visual sign-off, external viewer/native-app launch,
simulator, real bot launch, merge, deployment, publication or card-status move was performed.

Checks passed before the local commit:

- `python3 -B docs/design/files-165/generate.py --check`: all 268 terminal frames and both stand-ins current.
- `python3 -B -m unittest discover -s docs/design/files-165 -p test_drawings.py`: **30 passed**.
- `cargo fmt --all`: passed; no source changes.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: passed.
- `cargo test --workspace --locked`: passed (the workspace's existing ignored tests remain ignored).
  These are the existing isolated regression tests, not an exercise of future file/viewer behavior.

References read: run 832 handoff in the card, ADR 55, `docs/design/sidebar-screens.md`, the existing
sidebar HTML, `docs/design/project-files-screens.md`, Theme, current compose/page-prompt code and
tests. Where the handoff proposes future behavior it is labelled rather than silently changing
these sources. No design decision was delegated or new bot launched.
