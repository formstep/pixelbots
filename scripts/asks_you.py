#!/usr/bin/env python3
"""A scripted bot that asks you two questions, to try `ask_you` without Claude Code.

The fake `claude` asks it for every turn (FORGE_FAKE_MODEL=<socket>). Whatever you write to a
bot, it asks a question with two choices, then an open one, and after each it says what it was
told you answered.

    cargo build --bins
    export FORGE_HOME=$(mktemp -d /tmp/ask.XXXXXX) FORGE_NO_LAUNCHD=1
    export FORGE_CLAUDE=$PWD/target/debug/forge-fake-claude FORGE_FAKE_MODEL=$FORGE_HOME/m.sock
    python3 scripts/asks_you.py "$FORGE_FAKE_MODEL" &
    target/debug/forge factory init "$FORGE_HOME/acme" --bots lead,developer
    target/debug/forge say "@developer the button, please"    # or in the Mac app: `forge` says how

When you're done: `target/debug/forge daemon stop`, then `kill %1`.
"""

import json
import socket
import sys

CHOICES = {
    "about": "the button on the cart page",
    "question": "Which button goes on the cart page?\n\nBoth are drawn on #40.",
    "choices": [
        "black, as Apple's guide shows it",
        "white with an outline, as the other buttons",
    ],
}
OPEN = {"about": "the words on it", "question": "What should the button say?"}


def turn(messages: list) -> tuple:
    """What the bot says next, and the question it asks, if any."""
    told = [m.get("content") or "" for m in messages if m["role"] == "tool"]
    if not told:
        return "I need you to pick one.", CHOICES
    heard = f"I was told: {told[-1]}"
    return heard, OPEN if len(told) == 1 else None


def answer(stream, call: int) -> None:
    text, question = turn(json.loads(stream.readline())["messages"])
    asks = {"id": f"t{call}", "name": "ask_you", "arguments": json.dumps(question)}
    done = {
        "type": "done",
        "text": text,
        "tool_calls": [asks] if question else [],
        "usage": {"input_tokens": 1000, "cached_tokens": 0, "output_tokens": 40},
    }
    for line in ({"type": "delta", "text": text}, done):
        stream.write((json.dumps(line) + "\n").encode())
    stream.flush()


def main() -> None:
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    server = socket.socket(socket.AF_UNIX)
    server.bind(sys.argv[1])
    server.listen(8)
    call = 0
    while True:
        conn, _ = server.accept()
        call += 1
        with conn, conn.makefile("rwb") as stream:
            answer(stream, call)


if __name__ == "__main__":
    main()
