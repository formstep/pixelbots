"""Offline tests for the development factory's upstream audit."""

from pathlib import Path
import unittest

import skill_sources


class Sources(unittest.TestCase):
    def test_pins_and_licenses_are_recorded_for_all_imports(self):
        skills = Path(__file__).resolve().parents[1] / "forge/skills"
        rows = (skills / "README.md").read_text()
        for name, repo in skill_sources.SOURCES.items():
            with self.subTest(name=name):
                self.assertRegex(skill_sources.pin(rows, name, repo), r"^[0-9a-f]{7,40}$")
                self.assertTrue((skills / name / "SKILL.md").is_file())
                self.assertTrue(any((skills / name / n).is_file() for n in ("LICENSE", "LICENSE.md")))

    def test_changed_source_is_reported_as_unknown(self):
        with self.assertRaises(ValueError):
            skill_sources.pin("| `skill` | [source](https://github.com/other/name) `1234567` |",
                              "skill", "owner/name")

    def test_reports_different_head_without_claiming_a_skill_changed(self):
        self.assertEqual(skill_sources.compare("1234567", "1234567" + "0" * 33), "same revision")
        self.assertIn("review", skill_sources.compare("1234567", "a" * 40))
        with self.assertRaises(ValueError):
            skill_sources.compare("1234567", "not a revision")


if __name__ == "__main__":
    unittest.main()
