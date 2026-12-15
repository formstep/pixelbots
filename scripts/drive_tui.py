#!/usr/bin/env python3
"""Drive the Forge TUI in a pseudo-terminal and print what it draws.

Usage:
    python3 scripts/drive_tui.py <forge binary> [step ...]

Steps, in order:
    "text"       type the text (escapes like "\\r" for Enter and "\\x1b" for Esc work)
    "wait:1.5"   let the screen update for 1.5 seconds
    "show:name"  print the screen under a heading

Example (with a development daemon, never your real one):
    export FORGE_HOME=$(mktemp -d) FORGE_NO_LAUNCHD=1 FORGE_FAKE_DELAY_MS=50
    export FORGE_CLAUDE=$PWD/target/debug/forge-fake-claude
    target/debug/forge factory init /tmp/acme
    python3 scripts/drive_tui.py target/debug/forge "@developer hi" "\\r" "\\r" "wait:3" "show:reply"

Needs pyte (pip install pyte). The size is 90x26 unless FORGE_TUI_SIZE=WxH is set.
"""

import fcntl
import os
import pty
import select
import signal
import struct
import sys
import termios
import time

import pyte


def main() -> None:
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    width, height = (int(n) for n in os.environ.get("FORGE_TUI_SIZE", "90x26").split("x"))
    env = dict(os.environ, TERM="xterm-256color")

    pid, fd = pty.fork()
    if pid == 0:
        os.execvpe(sys.argv[1], [sys.argv[1]], env)
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", height, width, 0, 0))
    os.kill(pid, signal.SIGWINCH)

    screen = pyte.Screen(width, height)
    stream = pyte.ByteStream(screen)

    def pump(seconds: float) -> None:
        end = time.time() + seconds
        while time.time() < end:
            ready, _, _ = select.select([fd], [], [], 0.05)
            if ready:
                try:
                    stream.feed(os.read(fd, 65536))
                except OSError:
                    return

    pump(2.0)
    for step in sys.argv[2:]:
        if step.startswith("show:"):
            print(f"===== {step[5:]}")
            for line in screen.display:
                print(line.rstrip())
        elif step.startswith("wait:"):
            pump(float(step[5:]))
        else:
            os.write(fd, step.encode().decode("unicode_escape").encode())
            pump(0.4)
    os.kill(pid, signal.SIGTERM)


if __name__ == "__main__":
    main()
