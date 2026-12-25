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
- **Still in the old look, in the new colors, until their milestone:** every page under First run,
  Outside the app, and Waiting and asks; under A chat all but `chat`; `project-writing`,
  `project-pictures`, `bot`,
  `routines`, `routine`, `runs`, `run`, `run-failed`, `settings` and `settings-forget`.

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

### Projects

| Page | Shows |
|---|---|
| [projects](projects.html) | The Projects tab |
| [projects-quiet](projects-quiet.html) | The quiet projects, opened |
| [projects-writing](projects-writing.html) | Writing to Travis from the tab, with the keyboard up |
| [projects-mac-away](projects-mac-away.html) | The reach line over a list: the Mac isn't connected |
| [projects-loading](projects-loading.html) | First load |
| [projects-empty](projects-empty.html) | A factory without bots |
| [projects-failed](projects-failed.html) | The list couldn't be read again |
| [factories](factories.html) | The factory menu, with Settings |

### A project

| Page | Shows |
|---|---|
| [project](project.html) | A project's chat |
| [project-lines](project-lines.html) | Every line Forge writes about a card |
| [project-empty](project-empty.html) | A chat with nothing in it |
| [project-about](project-about.html) | What it's about, and its bots, a sheet |
| [project-mention](project-mention.html) | Naming a bot with @ |
| [project-writing](project-writing.html) | A message with pictures about to be sent |
| [project-pictures](project-pictures.html) | Pictures: a bot's, one from outside, one no longer kept, one loading |

### A chat

| Page | Shows |
|---|---|
| [chat](chat.html), [chat-light](chat-light.html) | A bot's chat with a reply being written |
| [chat-held](chat-held.html) | A stopped run, and a message held while the Mac is away |
| [chat-empty](chat-empty.html) | A chat with nothing in it |
| [chat-ask](chat-ask.html) | An ask's notice where it arose, and an open fold |
| [chat-long](chat-long.html) | Markdown, a table, a long block and a long message |
| [chat-failed](chat-failed.html) | A failed run, and a message the Mac refused |
| [picture](picture.html) | A picture, whole |
| [picture-outside](picture-outside.html) | A picture made after reading content from outside |

### Waiting and asks

| Page | Shows |
|---|---|
| [waiting](waiting.html) | Everything that waits |
| [waiting-empty](waiting-empty.html) | Nothing waits |
| [waiting-mac-away](waiting-mac-away.html) | Waiting while the Mac is away |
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

### Board

| Page | Shows |
|---|---|
| [board](board.html) | The board |
| [board-empty](board-empty.html) | No cards |
| [board-long](board-long.html) | The end of a long board: a long title, an empty column, Done cut to its newest |
| [board-all](board-all.html) | Every project's cards on one board |
| [board-sent](board-sent.html) | After sending from a tab: who is on it and where the answer comes |
| [boards](boards.html) | The menu of projects |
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
| [bot](bot.html) | A bot |
| [routines](routines.html) | The routines |
| [routine](routine.html) | A routine |
| [runs](runs.html) | The runs |
| [run](run.html) | A run |
| [run-failed](run-failed.html) | A run that failed |
| [settings](settings.html) | Settings |
| [settings-forget](settings-forget.html) | Forgetting this Mac |
