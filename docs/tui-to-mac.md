# What the terminal does, and where that is now

For card #255, step 1. Nothing is deleted by this table: what's nowhere is Onur's to let go, one row at a time.

Read from the code on 2026-12-31: the terminal's in `crates/forge/src/tui.rs` and `tui/`, the Mac app's in
`apps/ios/Packages/ForgeKit/Sources` (`ForgeUI/Desk`, `ForgeUI`, `ForgeText`), the commands' in
`crates/forge/src/cmd`. Neither the app nor the terminal was run for it. It's about a Pixelbots on this Mac.
Keys that only move the cursor or scroll are left out.

**Where** is one of:

- **App**: the Mac app has it; its page or control, and the file.
- **Part**: the app has some of it; what's missing is said.
- **Command**: only a `forge` command has it.
- **Nowhere**: neither has it.
- **Goes**: it's about the terminal itself and means nothing without one.

## Everywhere

| In the terminal | What it does | Where | What it is now |
|---|---|---|---|
| Places at the left, `⏎` in, `esc` out | Waiting, the factory, projects, bots | App | The sidebar (`DeskSidebar`), `⌘[` back |
| `←`/`→` | The views of a place | App | The switch in a page's head (`DeskProject`, `DeskBot`); the factory's views are rows of the sidebar |
| The count of what waits | How much waits on you | App | "Waiting for you" in the sidebar, and the Dock icon's badge |
| `^o`, `/asks`, `/waiting` | Go to what waits | App | Sidebar, `/waiting` |
| `^c` on a run | Stops it | App | "Stop" under it in its chat (`LiveLine`), "Stop…" on its page (`RunActions`) |
| `^c` on an `@all` | Stops every bot that still reads | App | Write `stop`, or "Stop" on each |
| `^c` while a card's work comes in | Takes your yes back | Part | "Take back your yes", only on a card's own page in a wide window; see Card. Also `pixelbots card take-back` |
| `^p` | Your previous message | App | "Previous message" over a chat (`PreviousLane`) |
| `^n` | Your next message, then the newest | Nowhere | Only the button to the newest (`NewestButton`) |
| `end` | The newest message | App | `NewestButton` |
| `tab` | Write from any page | Part | Chats, cards, bots, Activity and Used have the prompt; see "Asking about what's lit" |
| `⇧tab` | Hide or show the prompt | Nowhere | |
| Click, wheel | Go to things, scroll | App | |
| Drag over text | Copies it | App | Text can be selected; messages and code have Copy |
| `/mouse` | Gives the terminal its mouse back | Goes | |
| `/help` | How to move and ask, in 13 paragraphs | Nowhere | `/` lists each command with a sentence; the rest is in docs/guide |
| `^q`, `/quit` | Leaves; bots go on | App | `⌘Q`; `forged` goes on |
| Footer: Pixelbots is off or away | Says so, starts it again | App | "Start Pixelbots" (`DeskAsleep`), and a line on each page (`ReachLine`) |
| `/doctor` | Checks the service and this Mac | App | `/about` (`DeskAbout`); `pixelbots doctor` |

## Writing

| In the terminal | What it does | Where | What it is now |
|---|---|---|---|
| `⏎` | Sends | App | The prompt (`Dock`, `Over`) |
| The preview over the prompt | Says whom it starts, or that it's a note | App | A line over the prompt (`Starts`); it takes no second `⏎` |
| `⌥⏎`, `⇧⏎`, `\` `⏎` | A new line | App | `⌥⏎`, `⇧⏎` |
| `^u` | Clears the prompt | App | `⌘A`, delete |
| `↑` in an empty prompt | Brings your last messages back, to change and send again | Nowhere | A message can be copied |
| `/` and its list | Commands, with their words completed | App | `DeskOffers`, `Commands` |
| `@` and its list | Bots, and `@all` and `@you` | Part | The list has only bots, by id; `@all` works if you type it |
| `#` and its list | Projects and cards, by name or number | Nowhere | |
| `#62` `⏎`, or a project's name | Goes there | Nowhere | A number in a message is a link; a board's cards don't show theirs. `pixelbots card show 62` prints one |
| `! command` | Runs it in your shell, and may show bots what it printed | Nowhere | Shell output that's in a chat already isn't shown either (`ChatWords`). Over a prompt that begins with `!`, `Starts` says "Slash commands and ! work on your Mac", which stops being true when the terminal's screens go |
| `/share` | Shows bots the newest hidden output | Nowhere | |
| "developer reads it when its run ends", under a message you sent on a card | Says it hasn't been read yet | Part | Pixelbots’ note stands under your message while a run goes on (`ChatStore.notes`), but isn't kept once the app is closed |

## Waiting

| In the terminal | What it does | Where | What it is now |
|---|---|---|---|
| `1`, `y` | Allow once, or yes | App | The first button (`DeskAnswers`) |
| `2`, `3`, `4` | Allow for this run, on this Mac, for the team | App | The menu beside it, each with the rule it writes |
| `n`, with words | No, and why | App | The second button and the field |
| `e` on a command | Runs yours instead | App | "Edit command" |
| `e` on a skill, brief, term or decision | Changes the text first | App | A sheet (`DeskProposal`) |
| Digits, or your own words | Answers a question | App | `DeskChoice` and the field |
| "Done?", yes, or what's missing | Takes a card in, or sends it back | App | With the files it changed and what its bot shows (`DeskAskedResult`) |
| Under "done?": the branch, and `cd "$(pixelbots card folder 80)"` | Where to try the work before you say yes | Command | `pixelbots card folder 80`; the app doesn't name it |
| `⏎` | Opens the card or chat it came from | App | The link on the ask (`AskView`), "Open card" |
| `o`, `⏎` on a mention | The message itself | App | The ask has its text and opens its chat |
| `r`, `d` on an interrupted run; `/resume`, `/discard` | Go on, or give it up after a warning | App | "Go on", "Give it up…" (`DeskLeftRun`); `pixelbots run resume`, `discard` |
| `^c` on a run that doesn't start | Stops it | App | "Stop…" |
| `y` on "your limit has reset" | Lets every stopped run go on at once | Nowhere | "Go on" on each; or Settings, "Go on after a usage limit", which does it by itself |

## Project

| In the terminal | What it does | Where | What it is now |
|---|---|---|---|
| `+ new project`, `/new-project` | The lead proposes one | App | `+` in the sidebar, `/new-project`; `pixelbots project new` |
| `/projects` | Goes to the projects | App | Sidebar |
| Chat | Reads and writes | App | `ChatScreen` |
| Board, `⏎` on a card | Opens it | App | Beside the board (`DeskCardBeside`), or as a page |
| Files | Lists and reads them, with older versions | App | `DeskFiles`; `pixelbots file list`, `show` |
| `⏎` on a file | Opens a copy in your text editor | Command | `pixelbots file show` prints it |
| Asking about what's lit: the prompt under a board, a file, a document or what waits | Your message goes with what you were on (`from projects · #61`) | Nowhere | Those pages have no prompt (`DeskBoard`, `DeskReading`, `DeskSettings`). A card beside its board has its own |
| About: what it's about, folder, whether it's the main one, bots | Every run is told the first | Command | `pixelbots project list`. The phone's screen has a sheet for it (`AboutSheet`), which the Mac's doesn't use |
| About: "the folder isn't linked here" and how to | Why its bots have no files | Command | `pixelbots project list`, `pixelbots folder link` |
| About: its routines | What starts by itself there, and when next | App | Settings, "Without being asked", for all projects in one list; each says its project on its page |
| About: tokens used today and this week | What the project costs | Nowhere | Used has the factory's only |

## Card

| In the terminal | What it does | Where | What it is now |
|---|---|---|---|
| Title, text, who wrote it, `! tainted` | What it asks for | App | `CardHead`, `CardText` |
| Column, bot, waits for, then starts | How it stands | App | At the side (`CardFacts`), or in its head |
| `space` | Pauses its workflow, or lets it go on | Part | "Pause", "Go on", "Try again": only on its own page, and only where that's 760 points wide or more. Not beside the board. `pixelbots workflow pause`, `resume` |
| `y` after a limit | Lets its run go on | App | "Go on" in its chat |
| `/workflow <card> <workflow>` | Which steps it goes through | Part | "Goes through", in the same place only; `pixelbots card edit --workflow` |
| `^c`, `/cancel` | Stops its run | App | "Stop"; `pixelbots run cancel` |
| `v`, `/details`: each step, in place | What bots did, under their messages | App | On the run's page: "Last run" on a card, "See what it did", or Activity, "Every run". Left out of chats on purpose |
| `v`: the card's history | Who made, moved and changed it, and what it said before | Command | `pixelbots card show` |
| Labels, due day | | Command | `pixelbots card show` |
| Priority | | Part | "urgent" or "high" beside a card on its bot's Work page (`BotScreen`), not on the card; `pixelbots card show` |
| Where its work is: branch, files changed so far, commit it came in as | | Command | `pixelbots card show`, `folder`. "Done?" lists the files |
| Why it can't start: which folder is on no branch | | Command | `pixelbots card show`. The app says only "can't start" |
| What a bot wrote as a project's file, by name, in the fold under its message | A click opens it | Part | The project's Files |

## Bot

| In the terminal | What it does | Where | What it is now |
|---|---|---|---|
| `/new-bot` | The lead proposes one | App | Sidebar, `/new-bot` |
| Work: what it's on, `⏎` opens the card | | App | `BotScreen`; without the newest command it ran, which is on the run's page |
| Memory, `/memory` | What it remembers, and what went | App | `DeskMemory`; `pixelbots memory` |
| `⏎` on a memory | Opens the card it was learned on | Nowhere | The card's number and title are there as words, and no link |

## Factory

| In the terminal | What it does | Where | What it is now |
|---|---|---|---|
| Chat, `/chat` | Talk with the lead | App | Sidebar |
| Activity, `/factory`: now, done lately | | App | `DeskActivity` |
| Activity: "needs a look" | Failed runs, routines that switched themselves off, services that failed or need connecting | Part | Activity has the failed runs and a spent budget. The other two are said in Settings alone, and nothing points there |
| Activity: "next" | What starts next | Part | When each starts is in Settings and on its page, not in order of time |
| `p`, `/routines pause-all`, `resume-all` | Pauses every routine | App | Settings, "Let bots start by themselves"; `/pause`, `/resume` |
| `space` on a routine | On or off | App | Its switch in Settings, and on its page |
| `r` on a routine | Runs it now | App | "Run it now" (`RoutineScreen`) |
| Runs, `/runs` | Every run and its steps | App | Activity, "Every run" (`RunsScreen`, `RunScreen`); `pixelbots runs` |
| Log, `/log`, `f` | Every event, to search | Nowhere | Let go already. `pixelbots watch` prints events as they come, not those that were |
| Used | Your limits, the week, what went wrong | App | `UsedScreen` |
| Connections | Whether each service works | App | Settings, "Services and keys" (`DeskAccess`) |
| Knowledge, `/knowledge` | Reads documents | App | `DeskKnowledge`, with a search the terminal lacks |
| `space` on a document | Pins it | App | The pin in its head |
| `t` in Knowledge | Lists by folder | Nowhere | The path shows when the pointer rests on the head |
| `⏎` on a document | Opens it in your text editor | Nowhere | It's a file in the factory's folder |
| `/git`, `/git restore 7` | Snapshots, and bringing one back | App | `/put-back` (`DeskPutBack`); `pixelbots git` |
| `/install`, `v` files in full, `p` less permission | Adds a template's bots | App | `/install` (`DeskTemplate`) |
| The first factory | Its form | App | `DeskFirst`; `pixelbots factory init` |
| `pixelbots --factory` | Which factory | App | The menu on the factory's name |

## Settings

| In the terminal | What it does | Where | What it is now |
|---|---|---|---|
| Colors, mouse, prompt shown | The terminal's look | Goes | The app follows macOS |
| Bots at once | | App | "Working at once" |
| Go on after a limit | | App | "Go on after a usage limit" |
| Provider and model | | App | "Model" (`DeskModel`) |
| Secrets, `/secrets`: `s` set, `d` delete | | App | "Set…", "Change…" and in it Delete; `pixelbots secret` |
| Server, `/connect`: connect, disconnect | | App | "Connect…", "Disconnect…"; `pixelbots mcp` |
| Server: connect again over the old key | | App | "Disconnect…", then "Connect…"; `pixelbots mcp connect` does it in one step |

## docs/design

Only its README and the key tables and headings of the newer screen documents were read for this, not each
drawing. The rows above come from the code. The README's Git screen (your changes, bots' branches, pull requests
and the diff of what's picked) isn't among them: the terminal has only `/git`, for snapshots.

## What opens the terminal's screens today

`forge` without a command, and `pixelbots dogfood`. Both need something else to do before the screens go (step 2).
The guide (docs/guide) names the TUI in README, asks, board-and-routines, connections, installing and trouble.

## Onur's answer, 2026-12-31

The table above is designer's inventory, copied unchanged from project file `tui-to-mac.md`, version 5.
It records the code as it stood before removal, not today's entry points.

Onur: "I really want to get rid of the TUI", once everything it does is in the Mac app.
Onur's yes to the eight leftovers: "Small eight leftovers can go together".

Nothing replaces these eight: `!` and `/share`; opening a document in an editor with `⏎`;
one `y` for all runs stopped by a limit; opening a memory's source card with `⏎`; `^n`;
Knowledge by folder with `t`; `/help`; hiding the prompt with `⇧tab`. The event log was let go already.

Keep these before the removal enters main:

- **#296:** `#` finds a card, Up recalls your messages, and a file or document you're reading goes
  with your question. Not reading context for the board or Waiting. Remove the app's line about
  slash commands and `!` working on the Mac.
- **#297:** a project's About page, including its use today and this week.
- **#298:** all card actions beside the board and in narrow windows; failed services and routines
  that switched themselves off in Waiting; link a missing project folder from the app.

The removal may be built on its branch now, but goes into main only after all three cards are in.
`forge` keeps its commands; without a command it explains how to open the Mac app and lists them.

### Integration update

The operator confirmed on card #255 that #296, #297 and #298 are settled in `dogfood-run`.
#297 and #298 were dropped for the simpler Mac app (#327): their earlier About, board-action
and Waiting proposals are not work to recreate. #296's card references and recall remain;
Talk about a loaded kept file now carries it into the sole Chat prompt. Documents have no
prompt attachment. The chosen navigation and question controls are in `docs/spec-mac.md` §4–6.
The historical inventory above is unchanged.
