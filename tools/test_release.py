#!/usr/bin/env python3
"""Tests of the AppStream metadata checks of tools/release.py: python3 -I -m unittest discover -s tools -p "test_*.py"
"""

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import release  # noqa: E402
import sign_updater  # noqa: E402
import test_sign_updater  # noqa: E402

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

    def test_a_changelog_without_versions_is_refused(self):
        for text in ("", "# Changelog\n", self.MADE.split("## 1.2.0")[0]):
            with self.subTest(text=text), self.assertRaises(SystemExit):
                self.lint(text)

    def test_new_devices_must_come_before_the_other_sections(self):
        with self.assertRaises(SystemExit):
            self.lint(self.MADE.replace("### New devices\n- X confirmed.", "### Added\n- a\n\n### New devices\n- X confirmed."))


class Repository(unittest.TestCase):
    def test_the_metadata_of_this_repository_lists_the_version_being_built(self):
        text = release.METAINFO.read_text(encoding="utf-8")
        dated = {r.name: r.date for r in release.releases() if r.date}
        self.assertEqual(release.metainfo_problems(text, release.cargo_version(), dated), [])


class Check(unittest.TestCase):
    """Tests for release.check(), write_sums(), and verify_sums()."""

    VERSION = "9.8.7"

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        bundles = self.root / "bundles"
        out = self.root / "updater"
        self.release_dir = self.root / "release"
        bundles.mkdir()
        self.release_dir.mkdir()
        for pattern, _ in sign_updater.UPDATER_FILES:
            (bundles / pattern.format(v=self.VERSION)).write_bytes(pattern.encode() * 50)
        with mock.patch.dict(
            os.environ,
            {
                "TAURI_SIGNING_PRIVATE_KEY": test_sign_updater.KEY,
                "TAURI_SIGNING_PRIVATE_KEY_PASSWORD": test_sign_updater.PASSWORD,
            },
        ):
            sign_updater.sign(str(bundles), self.VERSION, str(out), test_sign_updater.PUBLIC_KEY)
        for folder in (bundles, out):
            for p in folder.iterdir():
                (self.release_dir / p.name).write_bytes(p.read_bytes())
        (self.release_dir / f"PeriHub_{self.VERSION}_x86_64.flatpak").write_bytes(b"flatpak")
        conf = self.root / "app/src-tauri/tauri.conf.json"
        conf.parent.mkdir(parents=True)
        conf.write_text(json.dumps({"plugins": {"updater": {"pubkey": test_sign_updater.PUBLIC_KEY}}}), encoding="utf-8")

    def read_latest(self) -> dict:
        return json.loads((self.release_dir / "latest.json").read_text(encoding="utf-8"))

    def write_latest(self, data: dict) -> None:
        (self.release_dir / "latest.json").write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")

    def run_check(self, **kwargs):
        with mock.patch.object(release, "ROOT", self.root):
            release.check(str(self.release_dir), self.VERSION, **kwargs)

    def test_valid_full_7_platform_release_passes(self):
        self.run_check(write_sums=True)
        self.assertTrue((self.release_dir / "SHA256SUMS.txt").is_file())
        self.run_check(verify_sums=True)

    def test_empty_platforms_fails(self):
        latest = self.read_latest()
        latest["platforms"] = {}
        self.write_latest(latest)
        with self.assertRaisesRegex(SystemExit, "platforms mismatch"):
            self.run_check(write_sums=True)

    def test_missing_one_target_fails(self):
        latest = self.read_latest()
        del latest["platforms"]["windows-x86_64-msi"]
        self.write_latest(latest)
        with self.assertRaisesRegex(SystemExit, "missing windows-x86_64-msi"):
            self.run_check(write_sums=True)

    def test_extra_unexpected_target_fails(self):
        latest = self.read_latest()
        latest["platforms"]["darwin-aarch64"] = latest["platforms"]["linux-x86_64"]
        self.write_latest(latest)
        with self.assertRaisesRegex(SystemExit, "unexpected darwin-aarch64"):
            self.run_check(write_sums=True)

    def test_swapped_files_between_two_platforms_fails(self):
        latest = self.read_latest()
        latest["platforms"]["linux-x86_64-deb"], latest["platforms"]["linux-x86_64-rpm"] = (
            latest["platforms"]["linux-x86_64-rpm"],
            latest["platforms"]["linux-x86_64-deb"],
        )
        self.write_latest(latest)
        with self.assertRaisesRegex(SystemExit, "points to"):
            self.run_check(write_sums=True)

    def test_wrong_tag_url_fails(self):
        latest = self.read_latest()
        latest["platforms"]["linux-x86_64-deb"]["url"] = (
            f"https://github.com/hex-dump/perihub/releases/download/v0.0.1/PeriHub_{self.VERSION}_amd64.deb"
        )
        self.write_latest(latest)
        with self.assertRaisesRegex(SystemExit, "points to"):
            self.run_check(write_sums=True)

    def test_wrong_repo_url_fails(self):
        latest = self.read_latest()
        latest["platforms"]["linux-x86_64-deb"]["url"] = (
            f"https://github.com/attacker/perihub/releases/download/v{self.VERSION}/PeriHub_{self.VERSION}_amd64.deb"
        )
        self.write_latest(latest)
        with self.assertRaisesRegex(SystemExit, "points to"):
            self.run_check(write_sums=True)

    def test_tampered_signature_in_latest_json_fails(self):
        latest = self.read_latest()
        latest["platforms"]["linux-x86_64-deb"]["signature"] = "tampered"
        self.write_latest(latest)
        with self.assertRaisesRegex(SystemExit, "another signature"):
            self.run_check(write_sums=True)

    def test_tampered_sig_file_fails(self):
        sig_path = self.release_dir / f"PeriHub_{self.VERSION}_amd64.deb.sig"
        sig_path.write_text("not-a-valid-signature\n", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, f"PeriHub_{self.VERSION}_amd64.deb"):
            self.run_check(write_sums=True)

    def test_verify_sums_passes_on_valid_sums(self):
        release.write_sums(str(self.release_dir))
        release.verify_sums(str(self.release_dir))

    def test_verify_sums_fails_on_missing_sums_file(self):
        with self.assertRaisesRegex(SystemExit, "SHA256SUMS.txt: missing"):
            release.verify_sums(str(self.release_dir))
        with self.assertRaisesRegex(SystemExit, "SHA256SUMS.txt: missing"):
            self.run_check(verify_sums=True)
        self.assertFalse((self.release_dir / "SHA256SUMS.txt").exists())

    def test_verify_sums_fails_on_tampered_hash(self):
        release.write_sums(str(self.release_dir))
        sums_path = self.release_dir / "SHA256SUMS.txt"
        lines = sums_path.read_text(encoding="utf-8").splitlines()
        bad_hash = "0" * 64
        lines[0] = f"{bad_hash}  {lines[0].split('  ', 1)[1]}"
        sums_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "sha256 mismatch"):
            release.verify_sums(str(self.release_dir))

    def test_verify_sums_fails_on_missing_file_in_sums(self):
        release.write_sums(str(self.release_dir))
        sums_path = self.release_dir / "SHA256SUMS.txt"
        lines = sums_path.read_text(encoding="utf-8").splitlines()
        sums_path.write_text("\n".join(lines[1:]) + "\n", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "file list mismatch.*missing"):
            release.verify_sums(str(self.release_dir))

    def test_verify_sums_fails_on_extra_file_in_sums(self):
        release.write_sums(str(self.release_dir))
        sums_path = self.release_dir / "SHA256SUMS.txt"
        text = sums_path.read_text(encoding="utf-8")
        sums_path.write_text(text + ("a" * 64) + "  ghost.bin\n", encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "file list mismatch.*unexpected ghost.bin"):
            release.verify_sums(str(self.release_dir))

    def test_check_default_does_not_overwrite_existing_tampered_sums(self):
        release.write_sums(str(self.release_dir))
        sums_path = self.release_dir / "SHA256SUMS.txt"
        lines = sums_path.read_text(encoding="utf-8").splitlines()
        lines[0] = ("0" * 64) + "  " + lines[0].split("  ", 1)[1]
        tampered = "\n".join(lines) + "\n"
        sums_path.write_text(tampered, encoding="utf-8")
        with self.assertRaisesRegex(SystemExit, "sha256 mismatch"):
            self.run_check()
        self.assertEqual(sums_path.read_text(encoding="utf-8"), tampered)

    def test_cli_checksums_and_verify_sums_and_check_flags(self):
        with mock.patch.object(sys, "argv", ["release.py", "checksums", str(self.release_dir)]):
            release.main()
        with mock.patch.object(sys, "argv", ["release.py", "verify-sums", str(self.release_dir)]):
            release.main()
        with mock.patch.object(release, "ROOT", self.root), mock.patch.object(
            sys, "argv", ["release.py", "check", str(self.release_dir), self.VERSION, "--verify-sums"]
        ):
            release.main()
        with mock.patch.object(release, "ROOT", self.root), mock.patch.object(
            sys, "argv", ["release.py", "check", str(self.release_dir), self.VERSION, "--write-sums"]
        ):
            release.main()


if __name__ == "__main__":
    unittest.main()
