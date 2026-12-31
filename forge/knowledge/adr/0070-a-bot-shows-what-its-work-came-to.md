# 70. A bot shows what its work came to

Date: 2026-12-31 · Status: proposed. Built on `operator/mac-app`; waits for Onur's yes before `main`.

## Context

The person who runs a factory may not read code. What a card's work came to stood in the bot's last message and in
a diff. Onur asked for proof that can be looked at: before and after, screenshots, and what was tried (2026-12-31).
Bots can take screenshots of the product already (`forge browser screenshot`), but the files stayed in the card's copy of
the folder and went with it.

## Decision

1. A run on a card has the tool `show_result`: a sentence, what it tried and whether each worked, a picture of how it
   is now and one of how it was.
2. Forge keeps a copy of the pictures in its database, not a path. A card has one result.
3. It has no permission of its own, since it changes nothing but what you see. Its pictures are files, so the bot must
   be one that reads files without asking. Where the rules say `ask`, the call is refused rather than asked about: an
   ask for a picture would cost more attention than the picture saves.
4. The path is checked by the code that `read_file` uses, and the file must begin as a PNG or a JPEG does, say
   how big it is, have at most 40 million pixels, since a small file can take gigabytes to draw, and hold no secret as
   text.
5. Only you read results, and for now only on the Mac the factory is on.

## Alternatives

- **Pictures in the bot's message.** They'd be spread over chats, with no pair of before and after to compare.
- **Forge takes the pictures itself.** It doesn't know which page changed, nor how to reach the state worth showing.
- **Paths instead of copies.** The card's copy of the folder goes once its work is in, and a file could change after
  you looked.

## Consequences

- What a result says is the bot's word. It isn't a check, and nothing in Forge treats it as one.
- Up to 40 MB of pictures are in the factory's database, and so in each of its backups: at most 320 MB with the seven
  daily ones, and 40 MB more with each one from before an upgrade. When they pass that, the oldest results go.
- A phone and a Mac paired from outside don't have results yet: a picture is bigger than what a phone's answer may
  hold, and what leaves the Mac needs a decision of its own.
