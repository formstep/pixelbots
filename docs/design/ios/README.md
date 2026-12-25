# Mockups of Forge for iPhone

One HTML page for each screen and state of the iPhone app, over one stylesheet. How the app
looks is decided in [apps/ios/DESIGN.md](../../../apps/ios/DESIGN.md), whose names the
stylesheet carries. What each screen does and says is in [docs/spec-ios.md](../../spec-ios.md).

- **The HTML is the source.** No generator stands behind a page: change the page.
- **A page is a drawing in a browser,** not the app. The status bar, the top bar's glass, sheets,
  menus, the keyboard and the lock screen are stand-ins for Apple's own parts, and the symbols are
  masks drawn for these pages, each named after the SF Symbol it stands for. The prompt and the
  tabs under it are the app's own.
- **Every page shows the same made-up factory:** acme, its project shop, six bots, at 10:44.
- **A sheet stands over the screen it came from,** and is as tall as what it holds.
- **Still in the old look, in the new colors, until their milestone:** every page under First run and
  Outside the app; every ask but `ask-done`, whose sheets still stand over the old first tab;
  `project-pictures`, `routines`, `routine`, `runs`, `run`, `run-failed`, `settings` and `settings-forget`.
- **The factory is for one product, the shop, and each project is a feature of it:** csv-export,
  order-search, refunds. The project shop is the main one, for what belongs to no feature.
- **Something waits in another factory too** (notes-app), so acme's name has the grey diamond wherever it
  stands, but on the pages of a new or empty factory and on the ones still in the old look.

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

## The pages, by flow

### First run

| Page | Shows |
|---|---|
| [welcome](welcome.html) | The app without a pairing |
| [welcome-failed](welcome-failed.html) | A code that's used up or wrong |
| [pair-scan](pair-scan.html) | Scanning the code |
| [pair-camera-off](pair-camera-off.html) | The camera isn't allowed |
| [pair-paste](pair-paste.html) | Pasting the code, a sheet |
| [pair-confirm](pair-confirm.html) | The six digits, waiting for the Mac |
| [pair-wrong-mac](pair-wrong-mac.html) | The code came from another Mac |
| [notifications-ask](notifications-ask.html) | The app's own question before iOS's |

### Outside the app, and its lock

| Page | Shows |
|---|---|
| [lock-screen](lock-screen.html) | The two notifications |
| [locked](locked.html) | The app lock |
| [update](update.html) | The app and the Mac's Forge don't fit together |
| [not-let-in](not-let-in.html) | The Mac no longer lets this phone in |
| [not-your-mac](not-your-mac.html) | The Mac that answered isn't the paired one |

### Travis, the first tab

| Page | Shows |
|---|---|
| [travis](travis.html) | Four things wait: the newest open, the rest a row each |
| [travis-one](travis-one.html) | One thing waits, under the conversation |
| [travis-long](travis-long.html), [travis-long-end](travis-long-end.html) | A long command, from its start and at its end, with fourteen more |
| [travis-scrolled](travis-scrolled.html) | Scrolled up from what waits: the mark is back in the bar |
| [travis-writing](travis-writing.html) | Writing to him: what waits is one row |
| [chat](chat.html) | A reply being written, by a bot you named |
| [travis-mac-away](travis-mac-away.html) | The Mac is away: answers off |
| [travis-loading](travis-loading.html) | First load, before the lead's name is known |
| [travis-failed](travis-failed.html) | The chat couldn't be read again |
| [travis-empty](travis-empty.html) | A chat with nothing in it |

### Projects, the second tab

| Page | Shows |
|---|---|
| [projects](projects.html) | The projects |
| [projects-quiet](projects-quiet.html) | The quiet projects, opened |
| [projects-new](projects-new.html) | Travis wrote something new: the dot on his tab |
| [projects-writing](projects-writing.html) | Writing to Travis from the tab, with the keyboard up |
| [projects-mac-away](projects-mac-away.html) | The reach line over a list: the Mac isn't connected |
| [projects-loading](projects-loading.html) | First load |
| [projects-failed](projects-failed.html) | The list couldn't be read again |
| [factories](factories.html) | The factory menu, with Settings |

### A project

| Page | Shows |
|---|---|
| [project](project.html) | A project: its chat, then its cards |
| [project-long](project-long.html), [project-long-end](project-long-end.html) | A long one, top and end: long titles, an empty column, Backlog and Done cut to five |
| [project-empty](project-empty.html) | No cards, and nothing said yet |
| [project-loading](project-loading.html) | Loading its cards |
| [project-failed](project-failed.html) | Its cards couldn't be read again |
| [project-mac-away](project-mac-away.html) | The Mac isn't connected |
| [project-sent](project-sent.html) | After writing to it from here: who is on it and where the answer comes |
| [project-about](project-about.html) | Its instructions whole, and its bots, a sheet |

### A project's chat

| Page | Shows |
|---|---|
| [project-chat](project-chat.html) | The chat |
| [project-lines](project-lines.html) | Every line Forge writes about a card |
| [project-chat-empty](project-chat-empty.html) | A chat with nothing in it |
| [project-mention](project-mention.html) | Naming a bot with @ |
| [project-writing](project-writing.html) | A message with pictures about to be sent |
| [project-pictures](project-pictures.html) | Pictures: a bot's, one from outside, one no longer kept, one loading |

### What any chat may hold

| Page | Shows |
|---|---|
| [chat-held](chat-held.html) | Travis's chat: a run you stopped, and a message held while the Mac is away |
| [chat-ask](chat-ask.html) | On a card: an open fold with a step that failed, and an ask's notice |
| [chat-long](chat-long.html) | Scrolled up in a project's chat: Markdown, a table, a long block (drawn with 5 of its 40 lines) and a long message |
| [chat-failed](chat-failed.html) | A failed run, and a message the Mac refused |
| [picture](picture.html) | A picture, whole |
| [picture-outside](picture-outside.html) | A picture made after reading content from outside |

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
| [card-asks](card-asks.html) | Its bot asks you |
| [card-waiting](card-waiting.html) | It waits for another card |
| [card-finished](card-finished.html) | It's finished and asks whether it's done |
| [card-not-done](card-not-done.html) | Saying what's missing |
| [card-failed](card-failed.html) | Its run failed, with a long title |
| [card-mac-away](card-mac-away.html) | The Mac isn't connected |
| [card-loading](card-loading.html) | Loading what was said |
| [card-gone](card-gone.html) | A card that isn't there any more |

### Factory

| Page | Shows |
|---|---|
| [factory](factory.html), [factory-end](factory-end.html) | The Factory tab, top and end |
| [factory-middle](factory-middle.html) | The middle of the page |
| [factory-bots](factory-bots.html) | Nine bots, in every state |
| [factory-empty](factory-empty.html) | Nothing going on |
| [bot](bot.html), [bot-writing](bot-writing.html) | A bot, and writing to Travis about it |
| [routines](routines.html) | The routines |
| [routine](routine.html) | A routine |
| [runs](runs.html) | The runs |
| [run](run.html) | A run |
| [run-failed](run-failed.html) | A run that failed |
| [settings](settings.html) | Settings |
| [settings-forget](settings-forget.html) | Forgetting this Mac |
