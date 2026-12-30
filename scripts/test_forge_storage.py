"""Exercise storage limits and upgrade snapshots only in disposable checkouts."""
import fcntl
import os
from pathlib import Path
import sqlite3
import tempfile
import time
import unittest
from unittest.mock import patch

import forge_storage as storage


def put(path, content="test"):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content)
    return path


def checkout(root):
    put(root/"crates/forged/Cargo.toml")
    put(root/"target/CACHEDIR.TAG", "Signature: 8a477f597d28d172789f06886806bc55\n")
    profile = root/"target/debug"
    for lock in storage.LOCKS:
        put(profile/lock)
    for part in storage.PARTS:
        put(profile/part/"object")
    put(profile/"forged")
    put(root/"target/notes.txt")
    for folder in storage.caches(profile) + [profile]:
        os.utime(folder, (1, 1))
    return profile


class StorageTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name).resolve()
        self.root = self.base/".dogfood"
        self.home = self.root/"home"
        self.factory = self.home/"factories/forge-dev"
        self.card = self.factory/"worktrees/card-12"
        self.bot = checkout(self.card)
        self.profile = checkout(self.root/"forge")

    def test_snapshot(self):
        database = sqlite3.connect(self.factory/"forge.db")
        self.addCleanup(database.close)
        database.execute("pragma journal_mode=wal")
        database.execute("create table test(value)")
        database.execute("insert into test values (42)")
        database.commit()
        put(self.factory/"backups/previous.db")
        put(self.card/"source.db")
        put(self.card/"src/target/example")
        put(self.home/"forged.lock")
        (self.card/"link").symlink_to(self.profile)
        ios = self.card/"apps/ios"
        put(ios/"build/demo/dd/ModuleCache.noindex/item")
        put(ios/"build/demo/dd/Build/item")
        put(ios/"build/demo/App/App.swift")
        put(ios/"Packages/ForgeKit/.build/CACHEDIR.TAG",
            "Signature: 8a477f597d28d172789f06886806bc55")
        storage.backup(self.root, "test")
        saved = self.root/"home.bak-test"
        copy = saved/self.card.relative_to(self.home)
        self.assertTrue((copy/"link").is_symlink())
        for name in ("source.db", "target/notes.txt", "src/target/example",
                     "apps/ios/build/demo/App/App.swift", "../../backups/previous.db"):
            self.assertEqual((copy/name).read_text(), "test")
        for name in ("target/debug", "apps/ios/build/demo/dd", "apps/ios/Packages/ForgeKit/.build"):
            self.assertFalse((copy/name).exists())
        self.assertFalse((saved/"forged.lock").exists())
        db = saved/"factories/forge-dev/forge.db"
        self.assertFalse(Path(str(db)+"-wal").exists())
        restored = sqlite3.connect(db)
        self.addCleanup(restored.close)
        self.assertEqual(restored.execute("select * from test").fetchall(), [(42,)])
        with self.assertRaises(FileExistsError):
            storage.backup(self.root, "test")

    def test_failure_never_publishes_a_partial_copy(self):
        put(self.factory/"forge.db", "invalid database")
        with self.assertRaises(sqlite3.DatabaseError):
            storage.backup(self.root, "broken")
        self.assertFalse((self.root/"home.bak-broken").exists())
        with self.assertRaises(ValueError):
            storage.backup(self.root, "../outside")

    def test_snapshot_of_a_database_nobody_has_open(self):
        database = sqlite3.connect(self.factory/"forge.db")
        database.execute("pragma journal_mode=wal")
        database.execute("create table test(value)")
        database.close()
        # forged's SQLite leaves none of these, macOS's own does.
        for end in ("-wal", "-shm"):
            Path(str(self.factory/"forge.db")+end).unlink(missing_ok=True)
        storage.backup(self.root, "stopped")
        self.assertTrue((self.root/"home.bak-stopped/factories/forge-dev/forge.db").is_file())

    @patch.object(storage, "LIMIT", 1)
    def test_report_then_pressure(self):
        self.assertEqual(storage.maintain(self.root), 1)
        self.assertTrue(storage.caches(self.profile))
        self.assertEqual(storage.maintain(self.root, True), 1)  # bot alone exceeds limit
        self.assertFalse(storage.caches(self.profile))
        self.assertTrue((self.profile/"forged").exists())
        self.assertTrue(storage.caches(self.bot))

    @patch.object(storage, "RESERVE", 0)
    def test_no_pressure(self):
        storage.maintain(self.root, True)
        self.assertTrue(storage.caches(self.profile))

    @patch.object(storage, "RESERVE", 10**18)
    def test_low_free_space_protects_recent_and_locked_builds(self):
        with (self.profile/".cargo-build-lock").open() as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            storage.maintain(self.root, True)
            self.assertTrue(storage.caches(self.profile))
        os.utime(self.profile/"deps")
        storage.maintain(self.root, True)
        self.assertTrue(storage.caches(self.profile))

    def test_the_installed_builds_cache_is_the_operators(self):
        installed = self.root/"target/release"
        put(self.root/"target/CACHEDIR.TAG", "Signature: 8a477f597d28d172789f06886806bc55\n")
        put(installed/".cargo-lock")
        self.assertIn((installed, True), storage.profiles(self.root))

    def test_ignore_links_and_unmarked_targets(self):
        other = put(self.base/"keep/item")
        (self.profile/"deps/object").unlink()
        (self.profile/"deps").rmdir()
        (self.profile/"deps").symlink_to(other.parent)
        self.assertTrue(storage.trim(self.profile, time.time()+1))
        self.assertTrue(other.exists())
        (self.profile.parent/"CACHEDIR.TAG").unlink()
        self.assertIn((self.profile, False), storage.profiles(self.root))


if __name__ == "__main__":
    unittest.main()
