# #165 — drawing corrections after designer run 838

Scope: the 13 findings on `d4b3effd`, plus the operator's subsequent three-row selection finding.
Only this drawing directory changes. No application, shared renderer/composer, spec, phone drawing,
file handling or viewer action is implemented. These are not visually approved drawings.

Entry: [index.html](index.html). Exact emitted pages: [coverage.json](coverage.json).

## Corrections and regression evidence

| Finding | Drawing change / targeted check |
|---|---|
| Both named-files pickers lost card context | Board is the active view; `#83 Semicolons, not commas` stays visible; the prompt writes on #83; `esc card` restores its conversation, scroll and draft. The empty picker offers only that return. |
| Source failure lacked a keyboard retry | Both the content action and footer say `r retry`; `esc files` remains. No `/open files` hint on unread/missing source states. |
| Details showed another, shorter document | One semantic `MARKDOWN` fixture produces the preview and complete literal source, including both paragraphs, both initial bullets, both code lines, quote, table and final bullet. A mutation test checks that a fixture change reaches both views. Run/card/version facts remain fixed above the scrolling source. New `project-file-details-end` exposes the actual source tail; overflow counts use wrapped document rows only. |
| Removal skipped the next file | After removing export-notes.md, `! websites.md` is selected and its whole outside-content warning remains. The prompt is project-only; the removed file's draft is not reattached. |
| Wrong quote mark | `▎` stands inside the document's `│` edge, with normal text and the existing quote-bar role. |
| Missing Markdown roles | Only bullet markers use `marks.marker`; hanging continuation text remains normal. Table headings use `strong`, the table rule is muted. The code fence uses the existing language/inset/plain-edge convention. No shared Markdown changes. |
| Color split gutter showed a line | Column 95 is a space in color and `│` in NO_COLOR. The color picked background extends to the gutter, as the current edge treatment does. |
| Provenance bars were glyph-only in color | `theirs` has identical foreground/background, filling its cell. The person's `▌` uses its own solid accent role. NO_COLOR clears both fills and keeps the literal glyphs. |
| Short chat was top-aligned | The final neighboring message now ends immediately above the prompt rule at every size. The muted `from files` mark still directly precedes the source author. |
| #85 was not a card link | Only `#85`, not its punctuation or neighboring words, gets the ordinary underlined accent `card-link` role. The external filename remains a separate control. |
| Unavailable actions in empty/failed states | Empty/unloaded/first-failed Files prompts address only the project. Empty/first-failed Knowledge has no document-selection or open hints. Loaded lists and retained content keep available actions. |
| No eligible viewer still advertised open | That state keeps its failure and advertises `⏎ Finder` / `r Finder`, never `⏎ open`. Nothing claims a successful reveal. |
| Status did not shorten before useful keys disappeared | The drawing tries full, short and minimal service forms before omitting hints. Offline Files at 80×24 retains `r Finder` and the other available hints beside `× off`; wide offline Files uses `× Forge stopped · waiting for it…`. |
| Operator: stale-failure list lost selection at 60×20 | Reproduced in both modes with an all-size selected-item assertion before the fix. A three-row list now keeps its month, selected file and a combined truthful `↑ 1 above · ↓ 5 more` count. The error remains above it. Added emitted 60×20/120×32 stale-failure specimens in both modes. |

The original 14 drawing tests passed before these corrections. The new targeted checks failed on
the old compositions before their fixes. The later exhaustive selection check independently failed
for the operator's two 60×20 stale-failure cases before the three-row correction.

The final suite has **30 tests**. Structural checks compose **all 54 states × 4 sizes × 2 modes =
432 grids**, not just the emitted representatives. Every populated list must show its selection.
Strict bounds checks reject cell overflow, content in either pane's right margin, and content
replacing headers, prompt rules/composers or the footer rule. Intentional full-width dividers and
selection backgrounds in blank padding are allowed; document text is not exempted.

There are **268 emitted terminal pages**: 216 standard pages and 52 representative pages. The
additional source-end state and small stale-failure specimens account for the eight pages added
since d4b3effd. The two static Mac stand-ins remain separate and unchanged in purpose.

Markup tests check escaped fixture data, inert controls, local link/asset resolution and the SVG's
lack of scripts, external references, embedded pages or fetched images. Generator `--check` compares
every emitted page and the coverage manifest with a fresh in-memory generation.

## Comparison with current Rust in this copy

Read-only comparison; no Rust was edited:

- `theme.rs`: `Marks::marker` is the heading hue without bold; table headers become bold through
  `markup/table.rs`; `Theme::solid` fills a bar's cell only with color. These roles are reproduced
  locally, including normal quote words, muted table rules and an ordinary underlined card link.
- `view/words.rs` and `view/words/table.rs`: `▎`, bullet hanging indents, the named code fence's
  language row/two-cell inset, borderless two-space table gaps, and bold table heads are followed
  for this fixed fixture. This is not a general Markdown parser or a replacement for the renderer.
- `view/chrome.rs::edge`: production uses a glyph painted with matching foreground/background;
  the drawing uses an actual space for its color split gutter. Both produce the required blank
  color gutter and visible plain line, with the same geometry and picked-row continuation.
- `view/chat/flow.rs`: the chat's short-message `AtTheEnd` alignment is retained. Card scaffolds
  and picker headings remain at the top; they are not mistaken for a project-chat transcript.
- `project_files.rs::files_listed`: deletion selects the item at the old index (or the last
  remaining item); its draft is detached. That is websites.md, not contacted.csv, in this fixture.
- `view/chrome.rs::service`: current full/short/minimal lost-service strings are respectively
  `× Forge stopped · waiting for it…`, `× Forge is off · waiting for it…`, `× off`. The drawing now
  has all three rather than holding the full-sized text while discarding useful hints.
- **Footer fitting is an illustration, not an exact port of `Goes`.** The reviewed grids retain
  two-cell gaps between hints; current Rust uses three. Rust can discard already-said `First`
  hints (and on disconnect `Next` hints) before choosing its minimal status. This correction
  follows the explicit request to try shorter service text before dropping useful drawing hints.
  Future source, viewer and picker keys do not yet have production priorities. No production
  footer behavior is changed or represented as newly shipped.
- `view/knowledge.rs::text_rows` uses `Words::page`, without the bot-message edge in a standalone
  document today. The document provenance edge here is the explicit #165 handoff proposal.
- The existing ordinary composer still has an unmarked margin in `view/compose.rs` and its tests.
  The previously reviewed `❯` drawing correction is preserved. Shared wrapping, growth, drafts,
  sending and all #139 work remain untouched.
- Monthly delivered outputs, exact message provenance/return, `/open`, safe viewers and Finder
  are future #165 behavior, not actions available in this Rust copy. ADR 55 maintained texts
  remain database records, newest-version-only on screen; source-code changes remain on cards.
  No filenames are interpreted as paths, no version browser is added, and phone access is unchanged.

## Inspection and remaining gaps

Printed and checked these 15 distinct final grids (no raster inspection):

- 80×24 color: `named-files-picker`, `named-files-picker-empty`, `file-source-failed`,
  `project-file-removed`, `file-source-chat`, `project-file-details`, `project-file-details-end`,
  `project-file-markdown-end`, `project-file-open-failed`, `project-files-off`.
- 60×20 color: `project-files-stale-failed`.
- 140×32 color: `project-files`, `project-file-details-end`, `file-source-chat`.
- 140×32 NO_COLOR: `project-file-markdown-end`.

Printed grids and role/markup checks are not browser screenshots. The operator will independently
render and inspect the final pages. Browser font/glyph rasterization, the two rendered system
stand-ins, terminal input/mouse hit areas, accessibility and real scrolling/focus/return/draft behavior
remain unverified. File indexing/storage, safe viewer policy, source mapping, exports and Finder
remain unimplemented. No visual sign-off or runtime claim follows from passing these tests.

Useful print-only checks (no viewer launch):

```sh
python3 -B docs/design/files-165/generate.py --print named-files-picker
python3 -B docs/design/files-165/generate.py --print file-source-chat --width 140 --height 32
python3 -B docs/design/files-165/generate.py --print project-file-details-end
python3 -B docs/design/files-165/generate.py --print project-file-markdown-end --width 140 --height 32 --mode no-color
python3 -B docs/design/files-165/generate.py --print project-files-stale-failed --width 60 --height 20
```

Checks passed: generator regeneration and `--check`, all 30 drawing tests, `git diff --check`,
`cargo fmt --all`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and
`cargo test --workspace --locked`. Workspace tests used their existing isolated fixtures; ignored
cases stayed ignored. They do not exercise these future file/viewer controls.

No external viewers, actual Finder action, simulator, network assets, interactive app/real-bot
launches, merges, pushes, deployment, publication or card-status changes are part of this correction.
