#!/usr/bin/env python3
"""Generate crates/forge-core/src/git/options.rs: every option of the git
subcommands bots may run, read from git itself, and what Forge makes of each.

Run it with the newest git you have after a git upgrade, and review the
diff:

    GIT=/opt/homebrew/bin/git python3 scripts/git_options.py \
        > crates/forge-core/src/git/options.rs

Options come from `git <command> --help-all` (parse-options, hidden options
included) or, for the commands that parse revision and diff options
themselves (`log`, `diff`, ...), from that git's own man pages. An option
is written `<short>|<long>`, then how it takes a value, then what Forge
makes of it:

    (nothing)       no value
    =               a value, attached or the next word
    ?               an optional value, attached only (`--opt=v`, `-Ov`)

    (nothing)       allowed; its value is checked like every word (no
                    `..`, `/` or `~`, nothing naming `refs/forge`)
    @               a file git opens itself: also checked on disk
    !o !p !c !r !u  refused: other files, runs programs, configuration,
                    Forge's refs, can't be restored

`#` allows `-<n>` (a count). `--no-<long>` negates a listed option and
takes no value.

An option Forge doesn't list makes the command ask (spec §8.6, fail closed).
The policy below is the part to review: what is refused, what is a file,
what is text.
"""

import os
import re
import subprocess
import sys
import tempfile

GIT = os.environ.get("GIT", "git")

# What each subcommand needs permission for, and what its positional words
# are: pathspecs and revisions git resolves in the repo; files and folders
# git opens itself; or repositories, which can be a folder too (each
# checked on disk like an `@` value, unless it's a URL).
SUBCOMMANDS = {
    # name: (action, positionals)
    "status": ("read", "pathspecs"),
    "log": ("read", "pathspecs"),
    "diff": ("read", "pathspecs"),
    "show": ("read", "pathspecs"),
    "blame": ("read", "pathspecs"),
    "grep": ("read", "pathspecs"),
    "ls-files": ("read", "pathspecs"),
    "ls-tree": ("read", "pathspecs"),
    "rev-parse": ("read", "pathspecs"),
    "describe": ("read", "pathspecs"),
    "shortlog": ("read", "pathspecs"),
    "cat-file": ("read", "pathspecs"),
    "show-ref": ("read", "pathspecs"),
    "merge-base": ("read", "pathspecs"),
    "name-rev": ("read", "pathspecs"),
    "for-each-ref": ("read", "pathspecs"),
    "count-objects": ("read", "pathspecs"),
    "rev-list": ("read", "pathspecs"),
    "diff-tree": ("read", "pathspecs"),
    "diff-index": ("read", "pathspecs"),
    "diff-files": ("read", "pathspecs"),
    "whatchanged": ("read", "pathspecs"),
    "check-ignore": ("read", "pathspecs"),
    "check-attr": ("read", "pathspecs"),
    "version": ("read", "pathspecs"),
    "help": ("read", "pathspecs"),
    "range-diff": ("read", "pathspecs"),
    "add": ("write", "pathspecs"),
    "commit": ("write", "pathspecs"),
    "checkout": ("write", "pathspecs"),
    "switch": ("write", "pathspecs"),
    "restore": ("write", "pathspecs"),
    "reset": ("write", "pathspecs"),
    "rm": ("write", "pathspecs"),
    "mv": ("write", "pathspecs"),
    "merge": ("write", "pathspecs"),
    "rebase": ("write", "pathspecs"),
    "cherry-pick": ("write", "pathspecs"),
    "revert": ("write", "pathspecs"),
    "clean": ("write", "pathspecs"),
    "fetch": ("write", "repositories"),
    "pull": ("write", "repositories"),
    "am": ("write", "files"),
    "apply": ("write", "files"),
    "init": ("write", "folders"),
    "clone": ("write", "folders"),
    "worktree": ("write", "folders"),
    "notes": ("write", "pathspecs"),
    "gc": ("write", "pathspecs"),
    "prune": ("write", "pathspecs"),
    "format-patch": ("write", "pathspecs"),
    "remote": ("write", "repositories"),
    "branch": ("write", "pathspecs"),
    "tag": ("write", "pathspecs"),
    "stash": ("write", "pathspecs"),
    "submodule": ("write", "repositories"),
    "bisect": ("write", "pathspecs"),
    "sparse-checkout": ("write", "pathspecs"),
    "update-ref": ("write", "pathspecs"),
    "update-index": ("write", "pathspecs"),
    "read-tree": ("write", "pathspecs"),
    "write-tree": ("write", "pathspecs"),
    "commit-tree": ("write", "pathspecs"),
    "hash-object": ("write", "files"),
    "symbolic-ref": ("write", "pathspecs"),
    "pack-refs": ("write", "pathspecs"),
    "maintenance": ("write", "pathspecs"),
    "archive": ("write", "pathspecs"),
    "reflog": ("write", "pathspecs"),
    "push": ("push", "repositories"),
}

# Subcommands whose options depend on a second word: their options are the
# union over these.
SUB_SUBCOMMANDS = {
    "stash": ["push", "pop", "apply", "drop", "list", "show", "branch", "clear", "create", "store"],
    "remote": ["add", "rename", "remove", "set-head", "set-branches", "get-url", "set-url", "show", "prune", "update"],
    "worktree": ["add", "list", "lock", "move", "prune", "remove", "repair", "unlock"],
    "notes": ["list", "add", "copy", "append", "edit", "show", "merge", "remove", "prune", "get-ref"],
    "submodule": [],
    "sparse-checkout": ["init", "list", "set", "add", "reapply", "disable", "check-rules"],
    "maintenance": ["run", "start", "stop", "register", "unregister"],
    "reflog": ["show", "list", "expire", "delete", "exists", "drop"],
    "bisect": [],
}

# The commands that parse revision and diff options themselves: read from
# their man pages, which list them all.
FROM_MAN = {
    "log", "show", "diff", "diff-tree", "diff-index", "diff-files", "rev-list",
    "shortlog", "format-patch", "range-diff", "rev-parse", "bisect", "submodule",
}

# Options their pages show only in the synopsis, and one refused before
# git has it (refs read from stdin, which Forge can't check).
EXTRA = {
    "diff": [
        (None, "no-index", "flag", ""),
        (None, "cached", "flag", ""),
        (None, "staged", "flag", ""),
        (None, "merge-base", "flag", ""),
    ],
    "diff-files": [(d, None, "flag", "") for d in "0123"],
    "range-diff": [(None, "color", "optional", "")],
    "push": [(None, "stdin", "flag", "")],
}

# Commands that take another command's options too, which their own pages
# only point to.
ALSO = {"whatchanged": ["log"], "show": ["log"], "shortlog": ["log"]}

# What an option's value is, by the words of its placeholder in git's help.
PATHY = {"file", "path", "dir", "directory", "folder", "template", "mbox", "patch", "orderfile", "bundle", "mailmap"}
PROGRAMY = {"command", "cmd", "program", "exec", "tool", "pager", "helper", "shell"}

# Explicit kinds: (command or "*", long or short name) -> kind. These win.
OVERRIDES = {
    # Files Forge doesn't check: written by git, or read from outside.
    ("*", "output"): "!o",
    ("*", "output-directory"): "!o",
    ("*", "no-index"): "!o",
    ("*", "stdin-paths"): "!o",
    ("*", "unsafe-paths"): "!o",
    ("blame", "contents"): "!o",
    ("format-patch", "o"): "!o",
    ("archive", "o"): "!o",
    ("archive", "remote"): "!o",
    ("update-ref", "stdin"): "!o",
    ("fetch", "stdin"): "!o",
    ("push", "stdin"): "!o",
    ("update-index", "stdin"): "!o",
    ("update-index", "index-info"): "!o",
    ("update-index", "cacheinfo"): "!o",
    ("gc", "expire-to"): "!o",
    ("apply", "build-fake-ancestor"): "!o",
    ("maintenance", "config-file"): "!o",
    ("diff", "no-index"): "!o",
    # A template folder holds hooks and a config git copies in.
    ("init", "template"): "!o",
    ("clone", "template"): "!o",
    # A bundle is read from where it's named, a path included.
    ("clone", "bundle-uri"): "!o",
    ("submodule", "reference"): "!o",
    ("clone", "reference"): "!o",
    ("clone", "reference-if-able"): "!o",
    ("clone", "separate-git-dir"): "!o",
    ("init", "separate-git-dir"): "!o",
    ("clone", "shared"): "!o",
    # Programs.
    ("*", "upload-pack"): "!p",
    ("*", "receive-pack"): "!p",
    ("*", "exec"): "!p",
    ("rebase", "x"): "!p",
    ("clone", "u"): "!p",
    ("grep", "O"): "!p",
    ("grep", "open-files-in-pager"): "!p",
    ("help", "w"): "!p",
    ("help", "web"): "!p",
    ("help", "i"): "!p",
    ("help", "info"): "!p",
    ("*", "ext-diff"): "",
    ("*", "textconv"): "",
    ("*", "exclude-hidden"): "",
    # Configuration.
    ("clone", "c"): "!c",
    ("clone", "config"): "!c",
    # Forge's refs: mirrors fetch and push every ref.
    ("*", "mirror"): "!r",
    # Ignored files a snapshot can't save.
    ("clean", "x"): "!u",
    ("clean", "X"): "!u",
    ("clean", "e"): "!u",
    ("clean", "exclude"): "!u",
    # Prunes local tags the remote doesn't have; tags keep no reflog.
    ("fetch", "prune-tags"): "!u",
    # Make a repository shallow: the history behind the cut is no longer
    # reachable, a snapshot's commits' included, and the next gc deletes
    # it. `--unshallow` only adds history.
    ("fetch", "depth"): "!u",
    ("fetch", "deepen"): "!u",
    ("fetch", "shallow-since"): "!u",
    ("fetch", "shallow-exclude"): "!u",
    ("fetch", "update-shallow"): "!u",
    ("pull", "depth"): "!u",
    ("pull", "deepen"): "!u",
    ("pull", "shallow-since"): "!u",
    ("pull", "shallow-exclude"): "!u",
    ("pull", "update-shallow"): "!u",
    ("submodule", "depth"): "!u",
    # Read from a file in the project: checked on disk.
    ("*", "pathspec-from-file"): "@",
    ("commit", "F"): "@",
    ("commit", "file"): "@",
    ("commit", "t"): "@",
    ("commit", "template"): "@",
    ("tag", "F"): "@",
    ("tag", "file"): "@",
    ("notes", "F"): "@",
    ("notes", "file"): "@",
    ("merge", "F"): "@",
    ("merge", "file"): "@",
    ("commit-tree", "F"): "@",
    ("grep", "f"): "@",
    ("diff", "O"): "@",
    ("log", "O"): "@",
    ("show", "O"): "@",
    ("blame", "ignore-revs-file"): "@",
    # Plain values that look like files but name things in the repo.
    ("hash-object", "path"): "",
    ("apply", "directory"): "",
    ("archive", "prefix"): "",
    ("read-tree", "prefix"): "",
    ("read-tree", "index-output"): "!o",
    ("worktree", "orphan"): "",
    ("*", "relative"): "",
    ("log", "L"): "",
    ("am", "exclude"): "",
    ("am", "include"): "",
    ("apply", "exclude"): "",
    ("apply", "include"): "",
    ("ls-files", "exclude-per-directory"): "",
    ("fetch", "submodule-prefix"): "",
    ("rev-parse", "git-path"): "",
    ("rev-parse", "resolve-git-dir"): "",
    ("archive", "add-virtual-file"): "",
    ("*", "rotate-to"): "",
    ("*", "skip-to"): "",
}

# From the most careful kind to the least.
RANK = {"!o": 0, "!p": 0, "!c": 0, "!r": 0, "!u": 0, "@": 1, "": 2}

# The overrides that matched an option: one that never does is a git
# rename or a parsing slip, and would leave a refusal undone.
USED = set()


def run(args, cwd):
    env = {**os.environ, "MANWIDTH": "200", "LC_ALL": "C", "GIT_CONFIG_GLOBAL": "/dev/null", "GIT_CONFIG_NOSYSTEM": "1"}
    out = subprocess.run(args, cwd=cwd, capture_output=True, text=True, env=env)
    return out.stdout + out.stderr


# `-q, --[no-]quiet`, `--[no-]repo <repository>`, `-S, --[no-]gpg-sign[=<key-id>]`.
HELP_LINE = re.compile(
    r"^\s{4}(?:-(?P<short>[^-\s,])(?:,\s+)?)?(?:--(?P<neg>\[no-\])?(?P<long>[\w-]+))?(?P<rest>.*)$"
)


def from_help(text):
    """A value is shown attached and in brackets when optional
    (`--gpg-sign[=<key-id>]`), after a space when required (` <file>`,
    ` (check|no)`); anything else after the option is its description."""
    found = []
    for line in text.splitlines():
        if not line.startswith("    -"):
            continue
        m = HELP_LINE.match(line)
        if not m or not (m.group("short") or m.group("long")):
            continue
        rest = m.group("rest")
        if rest.startswith("["):
            value, arg = "optional", rest.split(" ")[0]
        elif rest[:2] in (" <", " [", " ("):
            value, arg = "required", rest[1:].split("  ")[0].strip()
        else:
            value, arg = "flag", ""
        found.append((m.group("short"), m.group("long"), value, arg))
    return found


# One form of an option in a man page: `-n <number>`, `-O<orderfile>`,
# `-B[<n>][/<m>]`, `--stat[=<width>[,<name-width>]]`, `--max-count=<n>`,
# `-<n>`. A value in brackets is optional.
MAN_FORM = re.compile(
    r"^(?:-(?P<short>[^-\s<\[])(?P<sval>\[.*\]| \[.*\]| <.*|\S.*)?"
    r"|--(?P<neg>\[no-\])?(?P<long>[\w-]+)(?P<lval>\[.*\]|=.*| <.*| \[.*\])?"
    r"|-<(?P<num>n|number|num)>)$"
)


def from_man(sub):
    page = os.path.join(MAN_PATH, "man1", f"git-{sub}.1")
    if not os.path.exists(page):
        sys.exit(f"no man page for git {sub} at {page}")
    text = run(["sh", "-c", 'man "$0" 2>/dev/null | col -b', page], None)
    found = []
    for line in text.splitlines():
        if not re.match(r"^ {5}-", line):
            continue
        forms = [f.strip() for f in line.strip().split(", ")]
        parsed = [MAN_FORM.match(f) for f in forms]
        if not all(parsed):
            continue
        # Each form on its own: the man page shows each one's value.
        for m in parsed:
            if m.group("num"):
                found.append(("#", None, "flag", ""))
                continue
            name, given = (
                (m.group("short"), m.group("sval")) if m.group("short") else (m.group("long"), m.group("lval"))
            )
            given = given or ""
            if given.lstrip().startswith("["):
                value = "optional"
            elif given:
                value = "required"
            else:
                value = "flag"
            if m.group("short"):
                found.append((name, None, value, given))
            else:
                found.append((None, name, value, given))
    return found


def kind(sub, short, long, value, arg):
    """What an option's value is: "" (checked like a path), ":", "@" or a
    refusal."""
    matched = [
        key
        for name in (long, short)
        if name is not None
        for key in ((sub, name), ("*", name))
        if key in OVERRIDES
    ]
    USED.update(matched)
    if matched:
        return min((OVERRIDES[k] for k in matched), key=RANK.get)
    if value == "flag":
        return ""
    words = set(re.findall(r"[a-z]+", arg.lower()))
    if words & PROGRAMY or any(w.endswith("pack") for w in words):
        return "!p"
    if words & PATHY or any(w.endswith("file") for w in words):
        return "@"
    return ""


def token(short, long, value, k):
    if short == "#":
        return "#"
    arity = {"flag": "", "required": "=", "optional": "?"}[value]
    return f"{short or ''}|{long or ''}{arity}{k}"


def options_of(sub, repo):
    found = []
    for other in ALSO.get(sub, []):
        found += from_man(other)
    if sub in FROM_MAN:
        found += from_man(sub)
    elif sub not in ALSO:
        found += from_help(run([GIT, sub, "--help-all"], repo))
    for subsub in SUB_SUBCOMMANDS.get(sub, []):
        found += from_help(run([GIT, sub, subsub, "--help-all"], repo))
    found += EXTRA.get(sub, [])
    if not found and sub not in NO_OPTIONS:
        sys.exit(f"found no options for git {sub}")
    # One option listed twice (by several second words) keeps its most
    # careful kind: refused, then checked as a file, then as a path.
    arities = {"required": 0, "optional": 1, "flag": 2}
    merged = {}
    for short, long, value, arg in found:
        key = (short, long)
        k = kind(sub, short, long, value, arg)
        if key not in merged:
            merged[key] = (value, k)
            continue
        had_value, had_kind = merged[key]
        # Listed bare and with `=<value>` (`--expand-tabs`,
        # `--expand-tabs=<n>`): the value is optional, attached only.
        both = {had_value, value}
        taken = "optional" if both == {"flag", "required"} else min(both, key=arities.get)
        merged[key] = (taken, min(had_kind, k, key=RANK.get))
    return sorted(token(s, l, v, k) for (s, l), (v, k) in merged.items())


# Commands git lists no options for.
NO_OPTIONS = {"version"}

MAN_PATH = run([GIT, "--man-path"], None).strip()


def main():
    version = run([GIT, "--version"], None).strip()
    with tempfile.TemporaryDirectory() as repo:
        run([GIT, "init", "-q"], repo)
        rows = [(sub, action, positionals, options_of(sub, repo)) for sub, (action, positionals) in SUBCOMMANDS.items()]
    unused = sorted(set(OVERRIDES) - USED)
    if unused:
        sys.exit(f"overrides that match no option: {unused}")
    out = sys.stdout
    out.write("//! Every option of the git commands bots may run, and what Forge makes\n")
    out.write(f"//! of each. Generated by `scripts/git_options.py` from {version}\n")
    out.write("//! and its man pages; edit the policy there, not here.\n\n")
    out.write("use super::GitAction;\nuse super::args::{Positionals, Sub};\n\n")
    out.write("#[rustfmt::skip]\npub(super) const SUBCOMMANDS: &[Sub] = &[\n")
    for sub, action, positionals, options in rows:
        a = {"read": "Read", "write": "Write", "push": "Push"}[action]
        p = {"pathspecs": "Pathspecs", "files": "Files", "folders": "Folders", "repositories": "Repositories"}[positionals]
        opts = " ".join(options)
        out.write(f'    Sub {{ name: "{sub}", action: GitAction::{a}, positionals: Positionals::{p},\n')
        out.write(f'        options: "{opts}" }},\n')
    out.write("];\n")


if __name__ == "__main__":
    main()
