# Mockups of Pixelbots for iPhone

**These pages draw the app as it looked before 2026-12-31.** Since then the app's own pictures are
the design: each place is drawn by the app on the made-up factory (`-demo -open <place>`), and
[apps/ios/DESIGN.md](../../../apps/ios/DESIGN.md) says what became of each screen here (The
places). No page is redrawn or added. They stay because the specs and the tests still name them,
and because `ios.css` carries the names of DESIGN.md's colors, text styles and spaces, which the
tests hold the code to.

One HTML page for each screen and state of the iPhone app, over one stylesheet. How the app
looks is decided in [apps/ios/DESIGN.md](../../../apps/ios/DESIGN.md), whose names the
stylesheet carries. What each screen does and says is in [docs/spec-ios.md](../../spec-ios.md).

- **The HTML is the source.** No generator stands behind a page: change the page.
- **A page is a drawing in a browser,** not the app. The status bar, the top bar's glass, sheets,
  menus, the keyboard and the lock screen are stand-ins for Apple's own parts, and so are the masks
  whose class starts with `sf-`. The sans is the app's own font file, loaded from `apps/ios`. The icons
  (`ph-`) are Phosphor's, which the app had then: its two fonts lie in `fonts/Phosphor` here, with
  their license. The app's icons are Fluent's now. The prompt and the tabs under it are the app's own.
- **Every page shows the same made-up factory:** acme, at 10:44 on Thursday 24 December, with six bots:
  lead, developer, mobile, qa, reviewer and designer. `bots-states` alone has nine.
- **A sheet stands over the screen it came from,** and is as tall as what it holds.
- **The faces are the real ones,** as the app draws them: `.f-lead` and the like in `ios.css` are a bot's shape
  in its hue, and `.bot-sky` and the like color its name. A bot has the same two on every page. They stand still
  here; in the app they blink now and then, and move a little more while their bot works.
- **It has three projects at work,** shop, checkout and mobile till, and four quiet ones. Three things
  wait: qa's command on #85, the finished #80, and designer's question on #40.
- **Something waits in another factory too** (notes-app), so acme's name has the grey tray wherever it
  stands, but on a first load.

| File | What it is |
|---|---|
| [ios.css](ios.css) | The stylesheet: color roles, text styles, spaces, components |
| [ios.js](ios.js) | Sets the phone, appearance and text size from a page's address |
| [render.sh](render.sh) | Draws pages as PNGs with the Chrome on this Mac |

## Seeing a page

Open it in a browser. The address picks the variant:

| Add | For |
|---|---|
| `?w=393` (the default), `?w=402`, `?w=440`, `?w=375` | An iPhone 15 Pro, an iPhone 17 Pro, the widest iPhone, an iPhone SE (no island) |
| `&theme=light` | The light appearance. Dark is the default |
| `&size=xxxl`, `&size=ax3`, `&size=ax5` | Larger text, by Apple's Dynamic Type sizes |

As pictures, at twice the points, into a folder outside the repository:

```sh
docs/design/ios/render.sh /tmp/shots 402 dark large all
docs/design/ios/render.sh /tmp/shots-ax3 393 dark ax3 projects ask-command
```

How to write a page is in the designer's skill,
[ios-design](../../../forge/skills/ios-design/references/mockups.md).

### Files/Knowledge scroll checks

The docked Files/Knowledge drawings opt into `.screen.files-page`: their last content clears
`space-2xl` above the dock's actual height, including a wrapped hint or the sent line. The scroll
viewport reaches the dock so intermediate lines pass through its fade; `space-xs` of extra end
padding protects serif descenders outside their line box. This is a mockup layout correction,
not a change to ordinary chats. Writing and whole-picture drawings keep their existing layouts.
Source-message filename actions wrap without reducing their text size.

Check the committed layout, **without injecting CSS, adding wrappers or moving the dock**. At
375 AX5, 393 AX3 and 375/393/402/440 Large, in both appearances, load the repository fonts before
scrolling the existing `.content`:

```js
await Promise.all([...document.fonts].map(font => font.load()));
await document.fonts.ready;
const content = document.querySelector('.content');
const dock = document.querySelector('.dock');
const gap = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--space-2xl'));
content.scrollTop = content.scrollHeight;
console.assert(content.scrollWidth <= content.clientWidth + 1, 'horizontal overflow');
console.assert(content.lastElementChild.getBoundingClientRect().bottom <=
  dock.getBoundingClientRect().top - gap + 1, 'last row under dock/fade');
```

In `project-file-source`, check the whole final message, “qa can use the same order on #85.”;
in `project-files`, the final date, “22 December 09:10”. Scroll to `.source-mark` in both source
drawings and then to `.says .text-button`, keeping each target whole inside the viewport. Check
the entire filename and its tap area, not just the button's box. Keep base, end and target
pictures separate. These are browser-layout checks, not proof of app navigation or scrolling.

## The pages, by flow

### First run

| Page | Shows |
|---|---|
| [welcome](welcome.html) | The app without a pairing |
| [welcome-failed](welcome-failed.html) | A code that's used up or wrong |
| [pair-scan](pair-scan.html) | Scanning the code |
| [pair-camera-off](pair-camera-off.html) | The camera isn't allowed |
| [pair-camera-missing](pair-camera-missing.html) | The camera doesn't start |
| [pair-paste](pair-paste.html) | Pasting the code, a sheet |
| [pair-confirm](pair-confirm.html) | The six digits, waiting for the Mac |
| [pair-wrong-mac](pair-wrong-mac.html) | The code came from another Mac |
| [welcome-face-id-off](welcome-face-id-off.html) | Face ID is turned off for Pixelbots |
| [pair-paste-empty](pair-paste-empty.html) | The sheet before a code is in it |
| [pair-paste-wrong](pair-paste-wrong.html) | A text that's no code |
| [pair-connecting](pair-connecting.html) | After Pair, before the digits |
| [keys-closed](keys-closed.html) | iOS didn't open the Keychain at the start |
| [pairing-unreadable](pairing-unreadable.html) | A pairing this app can't read |
| [notifications-ask](notifications-ask.html) | The app's own question before iOS's |

### Outside the app, and its lock

| Page | Shows |
|---|---|
| [lock-screen](lock-screen.html) | The two notifications |
| [locked](locked.html) | The app lock |
| [update](update.html) | The app and the Mac's Pixelbots don't fit together |
| [not-let-in](not-let-in.html) | The Mac no longer lets this phone in |
| [not-your-mac](not-your-mac.html) | The Mac that answered isn't the paired one |

### Waiting, the first tab

| Page | Shows |
|---|---|
| [waiting](waiting.html), [waiting-end](waiting-end.html) | Three things wait, each whole: top and end |
| [waiting-long](waiting-long.html) | A long command, with thirteen more under it |
| [waiting-mac-only](waiting-mac-only.html) | One that's answered on the Mac |
| [waiting-writing](waiting-writing.html) | Writing to the bot that asks |
| [waiting-mac-away](waiting-mac-away.html) | The Mac is away: answers off |
| [waiting-loading](waiting-loading.html) | First load |
| [waiting-failed](waiting-failed.html) | It couldn't be read again |
| [waiting-empty](waiting-empty.html) | Nothing waits |

### Projects, the second tab

| Page | Shows |
|---|---|
| [projects](projects.html) | The projects |
| [projects-quiet](projects-quiet.html) | The quiet projects, opened |
| [projects-new](projects-new.html) | Something new in the factory's chat: the dot on the Bots tab |
| [projects-writing](projects-writing.html) | Writing to the lead from the tab, with the keyboard up |
| [projects-mac-away](projects-mac-away.html) | The reach line over a list: the Mac isn't connected |
| [projects-loading](projects-loading.html) | First load |
| [projects-failed](projects-failed.html) | The list couldn't be read again |

### A project

| Page | Shows |
|---|---|
| [project](project.html) | A project: its chat, then its cards |
| [project-long](project-long.html), [project-end](project-end.html) | A long one with long titles, and a project's end: Backlog and Done cut to five, and About |
| [project-empty](project-empty.html) | No cards, and nothing said yet |
| [project-loading](project-loading.html) | Loading its cards |
| [project-failed](project-failed.html) | Its cards couldn't be read again |
| [project-mac-away](project-mac-away.html) | The Mac isn't connected |
| [project-sent](project-sent.html) | After writing to it from here: who is on it and where the answer comes |
| [project-about](project-about.html) | Its instructions whole, and its bots, a sheet |
| [project-files](project-files.html) | Project-only files, newest first, with author and time |
| [project-files-empty](project-files-empty.html), [project-files-loading](project-files-loading.html), [project-files-failed](project-files-failed.html), [project-files-mac-away](project-files-mac-away.html) | No files, first load, a failed refresh, the Mac away |
| [project-files-many](project-files-many.html), [project-files-many-end](project-files-many-end.html) | Many files in months, top and end |
| [project-files-gone](project-files-gone.html), [project-files-unknown](project-files-unknown.html) | An expired image still has its source; an unknown kind |
| [project-file](project-file.html) | A maintained Markdown file, whole, with source action |
| [project-file-outside](project-file-outside.html) | A marked maintained text, in the Mac's words |
| [project-file-empty](project-file-empty.html), [project-file-long](project-file-long.html) | Empty text; the existing long-text limit and way on |
| [project-file-loading](project-file-loading.html), [project-file-failed](project-file-failed.html), [project-file-mac-away](project-file-mac-away.html) | Reader first load, failed read, kept text with Mac away |
| [project-file-removed](project-file-removed.html), [project-file-unknown](project-file-unknown.html) | Removed maintained text; a type the phone cannot show |
| [project-file-picture](project-file-picture.html), [project-file-picture-outside](project-file-picture-outside.html) | Whole picture, attribution and source; from outside |
| [project-file-picture-gone](project-file-picture-gone.html), [project-file-picture-loading](project-file-picture-loading.html), [project-file-picture-failed](project-file-picture-failed.html), [project-file-picture-mac-away](project-file-picture-mac-away.html) | No pixels kept, whole picture loading, read failure, kept picture with Mac away |
| [project-file-source](project-file-source.html), [project-file-source-chat](project-file-source-chat.html), [project-file-source-gone](project-file-source-gone.html) | Exact source message on a card, in project chat, or no longer there |
| [project-files-writing](project-files-writing.html), [project-files-sent](project-files-sent.html) | Writing from Files and where the answer comes |
| [project-routines](project-routines.html), [project-routines-empty](project-routines-empty.html), [project-routines-loading](project-routines-loading.html), [project-routines-failed](project-routines-failed.html), [project-routines-mac-away](project-routines-mac-away.html) | Project membership, empty, load, failure, reach |
| [project-used](project-used.html), [project-used-empty](project-used-empty.html), [project-used-loading](project-used-loading.html), [project-used-failed](project-used-failed.html), [project-used-mac-away](project-used-mac-away.html) | Project tokens/runs, zero, load, failure, kept numbers |

### A project's chat

| Page | Shows |
|---|---|
| [project-chat](project-chat.html) | The chat |
| [project-lines](project-lines.html) | Every line Pixelbots writes about a card |
| [project-chat-empty](project-chat-empty.html) | A chat with nothing in it |
| [project-mention](project-mention.html) | Naming a bot with @ |
| [project-writing](project-writing.html) | A message with pictures about to be sent |
| [project-pictures](project-pictures.html) | Pictures: a bot's, one from outside, one no longer kept, one loading |

### What any chat may hold

| Page | Shows |
|---|---|
| [chat](chat.html) | The factory's chat: a reply being written, by a bot you named |
| [chat-held](chat-held.html) | The factory's chat: a run you stopped, and a message held while the Mac is away |
| [chat-ask](chat-ask.html) | On a card: an open fold with a step that failed, and an ask's notice |
| [chat-long](chat-long.html) | Scrolled up in a project's chat: Markdown, a table, a long block (drawn with 5 of its 40 lines) and a long message |
| [chat-failed](chat-failed.html) | A failed run, and a message the Mac refused |
| [picture](picture.html) | A picture, whole |
| [picture-outside](picture-outside.html) | A picture made after reading content from outside |
| [chat-previous](chat-previous.html), [chat-previous-landed](chat-previous-landed.html) | Previous message before and after landing: top lane, separate To newest, fold and ask unobscured |
| [factory-chat-previous](factory-chat-previous.html), [card-previous](card-previous.html) | The same control in the factory and on a card |
| [chat-previous-looking](chat-previous-looking.html), [chat-previous-failed](chat-previous-failed.html) | Older-page search and a failed page, with the current message preserved |
| [chat-previous-more](chat-previous-more.html), [chat-previous-none](chat-previous-none.html) | Search bound reached versus known beginning of history |
| [chat-previous-away](chat-previous-away.html) | Mac away; kept messages can still be reached |
| [chat-previous-down](chat-previous-down.html), [chat-previous-newest](chat-previous-newest.html) | Capsule fades on downward scroll; at newest the navigation lanes are absent |
| [chat-previous-writing](chat-previous-writing.html) | Draft/keyboard preserved, with the existing no-readable-chat fallback |
| [chat-markdown-mine](chat-markdown-mine.html), [chat-markdown-mine-end](chat-markdown-mine-end.html) | Your list, code, table and bare address in one full-width bubble, top/end |
| [chat-markdown-bot](chat-markdown-bot.html), [chat-markdown-bot-end](chat-markdown-bot-end.html) | Code on a bullet's line, code in a quote, text after it, image placeholder and footnote |
| [chat-markdown-quote-table](chat-markdown-quote-table.html) | A table in a quote and three visible quote-level rules |
| [chat-markdown-link](chat-markdown-link.html) | System link confirmation, whole destination, Open in Safari and Cancel |

### Asks, as sheets

| Page | Shows |
|---|---|
| [ask-question](ask-question.html) | A bot's question with choices |
| [ask-question-words](ask-question-words.html) | Answering in words, with the warning about content from outside |
| [ask-command](ask-command.html), [ask-command-light](ask-command-light.html) | A command to allow once or deny |
| [ask-command-long](ask-command-long.html) | A long command with a line break in it |
| [ask-command-away](ask-command-away.html) | The Mac is away: answers off |
| [ask-command-refused](ask-command-refused.html) | The Mac refused the answer |
| [ask-command-mac-only](ask-command-mac-only.html) | The Mac takes this answer on the Mac only |
| [ask-answered](ask-answered.html) | Answered elsewhere meanwhile |
| [ask-file](ask-file.html) | A file's change |
| [ask-file-more](ask-file-more.html) | A change that wasn't sent whole: no answers |
| [ask-card](ask-card.html) | A card a bot wants to create |
| [ask-tool](ask-tool.html) | A call of a connection's tool |
| [ask-budget](ask-budget.html) | A budget reached |
| [ask-run-start](ask-run-start.html) | A bot asks another for work |
| [ask-done](ask-done.html) | A finished card: done? |
| [ask-gate](ask-gate.html) | A workflow's gate |
| [ask-mention](ask-mention.html) | A mention |
| [ask-on-mac](ask-on-mac.html) | An ask that's answered on the Mac |
| [ask-unknown](ask-unknown.html) | An ask this version of the app doesn't know |

### A card, opened from its project

| Page | Shows |
|---|---|
| [card](card.html) | A card at work, and what was said on it |
| [card-can-go-on](card-can-go-on.html) | Its run can go on once you say so on the Mac |
| [card-asks](card-asks.html) | Its bot asks you |
| [card-waiting](card-waiting.html) | It waits for another card |
| [card-text-yours](card-text-yours.html) | What a card of yours asks for, and a comment of yours under it |
| [card-text-outside](card-text-outside.html) | A bot wrote it, after content from outside. Nothing said yet |
| [card-text-someone](card-text-someone.html) | It isn't known who wrote it |
| [card-text-long](card-text-long.html) | The end of a long text, and what was said under it |
| [card-finished](card-finished.html) | It's finished and asks whether it's done |
| [card-not-done](card-not-done.html) | Saying what's missing |
| [card-failed](card-failed.html) | Its run failed, with a long title |
| [card-mac-away](card-mac-away.html) | The Mac isn't connected |
| [card-loading](card-loading.html) | Loading what was said |
| [card-gone](card-gone.html) | A card that isn't there any more |

### Bots, the third tab

| Page | Shows |
|---|---|
| [bots](bots.html) | The factory's chat, then the team, each bot with its card |
| [bots-new](bots-new.html) | Something new in the factory's chat |
| [bots-states](bots-states.html) | Nine bots, in every state, and a chat with nothing in it |
| [bots-mac-away](bots-mac-away.html) | The Mac isn't connected |
| [bots-loading](bots-loading.html), [bots-failed](bots-failed.html) | First load, and a list that couldn't be read again |
| [bot](bot.html), [bot-end](bot-end.html) | A bot and what it works on, top and end |
| [bot-empty](bot-empty.html) | A bot without work |
| [bot-writing](bot-writing.html), [bot-sent](bot-sent.html) | Writing to a bot from its page, and after sending |
| [factory-chat](factory-chat.html) | The factory's chat |
| [factory-chat-empty](factory-chat-empty.html) | With nothing in it |
| [factory-chat-loading](factory-chat-loading.html), [factory-chat-failed](factory-chat-failed.html) | First load, and a chat that couldn't be read again |

### Behind the factory's name

| Page | Shows |
|---|---|
| [factories](factories.html) | The menu: Activity, Used, Knowledge, the factories, Settings |
| [activity](activity.html), [activity-end](activity-end.html) | What goes on in the factory, top and end |
| [activity-empty](activity-empty.html) | Nothing going on |
| [used](used.html) | What was used: the limits of the Claude subscription, all well, and the factory's tokens |
| [used-near](used-near.html), [used-reached](used-reached.html) | A limit nearly used, and one reached |
| [used-unread](used-unread.html), [used-old](used-old.html) | The limits can't be read, and older numbers when they can't be read now |
| [used-loading](used-loading.html), [used-mac-away](used-mac-away.html) | Loading, and the last numbers while the Mac is away |
| [routines](routines.html), [routine](routine.html) | The routines, and one |
| [runs](runs.html), [run](run.html), [run-failed](run-failed.html) | The runs, one at work, and one that failed |
| [run-can-go-on](run-can-go-on.html) | A run that can go on once you say so on the Mac |
| [settings](settings.html), [settings-forget](settings-forget.html) | Settings, and forgetting this Mac |

### Knowledge

| Page | Shows |
|---|---|
| [knowledge](knowledge.html), [knowledge-pinned](knowledge-pinned.html) | Shared documents in their groups; pinned only once |
| [knowledge-empty](knowledge-empty.html), [knowledge-loading](knowledge-loading.html), [knowledge-failed](knowledge-failed.html), [knowledge-mac-away](knowledge-mac-away.html) | Empty, load, failed refresh, the Mac away |
| [knowledge-document](knowledge-document.html), [knowledge-document-gone](knowledge-document-gone.html) | Shared Markdown read faithfully; missing document |
