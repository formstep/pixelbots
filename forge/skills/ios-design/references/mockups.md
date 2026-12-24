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
    <span class="bar-button round"><i class="sym sym-chevron-left"></i></span>
    <span class="bar-title">Routines</span>
    <span class="bar-button waiting-mark"><i class="sym sym-diamond-fill"></i>4</span>
  </div>
  <div class="content">
    <div class="row no-lead">
      <span class="row-main">
        <span class="row-title">board-summary</span>
        <span class="row-sub">on · lead · today 17:45</span>
      </span>
      <span class="row-tail"><i class="sym sym-chevron-right"></i></span>
    </div>
  </div>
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
| `.bar` with `.bar-button`, `.bar-title`, `.factory-button`, `.waiting-mark`, `.bar-gap` | The top bar |
| `.content` | What scrolls. `.no-bar` without a top bar, `.above-field` over a message field, `.newest` anchored at the bottom, `.wide` for first run |
| `.tabbar` with three `.tab`, one `.on` | The tab bar, with `.edge-bottom` behind it |
| `.composer` with `.field` | The message field, with `.edge-field` behind it |
| `.scrim` and `.sheet` with `.grabber`, `.sheet-bar` | A sheet, as tall as what it holds, over the screen it came from, which the page draws first |

Inside `.content` and `.sheet` use the components DESIGN.md names: `.section-label`, `.row`,
`.status`, `.reach`, `.empty`, `.failure`, `.skeleton`, `.chat` and its parts, `.ask` and its
parts, `.button`, `.choice`, `.facts`, `.page-head`, `.block`, `.group`, `.item`.

## Rules

- No `style` attribute and no `<style>` in a page.
- Text gets its style from a component, or from a text-style class (`.body`, `.subheadline`,
  `.footnote`, `.mono`, `.strong`) and a color class (`.muted`, `.accent`, `.good`, `.bad`,
  `.bot-violet`).
- A symbol: `<i class="sym sym-chevron-right"></i>`. It takes the color and size of the text
  around it. Adding one means adding a mask to `ios.css` in a class named after the SF Symbol,
  dots written as dashes. Draw the mask yourself, simply; never copy Apple's artwork.
- A spark beside a name: `<span class="spark bot-lime">✢</span>`. The character and hue are the
  terminal's for that bot (DESIGN.md, Sparks and avatars).
- An avatar in a row's lead is three cells:
  `<span class="avatar bot-lime"><i></i><b>✢</b><i></i></span>`. Working:
  `<i>·</i><b>✶</b><i>·</i>`. Queued: the last cell is `<i class="badge-muted">…</i>`.
  Interrupted: `<i class="badge-bad">■</i>`.
- A status: `<span class="status asks"><i class="sym sym-diamond-fill"></i>asks you</span>`.
- A command: each word in `<span class="w">`, so a line wraps between words only.
- When the stylesheet lacks something, add it there under DESIGN.md's name, with a comment that
  says what it's for, and add it to DESIGN.md.

## Pictures

```sh
docs/design/ios/render.sh <out-dir> <width> <theme> <size> <page>...
docs/design/ios/render.sh /tmp/shots 402 dark large bots chat
docs/design/ios/render.sh /tmp/shots 375 light ax3 all
```

It needs Google Chrome on the Mac and writes only in `<out-dir>`: one `<page>.png` each at twice
the points, and Chrome's own throwaway profile in `<out-dir>/.chrome`. Use a folder outside the
repository, and a new one for each width, appearance and size, since a picture is named after its
page only.

What a picture can't show: glass, the keyboard, motion, VoiceOver, the system's real bars and
sheets. Those are checked in the Simulator, with the `ios-design-review` skill.

## Contrast

```sh
python3 forge/skills/ios-design/references/contrast.py docs/design/ios/ios.css
```

It reads the color roles from the stylesheet, lays glass over the canvas, and prints each role's
contrast on the canvas, the panel, the raised fill and glass, in dark and light, with "UNDER 4.5"
where a text role falls short. Only `text` is ever set on `raised`, so a shortfall in that column
alone is allowed for the other roles.

## Measuring

`python3 references/measure.py docs/design/ios 402 large` opens every page in headless Chrome
and lists what breaks a rule: a tap target under 44 points, something left of the margin, a
hairline that doesn't start at the row's text, a symbol off the center of a round button, a row's
lead off its first line, and text cut by its box. It works on a copy in a temporary folder. Run
it at 375, 402 and 440, and at `ax5`. It measures boxes, not the ink of a glyph, so look at the
picture too.
