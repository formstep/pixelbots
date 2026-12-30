# Your previous message in a chat: the screens

Drawn by designer for card #161, accepted by Onur on 2026-12-25: `^n` is the way back down, and the footer's `↑ your
last message` becomes `↑ reuse your last message`. Built on 2026-12-26.

**Onur, 2026-12-30 (card #262):** the rule has one hint, always the same: `↓ newer messages pgdn`, while there's more
below. `↑ previous message ^p` went from it, and with it the click that did what `^p` does. The keys stay, and `/help`
names them. The rules under the chats below are drawn as they are since then; the rest is as it was built for #161.

The iPhone's is card #162. To print every state at 60, 80 and 164 columns, in color and with `NO_COLOR`:

```sh
cargo test -p forge --locked --bin forge your_previous_message_as_drawn -- --nocapture --test-threads 1
```

## The screens

**80×24, Travis's chat, at the end of a long answer.** Your question is out of view.

```
   ✹ Travis  projects  files  factory  settings            ◆ 0 waiting   acme
───━━━━━━━━─────────────────────────────────────────────────────────────────────
   │ • #92: the text of the mail, or a yes to the one writer has drafted
   │
   │ What can wait
   │
   │ #94 and #95 only matter once the shop has a second country. I'd leave
   │ them in Backlog and look again in January.
   │
   │ What I looked at
   │
   │ • the plan on each card, and what its bot has read
   │ • the runs of the last week, and what they cost
   │ • the mail that asks for the old address
   │ • the shops that would see a change
   │ • the calendar: nobody is away before the 2nd
   │
   │ If you say so I move #88 to Ready now, and #89 follows by itself. #91
   │ needs your answer first: I don't want developer to guess at the address.
     · 14 reads
────────────────────────────────────────────────────────────────────────────────
   Ask Travis for something · @ another bot · / commands · ! shell
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens                        ● Forge is on · no bot working
```

**80×24, after `^p`, with a draft begun.** The draft and its cursor stay as they were.

```
   ✹ Travis  projects  files  factory  settings            ◆ 0 waiting   acme
───━━━━━━━━─────────────────────────────────────────────────────────────────────
   ▌ you 09:12
   ▌ Which of the open cards can start today, and what does each need from
   ▌ me? Leave out what can wait until January.

   ✹ Travis 09:12
   │ Four can start today, and two should wait.
   │
   │ Ready to go
   │
   │ #88 is the smallest: the total on the invoice is rounded twice. The plan
   │ is on the card, and developer has read the code it touches.
   │
   │ #89 prints the same invoice as a PDF. It waits for #88, since both
   │ change how a line is laid out.
   │
   │ #91 gives the export an address of its own. The work is small, but
   │ whoever has the old address saved gets nothing there, so it's a choice
   │ and not a fix.
────────────────────────────────────────────────────── ↓ newer messages pgdn ───
   And could #91 wait until
────────────────────────────────────────────────────────────────────────────────
   ⏎ send   esc screens   @ ask a bot          ● Forge is on · no bot working
```

**60×20, after `^p`.**

```
   ✹ Travis projects files factory settings   ◆ 0 waiting
───━━━━━━━━─────────────────────────────────────────────────
   ▌ you 09:12
   ▌ Which of the open cards can start today, and what
   ▌ does each need from me? Leave out what can wait
   ▌ until January.

   ✹ Travis 09:12
   │ Four can start today, and two should wait.
   │
   │ Ready to go
   │
   │ #88 is the smallest: the total on the invoice is
   │ rounded twice. The plan is on the card, and
   │ developer has read the code it touches.
   │
────────────────────────────────── ↓ newer messages pgdn ───
   Ask Travis for something · @ another bot · / commands
────────────────────────────────────────────────────────────
   ⏎ send   esc screens    ● Forge is on · no bot working
```

**164×44, a project's chat, after `^p`.**

```
   ✹ Travis  projects  files  factory  settings                                                                                                ◆ 0 waiting   acme
─────────────━━━━━━━━───────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────

   shop · chat

   ▌ you 09:12
   ▌ Which of the open cards can start today, and what does each need from me? Leave out what can wait
   ▌ until January.

   ✹ Travis 09:12
   │ Four can start today, and two should wait.
   │
   │ Ready to go
   │
   │ #88 is the smallest: the total on the invoice is rounded twice. The plan is on the card, and
   │ developer has read the code it touches.
   │
   │ #89 prints the same invoice as a PDF. It waits for #88, since both change how a line is laid out.
   │
   │ #91 gives the export an address of its own. The work is small, but whoever has the old address saved
   │ gets nothing there, so it's a choice and not a fix.
   │
   │ #92 needs a day, and it blocks nothing.
   │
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
   │ #94 and #95 only matter once the shop has a second country. I'd leave them in Backlog and look again
   │ in January.

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────── ↓ newer messages pgdn ───

   Ask Travis for something · @ another bot · / commands

────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────────
   ⏎ send   pgup/pgdn read   esc back   ^c stop run   ↑ reuse your last message   ⇧tab hide                                         ● Forge is on · 1 bot working
```

**The rule in its other states, at 80.**

```
nothing of yours above:
────────────────────────────────────────────────────── ↓ newer messages pgdn ───
with words at the left:
── developer works on ──────────────────────────────── ↓ newer messages pgdn ───
with longer words there:
── ✢ developer is on it · its answer is on #83 ─────── ↓ newer messages pgdn ───
```

## Rules

**Where it goes**
- **`^p`:** your nearest message that starts above the top row. Its `you` row then stands at the top, and the next press goes to the one before.
- **`^n`:** your next message below the top row, or the newest message when there's no more of yours.
- **What counts:** only messages you wrote. Forge's lines, bots' messages and `!` commands don't.
- **On a card:** its text counts if you wrote it as it now stands. When that text is the only thing above, `^p` goes there once any older messages are loaded.
- **Where the keys work:** while you write, and over an open ask while a message shows. They answer nothing and change no draft. They do nothing where no chat shows, while the chat or the card loads, or while a dialog or the install or first-launch form is open.

**What the rule says**
- **`↓ newer messages pgdn`,** while there's more below, whether or not you've written something. A click on it goes to the newest message, as `end` does while the prompt is empty.
- **Style:** the arrow and words are in the accent and the key is muted. With `NO_COLOR` the arrow and words carry it alone.
- **Hidden prompt:** it stands on the footer's rule.

**Older pages**
- It loads up to 5 pages (1,000 messages) a press, and you stay where you are until it finds one. Another `^p` meanwhile does nothing. Scrolling, `end`, `^n` or leaving the chat ends the search.
- The footer says how it goes, in the keys' place. All but the first go at your next key:

| State | Words |
|---|---|
| looking | `looking for your previous message…` |
| none at all | `no earlier message of yours here` |
| none in 5 pages | `none of yours in the last 1200 · ^p looks on` (the real count) |
| the same, with one of yours loaded below | `none of yours in 1100 older ones · ^p looks on` (those before it) |
| a page failed | `^p tries again · older messages didn't load: can't reach forged` |

## Texts to change with it

- **docs/spec.md §17.3, a row in the key table:** `| your previous / next message in a chat | ^p / ^n | | |`
- **`/help`, a new line after the one on projects:** `^p goes to your previous message in a chat, ^n to the next one and then to the newest · pgup and pgdn scroll, and end goes to the newest message while the prompt is empty`
- **docs/design/README.md line 89:** `^p` becomes `p` for pause all, as the spec and the code have it.

## Left out, and what isn't checked

- **A pill over the text, as in the Claude app:** it would cover words.
- **Other keys:** `^↑` is macOS's Mission Control, and I don't trust macOS Terminal to send `⌥↑` or `⇧↑` as keys of their own.
- **Tried in a pseudo-terminal only:** the operator pressed `^p` three times and `^n` once in the build of `3535ca41` at 80×24, with `scripts/drive_tui.py`. They went where they should, and a draft stayed as it was. macOS Terminal itself and tmux are not tried; developer expects both to pass the keys on. Zellij takes both for itself, so there you scroll.
- **iPhone:** Onur approved card #162's labeled Previous message capsule on 29 December 2026, with #168's Markdown drawings, after reviewing the corrected preview of `b86b18fa`. It owns a clear top lane, has no step down, and keeps To newest at the foot. The earlier arrow-only note was a verbal plan. A jump goes at once, without an animation, since our tests on the Mac can't show that an animated one lands on the message. Native implementation, tests and accessibility review remain open.

I took the real screens' layout from the test that prints them and counted the widths with a script. The long answers in the sketches are made up.
