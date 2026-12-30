# 64. A bot you tag reads the chat's recent messages, in the project or not

Date: 2026-12-30 · Status: accepted (Onur, 2026-12-30, card #236). Changes one sentence of the spec's §6.2, which
said that a bot asked in a chat it isn't in reads only the message that asked it.

## Context

Onur tagged `@developer` in the chat of the project `forge` and asked what it sees there. It saw its own question
and nothing else (runs 970 and 971): the project lists no bots, so developer wasn't in it.

The rule kept a project's chat to the bots you put in it. But whoever tags a bot in a chat means the conversation
that stands there. The bot had to say that it sees nothing, and what was said had to be told to it again.

## Decision

1. A bot that a message of yours names with its `@` in a project's chat starts from the newest 30 messages there,
   exactly as one of the project's bots does. The message that asked it is always among them, Forge's notices don't
   count, and what's hidden from bots stays hidden.
2. It's for that run. The bot doesn't join the project: `@all` doesn't ask it, and its next run there reads the
   chat only if you tag it again.
3. Only your own mention does this. These read what they read before:
   - another bot's request you approved: the request, unless the bot is in the chat;
   - another bot's question (`ask_bot`), a routine and a workflow's step: nothing of the chat.
4. What it reads taints the run by the rules for a bot that's in the chat (spec §16.1).

## Reason

You read the chat and choose the bot, so your tag is your word that it may read along. A bot's words aren't, even
when you approve its request: you're shown what it asks for, and not that the whole chat would go with it.

## Consequences

- What's said in a project's chat can reach any bot of the factory, by your tag. To keep something from a bot,
  don't tag it there.
- A tag can taint a run that was clean before: shared shell output among the 30 messages is enough. The run then
  asks before it sends anything outside, as any tainted run does.
- Being in a project still means something: `@all` asks its bots, and they read the chat whoever asks them.
