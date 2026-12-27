# The mockups: pages, stylesheet, pictures

Read this when you write or change a page in `docs/design/ios/`.

## What's in the folder

- `ios.css`: the one stylesheet. Its variables and classes carry the names in
  `apps/ios/DESIGN.md`. Its opening comment says how it's laid out.
- `ios.js`: reads a page's address and sets the phone, the appearance and the text size.
- `render.sh`: draws pages as PNGs with the Chrome on the Mac.
- `<screen>.html`, `<screen>-<state>.html`: one screen each. The HTML is the source: no
  generator stands behind it.
- `README.md`: every page, by flow.

## One page shows every variant

`ios.js` sets three attributes on `<html>` from the address:

| In the address | Attribute | Values |
|---|---|---|
| `w=` | `data-device` | `393` (the default, 393 by 852), `402` (402 by 874), `440` (440 by 956), `375` (375 by 667, no island, no home indicator) |
| `theme=` | `data-theme` | `dark` (the default), `light` |
| `size=` | `data-size` | `large` (the default), `xxxl`, `ax3`, `ax5`: Apple's Dynamic Type sizes |

`bots.html?w=375&theme=light&size=ax3` is the Bots tab on the smallest phone, in light, at the
third accessibility size. A page whose name ends in `-light` has `data-theme="light"` written on
its `<html>` and exists only because the spec links it.

## A page

```html
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Routines</title>
<link rel="stylesheet" href="ios.css">
<script src="ios.js"></script>
</head>
<body>
<div class="screen">
  <!-- the status bar, copied from any page -->
  <div class="bar">
    <span class="bar-button round" role="button" aria-label="Back"><i class="sym sf-chevron-left"></i></span>
    <span class="bar-title">Routines</span>
    <span class="bar-gap"></span>
  </div>
  <div class="content above-dock">
    <div class="row" role="button">
      <span class="row-lead"><span class="face f-lead bot-orchid" aria-hidden="true"></span></span>
      <span class="row-main">
        <span class="row-title">board-summary</span>
        <span class="row-sub">on · lead · today 17:45</span>
      </span>
    </div>
  </div>
  <!-- the dock, copied from bots.html -->
  <div class="home"></div>
</div>
</body>
</html>
```

Copy the nearest page and change its content. The parts of a screen, outside in:

| Class | What it is |
|---|---|
| `.screen` | The phone's screen. One per page |
| `.statusbar`, `.home` | Stand-ins for the system's status bar and home indicator |
| `.bar` with `.bar-button`, `.bar-title`, `.factory-button` with `.elsewhere`, `.bar-gap` | The top bar. Nothing stands at its trailing side: `.bar-gap` keeps the title centered |
| `.content` | What scrolls. `.above-dock` over the dock, `.no-bar` without a top bar, `.newest` for a chat, anchored at the bottom, with `.under-bar` when it runs on under the bar, `.with-line` for a chat under a reach line or a failure, `.scrolled` with a `.list` for a list drawn at its end, `.wide` for first run |
| `.edge-top` | The fade under the top bar, for a page that runs on under it |
| `.dock` with `.field` and `.tabs` | The prompt and the three tabs, with their own fade: `ph-tray` with `.count`, `ph-kanban`, a `.face`, with `.unread` for something new. The chosen one is `.on`, with the `-fill` icon. `.writing` with the keyboard up, then without `.tabs` and with `.keyboard` after it. `.starts` over the field says what sending does, `.starts.sent` what it did |
| `.scrim` and `.sheet` with `.grabber`, `.sheet-bar` | A sheet, as tall as what it holds, over the screen it came from, which the page draws first |

Inside `.content` and `.sheet` use the components DESIGN.md names: `.page-name`,
`.section-label`, `.row`, `.status`, `.reach`, `.empty`, `.failure`, `.skeleton`, `.chat` and its
parts, `.ask` and its parts, `.ask-list` for the asks on Waiting, `.button`, `.choice`, `.facts`,
`.page-head`, `.block`, `.group`, `.faces` around the list of bots.

## Rules

- No `style` attribute and no `<style>` in a page.
- Text gets its style from a component, or from a text-style class (`.body`, `.subheadline`,
  `.footnote`, `.mono`, `.strong`) and a color class (`.muted`, `.accent`, `.good`, `.bad`,
  `.bot-violet`).
- An icon of the app: `<i class="sym ph-caret-right"></i>`, a character of Phosphor's own font, in a
  class with Phosphor's name; the filled cut ends in `-fill`. It takes the color and size of the text
  around it. Adding one means a line in `ios.css` with its character from Phosphor's `style.css`, a
  line in DESIGN.md's table of symbols, and the same character in `Symbol.swift`.
- A symbol the system draws (back, close, Face ID, a menu's rows): `<i class="sym sf-faceid"></i>`, a
  mask in a class named after the SF Symbol, dots written as dashes. Draw the mask yourself, simply;
  never copy Apple's artwork.
- A face: `<span class="face f-developer bot-teal" aria-hidden="true"></span>`, beside a name, in a row's
  `.row-lead` or first in an `.ask-head`. Where it stands decides its size; never set one. The shape
  and the hue are always the same bot's (DESIGN.md, Faces). A project's lead is `ph-hash`.
- In a `.row-tail`, a number stands in its own `<span>`, or it's lost at the largest sizes.
- A status: `<span class="status asks"><i class="sym ph-tray"></i>asks you</span>`.
- A command: each word in `<span class="w">`, so a line wraps between words only.
- When the stylesheet lacks something, add it there under DESIGN.md's name, with a comment that
  says what it's for, and add it to DESIGN.md.

## Pictures

```sh
docs/design/ios/render.sh <out-dir> <width> <theme> <size> <page>...
docs/design/ios/render.sh apps/ios/build/402-dark 402 dark large bots chat
docs/design/ios/render.sh apps/ios/build/375-light-ax3 375 light ax3 all
```

It needs Google Chrome on the Mac and writes only in `<out-dir>`: one `<page>.png` each at twice
the points, and Chrome's own throwaway profile in `<out-dir>/.chrome`. Use a folder under
`apps/ios/build/`, which git ignores and `read_file` can open, and a new one for each width,
appearance and size, since a picture is named after its page only.

`read_file` shows a PNG as a picture. Look at the screen as it is before you design, and at each
render after.

What a picture can't show: glass, the real keyboard, motion, VoiceOver, the system's own bars and
sheets, how the fades feel. Those are checked in the Simulator, with the `ios-design-review`
skill.

## Contrast

```sh
python3 forge/skills/ios-design/references/contrast.py docs/design/ios/ios.css
```

It reads the color roles from the stylesheet, lays glass over the canvas, and prints each role's
contrast on the canvas, the panel, the raised fill and glass, in dark and light, with "UNDER 4.5"
where a text role falls short. Only `text` and `muted` are ever set on `raised`, so a shortfall
in that column alone is allowed for the other roles.

## Measuring

`python3 references/measure.py docs/design/ios 402 large` opens every page in headless Chrome
and lists what breaks a rule: a tap target under 44 points, something left of the margin, a
hairline that doesn't start at the row's text, a symbol off the center of a round button, an icon in a
row's lead off its first line, and text cut by its box. It works on a copy in a temporary folder, with
the app's own fonts. Run it at 375, 402 and 440, and at `ax5`. It measures boxes, not the ink of a
glyph, so look at the picture too.
