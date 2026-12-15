#!/usr/bin/env python3
"""A scripted fake model on a Unix socket, for scripts/tui_shots.sh.

The fake `claude` asks it for every turn (FORGE_FAKE_MODEL=<socket>). It plays a
developer who runs the tests, reads the code, fixes it and runs the tests again,
so the TUI has asks, tool calls and replies to show. Given a card (a run that
Ready started), it starts by reading the code, so the card's run asks you.

Usage: python3 scripts/tui_shots/model.py <socket path>
"""

import json
import os
import socket
import sys
import time

FIXED = """pub fn add(a: i32, b: i32) -> i32 {
    a + b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_two() {
        assert_eq!(add(2, 2), 4);
    }
}
"""

# One turn per tool result seen so far: what the bot says, then the tools it calls.
TURNS = [
    (
        "I'll run the tests first to see what fails.",
        [("run_command", {"command": "cargo test", "reason": "See which test fails before changing anything."})],
    ),
    (
        "One test fails: `adds_two` expects 4, but `add(2, 2)` returns 5. Let me look at `add`.",
        [("read_file", {"path": "src/lib.rs"})],
    ),
    (
        "`add` returns `a + b + 1`. That extra 1 is the bug; fixing it.",
        [("write_file", {"path": "src/lib.rs", "content": FIXED})],
    ),
    ("Running the tests again.", [("run_command", {"command": "cargo test"})]),
    ("Fixed: `add` returned `a + b + 1` and now returns `a + b`. `cargo test` passes (1 test).", []),
]


# A card's run: it reads first, and that waits for your OK.
CARD_TURNS = [
    (
        "Starting on the card: reading the orders code first.",
        [("read_file", {"path": "src/lib.rs"})],
    ),
    ("Read it; the export goes next to `add`.", []),
]

# How a card's task starts (forged/src/context.rs, `card_task`).
CARD_TASK = "is in Ready with you as its bot"


def main() -> None:
    path = sys.argv[1]
    try:
        os.unlink(path)
    except FileNotFoundError:
        pass
    server = socket.socket(socket.AF_UNIX)
    server.bind(path)
    server.listen(8)
    calls = 0
    while True:
        conn, _ = server.accept()
        stream = conn.makefile("rwb")
        request = json.loads(stream.readline())
        results = sum(1 for m in request["messages"] if m["role"] == "tool")
        card = any(
            m["role"] == "user" and CARD_TASK in (m.get("content") or "")
            for m in request["messages"]
        )
        turns = CARD_TURNS if card else TURNS
        text, tools = turns[min(results, len(turns) - 1)]
        for word in text.split(" "):
            stream.write((json.dumps({"type": "delta", "text": word + " "}) + "\n").encode())
            stream.flush()
            time.sleep(0.04)
        calls += 1
        done = {
            "type": "done",
            "text": text,
            "tool_calls": [
                {"id": f"t{calls}_{i}", "name": name, "arguments": json.dumps(args)}
                for i, (name, args) in enumerate(tools)
            ],
            "usage": {
                "input_tokens": 2400 + 300 * results,
                "cached_tokens": 1800,
                "output_tokens": 40 + len(text) // 4,
            },
        }
        stream.write((json.dumps(done) + "\n").encode())
        stream.flush()
        conn.close()


if __name__ == "__main__":
    main()
