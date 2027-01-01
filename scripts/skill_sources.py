"""Compare the development factory's recorded pins with public repository heads.

Only fixed public paths are requested. No local content, tokens or Git
configuration are sent. A different head is a reason to inspect the diff.
"""

from contextlib import closing
from http.client import HTTPSConnection, HTTPException
from pathlib import Path
import re

SOURCES = {
    "pragmatic-rust-guidelines": "microsoft/rust-guidelines",
    "rust-best-practices": "apollographql/skills",
    "swiftui-pro": "twostraws/SwiftUI-Agent-Skill",
    "impeccable": "pbakaus/impeccable",
}


def pin(rows, name, repo):
    matching = [line for line in rows.splitlines() if line.startswith(f"| `{name}` |")]
    if len(matching) != 1 or f"(https://github.com/{repo})" not in matching[0]:
        raise ValueError("missing or changed source")
    pins = re.findall(r"`([0-9a-f]{7,40})`", matching[0])
    if len(pins) != 1:
        raise ValueError("expected one pinned revision")
    return pins[0]


def head(repo):
    with closing(HTTPSConnection("api.github.com", timeout=12)) as conn:
        conn.request("GET", f"/repos/{repo}/commits/HEAD", headers={
            "User-Agent": "Pixelbots-skill-audit",
            "Accept": "application/vnd.github.sha",
        })
        response = conn.getresponse()
        if response.status != 200:
            raise ValueError(f"GitHub HTTP {response.status}")
        return response.read(64).decode("ascii").strip()


def compare(revision, current):
    if not re.fullmatch("[0-9a-f]{40}", current):
        raise ValueError("unknown upstream revision")
    return "same revision" if current.startswith(revision) else "review repository changes"


def main():
    rows = (Path(__file__).resolve().parents[1] / "forge/skills/README.md").read_text()
    incomplete = False
    for name, repo in SOURCES.items():
        try:
            revision = pin(rows, name, repo)
            current = head(repo)
            result = compare(revision, current)
            print(f"{name}  {result}  https://github.com/{repo}/compare/{revision}...{current}")
        except (HTTPException, OSError, ValueError) as error:
            print(f"{name}  unknown  {error}")
            incomplete = True
    return int(incomplete)


if __name__ == "__main__":
    raise SystemExit(main())
