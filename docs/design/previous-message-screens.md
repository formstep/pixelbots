# Your previous message in a chat: the screens

Drawn by designer for card #161, accepted by Onur on 2026-12-25 with three choices: at the newest message the
words show only when none of your messages starts on screen; `^n` is the way back down; the footer's `↑ your last
message` becomes `↑ reuse your last message`. Not built yet. The iPhone's is card #162.

## The screens

**80×24, Travis's chat, at the end of a long answer.** Your question is out of view.

```
   forge   ✹ Travis  projects  board  files  factory  settings    ◆ 0 waiting
───────────━━━━━━━━─────────────────────────────────────────────────────────────
   │ needs a day, and it blocks nothing.
   │ #91 has no bot. developer fits: it wrote the export that #91 changes.
   │
   │ What each needs from you
   │
   │ • #88: a yes to its plan, which is on the card
   │ • #89: nothing; it starts when #88 is done
   │ • #91: who does it, and whether the old address keeps working
   │ • #92: the text of the mail, or a yes to the one writer has drafted
   │
   │ What can wait
   │
   │ #94 and #95 only matter once the shop has a second country. I'd leave
   │ them in Backlog and look again in January.
   │
   │ If you say so I move #88 to Ready now, and #89 follows by itself. #91
   │ needs your answer first: I don't want developer to guess at the address.
     · 14 reads
────────────────────────────── ↑ previous message ^p ───────────────────────────
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens   ↑ reuse your last message             ● Forge is on
```

**80×24, after `^p`, with a draft begun.** The draft and its cursor stay as they were.

```
   forge   ✹ Travis  projects  board  files  factory  settings    ◆ 0 waiting
───────────━━━━━━━━─────────────────────────────────────────────────────────────
   ▌ you 09:12
   ▌ Which of the open cards can start today, and what does each need from
   ▌ me? Leave out what can wait until January.

   ✹ Travis 09:12
   │ Four can start today, and two should wait.
   │
   │ Ready to go
   │
   │ #88 is the smallest: the total on the invoice is rounded twice. The
   │ plan is on the card, and developer has read the code it touches.
   │
   │ #89 prints the same invoice as a PDF. It waits for #88, since both
   │ change how a line is laid out.
   │
   │ #91 gives the export an address of its own. The work is small, but
   │ whoever has the old address saved gets nothing there, so it's a choice
   │ and not a fix.
────────────────────────────── ↑ previous message ^p ─ ↓ newer messages pgdn ───
   And could #91 wait until
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens   @ ask a bot   alt+⏎ new line          ● Forge is on
```

**60×20, after `^p`.**

```
   ✹ Travis projects board files factory settings     ◆ 0
───━━━━━━━━─────────────────────────────────────────────────
   ▌ you 09:12
   ▌ Which of the open cards can start today, and what
   ▌ does each need from me? Leave out what can wait until
   ▌ January.

   ✹ Travis 09:12
   │ Four can start today, and two should wait.
   │
   │ Ready to go
   │
   │ #88 is the smallest: the total on the invoice is
   │ rounded twice. The plan is on the card, and developer
   │ has read the code it touches.
   │
────────── ↑ previous message ^p ── ↓ newer messages end ───
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────
   ⏎ send   esc screens                     ● Forge is on
```

**164×44, a project's chat, after `^p`.**

```
   forge   ✹ Travis  projects  board  files  factory  settings                                                                                 ◆ 0 waiting   acme
─────────────────────━━━━━━━━───────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   shop                                           ▌ you 11:20
                                                  ▌ Why did the export take 40 seconds yesterday, and is it the same thing as the one in March?
   backlog 2
   #64 Rotate JWT signing keys                    ✹ Travis 11:20
   you                                            │ It's not the same thing. In March the query was slow; yesterday the query took 0.2 s and the
   #65 Audit session cookies                      │ writing took the rest.
   unassigned                                     │
                                                  │ What happened
   ready 1                                        │
   #63 Document the CSV columns                   │ 1. A shop with 212,000 orders asked for all of them at 09:41
    ✢  developer · waits for #61                  │ 2. The endpoint read every row into memory before it wrote the first one
                                                  │ 3. The proxy gave up at 30 s and tried again, so two of them ran at once
   in progress 1                                  │
   #61 Export endpoint GET /orders.csv            │ How I know
    ✢  developer · ● working                      │
                                                  │ The log has two requests with the same address, 30 s apart, and memory rose by 1.1 GB with each.
   review 0                                       │ developer ran the same export here with a copy of the data: 38 s, and 1.1 GB.
                                                  │
   done 1                                         │ What it was in March
   #58 Paginate GET /orders                       │
    ✢  developer                                  │ An index was missing on the orders' date. #58 added it, and it's still there and still used: the
                                                  │ plan of yesterday's query shows it. So nothing that was mended has come undone.
                                                  │
                                                  │ What to do
                                                  │
                                                  │ #61 is at work on it already: it streams the rows, so the first one is out after a few
                                                  │ milliseconds and memory stays flat. Until it's in, a shop that large gets its file on the second
                                                  │ try or not at all. There are three such shops, and none has asked since.
                                                  │
                                                  │ The proxy's second try is a mistake of its own. It should never repeat a request that writes
                                                  │ a file, whatever the export does. That's not on a card yet.
                                                  │
                                                  │ Which shops
                                                  │

────────────────────────────────────────────────────────────────────────────────────────────────────────────────── ↑ previous message ^p ── ↓ newer messages end ───

   Ask Travis for something · @ another bot · / commands

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc its cards   ^c stop run   ↑ reuse your last message   ⇧tab hide                                                     ● Forge is on · 1 bot working
```

**The rule in its other states, at 80.**

```
nothing of yours above:
─────────────────────────────────────────────────────── ↓ newer messages end ───
with words at the left that leave room:
── starts ✢ developer ──────── ↑ previous message ^p ── ↓ newer messages end ───
with longer words there:
── ✹ Travis is on it · its answer is on #61 ─────────── ↓ newer messages end ───
```

## Rules

**Where it goes**
- **`^p`:** your nearest message that starts above the top row. Its `you` row then stands at the top, and the next press goes to the one before.
- **`^n`:** your next message below the top row, or the newest message when there's no more of yours.
- **What counts:** only messages you wrote. Forge's lines, bots' messages and `!` commands don't.
- **On a card:** its text counts if you wrote it as it now stands. When that text is the only thing above, the rule says nothing, because `… what it asks for is above · home` already does. `^p` still goes there, once any older messages are loaded.
- **Where the keys work:** while you write, over an open ask, and from a project's list beside its chat. They answer nothing and change no draft. They do nothing where no chat shows, or while a dialog or the install or first-launch form is open.

**When it's said**
- One of yours is above, or older pages exist and none of yours is loaded above. You must also be scrolled up, or have none of yours starting on screen.
- It isn't said while you select text.

**How it looks**
- **Style:** the arrow and words are in the accent and the key is muted, as in `↓ newer messages`. With `NO_COLOR` the arrows and words carry it alone.
- **Place:** a fixed slot of 23 cells that starts 50 cells left of the chat's right edge. It stays there when `↓ newer messages` is gone. Otherwise a second click in the same spot would throw you to the newest message.
- **Small windows:** it's shown whole or not at all. It goes when the chat is under 50 columns wide, which beside a project's list means a terminal of 64 to 72. It also goes when the words at the left need the room. The keys still work.
- **Hidden prompt:** it stands on the footer's rule, as `↓ newer messages` does.

**Older pages**
- It loads up to 5 pages (1,000 messages) a press, and you stay where you are until it finds one. Another `^p` meanwhile does nothing. Scrolling, `end`, `^n` or leaving the chat ends the search.
- The footer says how it goes, in the keys' place. The last three lines go at your next key:

| State | Words |
|---|---|
| looking | `looking for your previous message…` |
| none at all | `no earlier message of yours here` |
| none in 5 pages | `none of yours in the last 1200 · ^p looks on` (the real count) |
| a page failed | `^p tries again · older messages didn't load: can't reach forged` |

## Texts to change with it

- **docs/spec.md §17.3, a row in the key table:** `| your previous / next message in a chat | ^p / ^n | | |`
- **docs/spec.md §17.3, "The mouse", after "which brings it in":** `; ↑ previous message on the prompt's rule, which goes to your message before what's on screen`
- **DESIGN.md, "What the prompt's rule says".** Replace "In the chat, `↓ newer messages` stands on the same rule." with: "In the chat, `↓ newer messages` stands on the same rule, and left of it `↑ previous message`, which goes to your own message before what's on screen. It has a place of its own, so neither moves when the other goes. It's there whole or not at all, and at the newest message only while none of yours starts on screen."
- **`/help`, a new line after the one on projects:** `^p goes to your previous message in a chat, ^n to the next one and then to the newest`
- **docs/design/README.md line 89:** `^p` becomes `p` for pause all, as the spec and the code have it.

## Left out, and what isn't checked

- **A pill over the text, as in the Claude app:** it would cover words, and the rule is there already.
- **Other keys:** `^↑` is macOS's Mission Control, and I don't trust macOS Terminal to send `⌥↑` or `⇧↑` as keys of their own.
- **Not tried in a real terminal:** `^p` and `^n` are free in Forge's code, and developer expects macOS Terminal and tmux to pass them on. Zellij takes both for itself, so there you'd click.
- **iPhone:** ios-designer agrees on what counts and when it shows. Its plan is an arrow button without words, which VoiceOver reads as "To your previous message", and no step down.

I took the real screens' layout from the test that prints them and counted the widths with a script. The long answers in the sketches are made up. developer has the rules as a note for when you say yes.
