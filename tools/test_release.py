#!/usr/bin/env python3
"""Tests of the AppStream metadata checks of tools/release.py: python3 -I -m unittest discover -s tools -p "test_*.py"
"""

import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import release  # noqa: E402

CHANGELOG = """# Changelog

## Unreleased

### Fixed
- something

## 1.2.0 — 2026-03-02

The second & better release, with <angle brackets>.

### Added
- a thing

## 1.1.0 — 2026-02-01

The first release.

### Added
- another thing
"""

METAINFO = """<?xml version="1.0" encoding="UTF-8"?>
<component type="desktop-application">
  <releases>
    <release version="1.1.0" date="2026-02-01">
      <description>
        <p>The first release.</p>
      </description>
    </release>
  </releases>
</component>
"""

DATES = {"1.2.0": "2026-03-02", "1.1.0": "2026-02-01"}


def with_changelog(text: str):
    tmp = tempfile.NamedTemporaryFile("w", suffix=".md", delete=False, encoding="utf-8")
    tmp.write(text)
    tmp.close()
    return mock.patch.object(release, "CHANGELOG", Path(tmp.name))


class Problems(unittest.TestCase):
    def test_the_current_version_must_be_there_and_first(self):
        self.assertEqual(release.metainfo_problems(METAINFO, "1.1.0", DATES), [])
        missing = release.metainfo_problems(METAINFO, "1.2.0", DATES)
        self.assertEqual(len(missing), 1)
        self.assertIn("no <release> for 1.2.0", missing[0])
        self.assertIn("release.py metainfo", missing[0])

    def test_a_current_version_that_is_not_the_newest_entry_is_reported(self):
        text = METAINFO.replace("  <releases>\n", '  <releases>\n    <release version="1.2.0" date="2026-03-02"/>\n')
        problems = release.metainfo_problems(text, "1.1.0", DATES)
        self.assertEqual(len(problems), 1)
        self.assertIn("first <release> is 1.2.0", problems[0])

    def test_entries_must_go_down_one_per_version(self):
        text = METAINFO.replace("  </releases>", '    <release version="1.2.0" date="2026-03-02"/>\n  </releases>')
        self.assertTrue(any("newest first" in p for p in release.metainfo_problems(text, "1.1.0", DATES)))
        twice = METAINFO.replace("  </releases>", '    <release version="1.1.0" date="2026-02-01"/>\n  </releases>')
        self.assertTrue(any("newest first" in p for p in release.metainfo_problems(twice, "1.1.0", DATES)))

    def test_a_date_that_differs_from_the_changelog_is_reported(self):
        problems = release.metainfo_problems(METAINFO.replace("2026-02-01", "2026-02-02"), "1.1.0", DATES)
        self.assertEqual(len(problems), 1)
        self.assertIn("2026-02-02", problems[0])
        self.assertIn("2026-02-01", problems[0])

    def test_broken_xml_is_reported_alone(self):
        problems = release.metainfo_problems(METAINFO.replace("</component>", ""), "1.1.0", DATES)
        self.assertEqual(len(problems), 1)
        self.assertIn("not well-formed", problems[0])


class Sync(unittest.TestCase):
    def test_a_version_missing_from_the_metadata_is_added_on_top_with_its_summary(self):
        with with_changelog(CHANGELOG):
            new = release.metainfo_sync(METAINFO)
        self.assertEqual(release.METAINFO_RELEASE.findall(new), [("1.2.0", "2026-03-02"), ("1.1.0", "2026-02-01")])
        # The summary is plain text for XML: no markup of its own, "&" and "<" escaped.
        self.assertIn("<p>The second &amp; better release, with &lt;angle brackets&gt;.</p>", new)
        with with_changelog(CHANGELOG):
            self.assertEqual(release.metainfo_problems(new, "1.2.0", DATES), [])
            self.assertEqual(release.metainfo_sync(new), new)

    def test_several_missing_versions_keep_the_newest_first(self):
        old = METAINFO.replace("1.1.0", "1.0.0").replace("2026-02-01", "2026-01-01")
        with with_changelog(CHANGELOG):
            new = release.metainfo_sync(old)
        self.assertEqual([v for v, _ in release.METAINFO_RELEASE.findall(new)], ["1.2.0", "1.1.0", "1.0.0"])

    def test_the_unreleased_section_is_never_added(self):
        with with_changelog(CHANGELOG):
            self.assertNotIn("something", release.metainfo_sync(METAINFO))

    def test_a_version_without_a_summary_stops(self):
        with with_changelog(CHANGELOG.replace("The second & better release, with <angle brackets>.\n\n", "")):
            with self.assertRaises(SystemExit):
                release.metainfo_sync(METAINFO)


class Lint(unittest.TestCase):
    """The shape `cargo xtask confirm` gives a CHANGELOG that has no "## Unreleased" (right after a release)."""

    MADE = """# Changelog

<!-- sections -->

## Unreleased

### New devices
- X confirmed.

## 1.2.0 — 2026-03-02

The second release.

### Added
- a thing
"""

    def lint(self, text: str):
        with with_changelog(text), mock.patch.object(release, "check_metainfo"):
            release.lint()

    def test_an_unreleased_section_with_only_new_devices_and_no_summary_passes(self):
        self.lint(self.MADE)

    def test_new_devices_must_come_before_the_other_sections(self):
        with self.assertRaises(SystemExit):
            self.lint(self.MADE.replace("### New devices\n- X confirmed.", "### Added\n- a\n\n### New devices\n- X confirmed."))


class Repository(unittest.TestCase):
    def test_the_metadata_of_this_repository_lists_the_version_being_built(self):
        text = release.METAINFO.read_text(encoding="utf-8")
        dated = {r.name: r.date for r in release.releases() if r.date}
        self.assertEqual(release.metainfo_problems(text, release.cargo_version(), dated), [])


if __name__ == "__main__":
    unittest.main()
