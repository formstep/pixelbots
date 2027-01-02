"""Exercise check.sh in a local repository without building the products."""

import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
UI = "apps/ios/Packages/ForgeKit/Sources/ForgeUI/Phone/Work.swift"


class Scope(unittest.TestCase):
    def setUp(self):
        target = ROOT / "target"
        target.mkdir(exist_ok=True)
        temp = tempfile.TemporaryDirectory(dir=target)
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        self.env.update(CI="", GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                        PATH=f"{self.root}/bin:{self.env['PATH']}")
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.email", "check@localhost")
        self.git("config", "user.name", "Check")
        (self.root / "scripts").mkdir()
        shutil.copy(ROOT / "scripts/check.sh", self.root / "scripts")
        self.write("apps/ios/scripts/test.sh", 'test "$#" = 0 && echo kit >> calls\n')
        self.write("bin/xcodebuild", '#!/bin/sh\necho simulator >> "' + str(self.root / "calls") + '"\n')
        self.write("bin/cargo", "#!/bin/sh\nexit 1\n")
        for tool in (self.root / "bin").iterdir():
            tool.chmod(0o755)
        self.write(UI)
        self.commit()
        self.git("switch", "-qc", "feature")

    def git(self, *args):
        subprocess.run(["git", *args], cwd=self.root, env=self.env, check=True)

    def write(self, name, words="initial\n"):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(words)

    def commit(self):
        self.git("add", "-A")
        self.git("commit", "-qm", "change")

    def check(self, *args, ok=True):
        result = subprocess.run(["bash", "scripts/check.sh", *args], cwd=self.root, env=self.env,
                                capture_output=True, text=True, timeout=10)
        self.assertEqual(result.returncode == 0, ok, result.stdout + result.stderr)
        return [line[4:] for line in result.stdout.splitlines() if line.startswith("==> ")]

    def test_swift_only_dispatch(self):
        self.write(UI, "changed\n")
        self.commit()
        self.write("docs/spec-ios.md")
        self.write("apps/ios/App/Assets.xcassets/LaunchGround.colorset/Contents.json")
        self.commit()
        self.assertEqual(self.check("--plan"), ["whitespace", "ios package", "ios simulator"])
        self.assertFalse((self.root / "calls").exists())
        self.check()
        self.assertEqual((self.root / "calls").read_text().splitlines(), ["kit", "simulator"])

    def test_staged_unstaged_untracked_and_rename(self):
        self.write("relay/test/æ\nfile.ts")
        self.git("add", "relay")
        self.write(UI, "change\n")
        self.write("scripts/test_forge_storage.py")
        self.assertEqual(self.check("--plan"), ["whitespace", "dogfood storage", "relay",
                                               "ios package", "ios simulator"])
        self.git("mv", UI, "shared")
        self.assertIn("oldest Rust", self.check("--plan"))

    def test_demo_wire_fixtures_also_run_rust(self):
        self.write("apps/ios/Packages/ForgeKit/Sources/ForgeDemo/Factories/acme.json")
        plan = self.check("--plan")
        self.assertIn("ios package", plan)
        self.assertIn("test", plan)

    def test_app_entry_points_require_the_consuming_apps(self):
        for name in ["ForgeUI/Desk/DeskView", "ForgeUI/Entry/EntryView", "ForgeUI/Talk/Ears",
                     "ForgeUI/RootView", "ForgeDemo/DemoLink"]:
            with self.subTest(name=name):
                path = f"apps/ios/Packages/ForgeKit/Sources/{name}.swift"
                self.write(path)
                plan = self.check("--plan")
                self.assertNotIn("test", plan)
                self.assertNotIn("relay", plan)
                self.assertIn("ios package", plan)
                self.assertIn("mac app", plan)
                self.assertIn("ios app", plan)
                (self.root / path).unlink()

    def test_explicit_base_and_deletion(self):
        (self.root / UI).unlink()
        self.commit()
        self.git("branch", "-f", "main", "HEAD")
        self.assertIn("dependencies (cargo-deny)", self.check("--plan"))
        self.assertEqual(self.check("--base", "HEAD^", "--plan"),
                         ["whitespace", "ios package", "ios simulator"])
        self.check("--plan", "--base", "bogus", ok=False)
        self.check("--plan", "--typo", ok=False)

    def test_shared_inputs_and_ci_run_all_steps(self):
        full = self.check("--full", "--plan")
        self.assertIn("ios app", full)
        self.assertIn("mac app", full)
        self.assertIn("test", full)
        self.write("crates/forge-proto/src/example.rs")
        self.assertEqual(self.check("--plan"), full)
        self.commit()
        self.write(UI, "change\n")
        self.assertEqual(self.check("--plan"), full)
        self.env["CI"] = "true"
        self.assertEqual(self.check("--base", "HEAD", "--plan"), full)

    def test_standalone_tests_skip_unrelated_builds(self):
        self.write("apps/ios/Packages/ForgeKit/Tests/ForgeUITests/X.swift")
        self.assertEqual(self.check("--plan"), ["whitespace", "ios package"])
        self.write("crates/forge-core/tests/format.rs")
        self.assertEqual(self.check("--plan"), ["whitespace", "format", "file size", "clippy",
                                               "test", "ios package"])


if __name__ == "__main__":
    unittest.main()
