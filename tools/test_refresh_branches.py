#!/usr/bin/env python3
"""Tests of tools/refresh-test-branches.sh with a real temporary git repo and stubbed gh.

Run: python3 -I -m unittest discover -s tools -p "test_*.py"
"""

import os
import stat
import subprocess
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


if __name__ == "__main__":
    unittest.main()
