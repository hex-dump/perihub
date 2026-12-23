#!/usr/bin/env python3
"""Tests of tools/refresh-test-branches.sh with a real temporary git repo and stubbed gh.

Run: python3 -I -m unittest discover -s tools -p "test_*.py"
"""

import json
import os
import shutil
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "tools/refresh-test-branches.sh"


class RefreshTestBranchesTest(unittest.TestCase):
    def run_git(self, cwd: Path, *args: str, env: dict | None = None) -> str:
        res = subprocess.run(
            ["git", *args],
            cwd=cwd,
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        return res.stdout.strip()

    def test_conflicting_branch_is_preserved_exits_zero_and_reports_base_date(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            origin = tmp_path / "origin.git"
            work = tmp_path / "work"
            bin_dir = tmp_path / "bin"
            bin_dir.mkdir()

            # Fake gh CLI that reports repo name and open issue #123.
            gh_stub = bin_dir / "gh"
            gh_stub.write_text(
                "#!/usr/bin/env bash\n"
                "if [ \"$1\" = repo ]; then echo 'example/perihub'; exit 0; fi\n"
                "if [ \"$1\" = api ]; then echo 'open'; exit 0; fi\n"
                "exit 0\n"
            )
            gh_stub.chmod(gh_stub.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)

            git_env = {
                **os.environ,
                "GIT_AUTHOR_NAME": "Test User",
                "GIT_AUTHOR_EMAIL": "test@example.com",
                "GIT_COMMITTER_NAME": "Test User",
                "GIT_COMMITTER_EMAIL": "test@example.com",
                "GIT_AUTHOR_DATE": "2026-09-15T12:00:00Z",
                "GIT_COMMITTER_DATE": "2026-09-15T12:00:00Z",
            }

            self.run_git(tmp_path, "init", "--bare", "--initial-branch=main", str(origin))
            self.run_git(tmp_path, "clone", str(origin), str(work))

            # Initial commit on main
            (work / "src").mkdir()
            (work / "src/driver.rs").write_text("pub const MODE: u8 = 1;\n")
            (work / "CHANGELOG.md").write_text("# Changelog\n\n## Unreleased\n")
            self.run_git(work, "add", ".")
            self.run_git(work, "commit", "-m", "Initial commit", env=git_env)
            self.run_git(work, "push", "-u", "origin", "main")

            # Create test/conflict-device branch with a known commit date and Test: #123
            self.run_git(work, "checkout", "-b", "test/conflict-device")
            (work / "src/driver.rs").write_text("pub const MODE: u8 = 2; // test branch\n")
            self.run_git(work, "add", "src/driver.rs")
            branch_env = {
                **git_env,
                "GIT_AUTHOR_DATE": "2026-10-03T10:00:00Z",
                "GIT_COMMITTER_DATE": "2026-10-03T10:00:00Z",
            }
            self.run_git(work, "commit", "-m", "Add device support\n\nTest: #123", env=branch_env)
            branch_sha = self.run_git(work, "rev-parse", "HEAD")
            self.run_git(work, "push", "-u", "origin", "test/conflict-device")

            # Advance main with a conflicting edit to src/driver.rs
            self.run_git(work, "checkout", "main")
            (work / "src/driver.rs").write_text("pub const MODE: u8 = 99; // main refactor\n")
            self.run_git(work, "add", "src/driver.rs")
            main_env = {
                **git_env,
                "GIT_AUTHOR_DATE": "2026-11-01T10:00:00Z",
                "GIT_COMMITTER_DATE": "2026-11-01T10:00:00Z",
            }
            self.run_git(work, "commit", "-m", "Refactor driver mode on main", env=main_env)
            self.run_git(work, "push", "origin", "main")

            # Run refresh-test-branches.sh (without --push, and also verify origin ref untouched)
            run_env = {
                **os.environ,
                "PATH": f"{bin_dir}:{os.environ.get('PATH', '')}",
                "GITHUB_REPOSITORY": "example/perihub",
            }
            proc = subprocess.run(
                ["bash", str(SCRIPT)],
                cwd=work,
                env=run_env,
                capture_output=True,
                text=True,
            )

            self.assertEqual(proc.returncode, 0, f"stderr:\n{proc.stderr}\nstdout:\n{proc.stdout}")
            self.assertIn(
                "NEEDS A PERSON: test/conflict-device (base 2026-10-03): conflicts in src/driver.rs",
                proc.stdout,
            )
            self.assertIn("summary: refreshed=0 skipped=0 conflicts=1 failed=0", proc.stdout)

            # Prove the conflicting test/* branch was NEVER deleted on origin and remains at its original SHA.
            remote_sha = self.run_git(origin, "rev-parse", "refs/heads/test/conflict-device")
            self.assertEqual(remote_sha, branch_sha)


class MergeEndToEndTest(unittest.TestCase):
    """An ordinary branch, with no conflict, merged by the real scripts: only gh and cargo are stand-ins."""

    HEAD = "# Changelog\n\n"
    OLD = "## 1.0.0 — 2026-01-01\n\nThe first release.\n\n### Added\n- a thing\n"
    NEW = "## 1.1.0 — 2026-02-02\n\nThe second release.\n\n### Added\n- a feature of main\n\n"
    ENTRY = "## Unreleased\n\n### New devices\n- **Keyboard X** of the branch\n\n"
    BOT = ("github-actions[bot]", "41898282+github-actions[bot]@users.noreply.github.com")

    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tmp = Path(tmp.name)
        self.origin, self.work, self.bin = self.tmp / "origin.git", self.tmp / "work", self.tmp / "bin"
        self.bin.mkdir()
        self.stub("cargo", "exit 0")
        # The refs of one issue (#123, open) and one confirmation pull request; the workflows started are noted.
        pulls = json.dumps([{"head": {"ref": "confirm/x", "repo": {"full_name": "example/perihub"}}, "user": {"login": self.BOT[0]}}])
        self.stub(
            "gh",
            f"case \"$*\" in\n  *pulls*) echo '{pulls}' ;;\n  *issues/123*) echo open ;;\n"
            f"  'workflow run'*) echo \"$*\" >> '{self.tmp}/runs' ;;\nesac",
        )

        self.git(self.tmp, "init", "-q", "--bare", "--initial-branch=main", str(self.origin))
        self.git(self.tmp, "clone", "-q", str(self.origin), str(self.work))
        (self.work / "tools").mkdir()
        shutil.copy(ROOT / "tools/release.py", self.work / "tools")
        shutil.copy(ROOT / "tools/sign_updater.py", self.work / "tools")
        (self.work / ".gitignore").write_text("__pycache__/\n")
        (self.work / "site").mkdir()
        (self.work / "site/index.html").write_text("<p>page</p>\n")
        self.version("1.0.0", [("1.0.0", "2026-01-01")])
        (self.work / "CHANGELOG.md").write_text(self.HEAD + self.OLD)
        self.commit("Version 1.0.0")
        self.git(self.work, "push", "-q", "origin", "main")

    def stub(self, name: str, body: str) -> None:
        path = self.bin / name
        path.write_text(f"#!/usr/bin/env bash\n{body}\n")
        path.chmod(0o755)

    def git(self, cwd: Path, *args: str) -> str:
        who = [f"GIT_{role}_{key}" for role in ("AUTHOR", "COMMITTER") for key in ("NAME", "EMAIL")]
        env = {**os.environ, **dict(zip(who, self.BOT * 2))}
        return subprocess.run(["git", *args], cwd=cwd, env=env, capture_output=True, text=True, check=True).stdout.strip()

    def commit(self, message: str) -> None:
        self.git(self.work, "add", "-A")
        self.git(self.work, "commit", "-q", "-m", message)

    def version(self, version: str, releases: list[tuple[str, str]]) -> None:
        (self.work / "Cargo.toml").write_text(f'[workspace.package]\nversion = "{version}"\n')
        metainfo = self.work / "packaging/linux/io.github.hex_dump.perihub.metainfo.xml"
        metainfo.parent.mkdir(parents=True, exist_ok=True)
        entries = "".join(f'    <release version="{v}" date="{d}"/>\n' for v, d in releases)
        metainfo.write_text(f"<component>\n  <releases>\n{entries}  </releases>\n</component>\n")

    def branch_and_release(self, branch: str, remove: str | None = None) -> str:
        """A branch with a device and its CHANGELOG entry, and a release on main after it. The branch's commit."""
        self.git(self.work, "checkout", "-q", "-b", branch)
        (self.work / "device.rs").write_text("// Keyboard X\n")
        (self.work / "CHANGELOG.md").write_text(self.HEAD + self.ENTRY + self.OLD)
        if remove:
            (self.work / remove).unlink()
        self.commit("Keyboard X\n\nTest: #123")
        self.git(self.work, "push", "-q", "origin", branch)
        sha = self.git(self.work, "rev-parse", "HEAD")
        self.git(self.work, "checkout", "-q", "main")
        self.version("1.1.0", [("1.1.0", "2026-02-02"), ("1.0.0", "2026-01-01")])
        # Main's CHANGELOG as it is after a release: nothing under Unreleased.
        (self.work / "CHANGELOG.md").write_text(self.HEAD + self.NEW + self.OLD)
        self.commit("Version 1.1.0")
        self.git(self.work, "push", "-q", "origin", "main")
        return sha

    def refresh(self, script: str) -> subprocess.CompletedProcess:
        env = {**os.environ, "PATH": f"{self.bin}:{os.environ.get('PATH', '')}", "GITHUB_REPOSITORY": "example/perihub"}
        return subprocess.run(["bash", str(ROOT / "tools" / script), "--push"], cwd=self.work, env=env, capture_output=True, text=True)

    def assert_merged(self, proc: subprocess.CompletedProcess, branch: str) -> None:
        self.assertEqual(proc.returncode, 0, f"stderr:\n{proc.stderr}\nstdout:\n{proc.stdout}")
        self.assertIn(f"refreshed: {branch}", proc.stdout)
        self.assertEqual(self.git(self.origin, "show", f"{branch}:CHANGELOG.md"), (self.HEAD + self.ENTRY + self.NEW + self.OLD).strip())
        self.assertEqual(self.git(self.origin, "show", f"{branch}:device.rs"), "// Keyboard X")
        self.git(self.origin, "merge-base", "--is-ancestor", "main", branch)
        self.assertIn(f"--ref {branch}", (self.tmp / "runs").read_text())

    def assert_left_alone(self, proc: subprocess.CompletedProcess, branch: str, sha: str, why: str) -> None:
        self.assertEqual(proc.returncode, 1, f"stderr:\n{proc.stderr}\nstdout:\n{proc.stdout}")
        self.assertIn(f"FAILED: {branch}: {why}", proc.stdout)
        self.assertEqual(self.git(self.origin, "rev-parse", branch), sha)
        self.assertFalse((self.tmp / "runs").exists())
        self.assertEqual(self.git(self.work, "status", "--porcelain"), "")

    def test_a_test_branch_gets_main_and_keeps_its_changelog_entry(self) -> None:
        self.branch_and_release("test/x")
        self.assert_merged(self.refresh("refresh-test-branches.sh"), "test/x")

    @unittest.skipUnless(shutil.which("jq"), "needs jq")
    def test_a_confirm_branch_gets_main_and_keeps_its_changelog_entry(self) -> None:
        self.branch_and_release("confirm/x")
        self.assert_merged(self.refresh("refresh-confirm-prs.sh"), "confirm/x")

    def test_a_count_both_sides_changed_does_not_double_its_paragraph(self) -> None:
        """PR #437: main and the branch had each written a generated count again, and the README got the line of both,
        once more at every refresh."""

        def readme(count: int, *more: str) -> str:
            line = f"It knows <!-- generated: count mouse -->{count}<!-- end generated --> mice, whatever the brand."
            items = "\n".join(f"- mouse {n}" for n in range(count))
            block = f"<!-- generated: list mouse -->\n{items}\n<!-- end generated -->"
            return "\n".join(["# Readme", "", line, "", block, "", *more, ""])

        (self.work / "README.md").write_text(readme(3))
        self.commit("Readme")
        self.git(self.work, "push", "-q", "origin", "main")
        self.git(self.work, "checkout", "-q", "-b", "test/x")
        (self.work / "README.md").write_text(readme(4, "A line of the branch."))
        self.commit("Mouse X\n\nTest: #123")
        self.git(self.work, "push", "-q", "origin", "test/x")
        for count in (5, 6):
            self.git(self.work, "checkout", "-q", "main")
            (self.work / "README.md").write_text(readme(count))
            self.commit(f"{count} mice")
            self.git(self.work, "push", "-q", "origin", "main")
            proc = self.refresh("refresh-test-branches.sh")
            self.assertEqual(proc.returncode, 0, f"stderr:\n{proc.stderr}\nstdout:\n{proc.stdout}")
            merged = self.git(self.origin, "show", "test/x:README.md")
            self.assertEqual(merged.count("whatever the brand."), 1, merged)
            self.assertEqual(merged.count("<!-- generated: list mouse -->"), 1, merged)
            self.assertIn("A line of the branch.", merged)

    def test_nothing_is_pushed_when_the_changelog_cannot_be_written(self) -> None:
        sha = self.branch_and_release("test/x")
        self.stub("python3", f"case \"$1\" in *changelog_carry.py) echo boom >&2; exit 1 ;; esac\nexec '{sys.executable}' \"$@\"")
        self.assert_left_alone(self.refresh("refresh-test-branches.sh"), "test/x", sha, "CHANGELOG.md could not be written again")

    def test_nothing_is_pushed_when_the_branch_has_no_changelog(self) -> None:
        sha = self.branch_and_release("test/x", remove="CHANGELOG.md")
        self.assert_left_alone(self.refresh("refresh-test-branches.sh"), "test/x", sha, "CHANGELOG.md could not be read")


if __name__ == "__main__":
    unittest.main()
