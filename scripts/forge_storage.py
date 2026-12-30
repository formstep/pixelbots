"""Storage maintenance for the local Forge dogfood operator. Report by default."""

import argparse
from contextlib import ExitStack, closing
import fcntl
import os
from pathlib import Path
import shutil
import sqlite3
import stat
import subprocess
import sys
import tempfile
import time

GIB = 1024**3
LIMIT = 64 * GIB
RESERVE = 100 * GIB
IDLE = 48 * 3600
PARTS = ("incremental", "deps", "build", ".fingerprint")
LOCKS = (".cargo-lock", ".cargo-build-lock", ".cargo-artifact-lock")


def tagged(folder):
    tag = folder / "CACHEDIR.TAG"
    if folder.is_symlink() or tag.is_symlink() or not tag.is_file():
        return False
    with tag.open("rb") as f:
        return f.read(43) == b"Signature: 8a477f597d28d172789f06886806bc55"


def exclusions(relative, folder, names):
    # Never discard arbitrary files called "target", "build" or "*.db".
    parts = relative.parts
    if len(parts) < 4 or parts[:3] != ("factories", "forge-dev", "worktrees"):
        return set()
    if not parts[3].startswith("card-"):
        return set()
    path = parts[4:]
    if path in (("target",), ("apps", "ios", "phone", "target")) and tagged(folder):
        return {name for name in ("debug", "release")
                if not (folder/name).is_symlink() and (folder/name/".cargo-lock").is_file()}
    if path == ("apps", "ios", "Packages", "ForgeKit") and tagged(folder/".build"):
        return {".build"}
    if path[:3] == ("apps", "ios", "build"):
        return {name for name in names if not (folder/name).is_symlink()
                and (folder/name/"Build").is_dir() and (folder/name/"ModuleCache.noindex").is_dir()}
    return set()


def snapshot(source, dest):
    """Get a consistent copy including committed WAL pages, then verify it."""
    # Read only, SQLite can't open one in WAL that nobody has open.
    with closing(sqlite3.connect(source.as_uri() + "?mode=rw", uri=True)) as old, \
            closing(sqlite3.connect(dest)) as new:
        old.backup(new)
        # A restore must need only this one file, even when the source uses WAL.
        if new.execute("PRAGMA journal_mode=DELETE").fetchone() != ("delete",):
            raise ValueError("could not seal database snapshot")
        if new.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
            raise ValueError(f"integrity check failed for {source}")
    shutil.copymode(source, dest)


def backup(root, label):
    if not label or "/" in label:
        raise ValueError("expected a single backup name")
    home = root / "home"
    output = root / ("home.bak-" + label)
    if os.path.lexists(output):
        raise FileExistsError(output)
    db = home / "factories/forge-dev/forge.db"
    if not db.is_file() or db.resolve() != db:
        raise ValueError("missing or linked dogfood database")

    def ignore(directory, names):
        folder = Path(directory)
        skip = exclusions(folder.relative_to(home), folder, names)
        if folder == home:
            skip.update(("forged.lock", "forged.sock"))
        if folder == db.parent:
            skip.update(("forge.db", "forge.db-shm", "forge.db-wal", "forge.db-journal"))
        return skip

    def copy(src, dst):
        # Preserve APFS sharing for finished SQLite archives.
        if sys.platform == "darwin" and Path(src).parent == db.parent / "backups" and Path(src).suffix == ".db":
            subprocess.run(["/bin/cp", "-cp", src, dst], check=True)
        else:
            shutil.copy2(src, dst)

    with tempfile.TemporaryDirectory(dir=root, prefix=".backup-") as staging:
        tree = Path(staging) / "home"
        shutil.copytree(home, tree, symlinks=True, ignore=ignore, copy_function=copy)
        snapshot(db, tree / db.relative_to(home))
        tree.rename(output)
    print("Verified", output)


def profiles(root):
    # Only operator checkouts are eligible for trimming. Count bot caches too.
    repo = root.parent
    # `root` itself has the target/ its installed build is made in.
    places = [repo, root, root/"forge", *(repo/".claude/worktrees").glob("*")]
    cards = root / "home/factories/forge-dev/worktrees"
    for place in places + list(cards.glob("card-*")):
        target = place / "target"
        if target.resolve() != target:
            continue
        if place != root and not (place/"crates/forged/Cargo.toml").is_file():
            continue
        for name in ("debug", "release"):
            profile = target / name
            if profile.is_symlink() or not (profile/".cargo-lock").is_file():
                continue
            yield profile, place in places and (tagged(target) or place == repo)


def caches(profile):
    return [profile/p for p in PARTS if not (profile/p).is_symlink() and (profile/p).is_dir()]


def last_change(profile):
    return max(d.stat().st_mtime for d in [profile] + caches(profile))


def trim(profile, cutoff):
    if not shutil.rmtree.avoids_symlink_attacks or profile.resolve() != profile:
        return False
    with ExitStack() as stack:
        try:
            for name in LOCKS:
                fd = os.open(profile/name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
                stack.callback(os.close, fd)
                if not stat.S_ISREG(os.fstat(fd).st_mode):
                    return False
                fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            return False
        if last_change(profile) >= cutoff:
            return False
        for d in caches(profile):
            shutil.rmtree(d)
    return True


def maintain(root, apply=False):
    total = 0
    candidates = []
    cutoff = time.time() - IDLE
    for profile, eligible in profiles(root):
        dirs = caches(profile)
        if not dirs:
            continue
        sizes = subprocess.check_output(["du", "-sk", *dirs], text=True)
        size = sum(int(line.split()[0]) * 1024 for line in sizes.splitlines())
        total += size
        if eligible and last_change(profile) < cutoff:
            candidates.append((last_change(profile), profile, size))
    free = shutil.disk_usage(root).free
    print(f"Cargo caches {total/GIB:.1f} GiB, disk free {free/GIB:.1f} GiB")
    if total <= LIMIT and free >= RESERVE:
        return
    for _, profile, size in sorted(candidates):
        if total <= LIMIT and free >= RESERVE:
            break
        if not apply:
            print("Eligible", profile)
        elif trim(profile, cutoff):
            total -= size
            free = shutil.disk_usage(root).free
            print("Cleared compiler output", profile)
    if total > LIMIT or free < RESERVE:
        print("Storage needs attention. Active, recent and bot builds are protected.")
        return 1
    print(f"Remaining caches {total/GIB:.1f} GiB, disk free {free/GIB:.1f} GiB")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dogfood", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--backup")
    mode.add_argument("--trim", action="store_true")
    args = parser.parse_args()
    base = args.dogfood.resolve()
    if base.name != ".dogfood" or not (base/"home/factories/forge-dev/forge.db").is_file():
        parser.error("expected the .dogfood folder of a clone of Forge")
    if args.backup is not None:
        backup(base, args.backup)
    else:
        raise SystemExit(maintain(base, args.trim))
