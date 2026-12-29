"""Offline tests for tools/prepare_device.py: python3 -I -m unittest discover -s tools -p 'test_prepare_device.py'"""

from __future__ import annotations

import contextlib
import io
import json
import os
import stat
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import device_queue  # noqa: E402
import prepare_device  # noqa: E402

MAIN_SHA = "a" * 40
OTHER_SHA = "b" * 40
GEN_USB = "1532:00c1"
SIBLING_USB = "320f:5055"
KNOWN_USB = "1532:00b6"
RECEIVER_USB = "046d:c547"

DEVICES = [
    {
        "brand": "Razer",
        "name": "Viper V3 Pro (Wired)",
        "kind": "mouse",
        "level": "supported",
        "usb_ids": [KNOWN_USB],
    },
    {
        "brand": "Logitech",
        "name": "LIGHTSPEED Receiver",
        "kind": "receiver",
        "level": "supported",
        "usb_ids": [RECEIVER_USB],
    },
]

UPSTREAM = {
    "openrazer": [GEN_USB],
}


def make_request_issue(
    number: int,
    usb: str,
    model: str = "Razer Viper V3 Pro Wireless",
    *,
    typed_usb: str | None = None,
    state: str = "open",
    locked: bool = False,
    labels: list[str] | None = None,
    saw_extra: str = "",
    block: dict | None = None,
    body_override: str | None = None,
) -> dict:
    typed = usb if typed_usb is None else typed_usb
    saw_lines = [
        "PeriHub 0.9.8 on Windows 11",
        f"Device: {model}",
        f"USB ID: {usb}",
    ]
    if saw_extra:
        saw_lines.append(saw_extra)
    saw = "\n".join(saw_lines)
    body = (
        body_override
        if body_override is not None
        else (
            f"### Device model\n\n{model}\n\n"
            f"### USB ID (vendor:product)\n\n{typed}\n\n"
            f"### What PeriHub saw\n\n```\n{saw}\n```\n"
        )
    )
    if block is not None:
        body = f"<!-- perihub:report {json.dumps(block)} -->\n\n" + body
    return {
        "number": number,
        "state": state,
        "locked": locked,
        "title": f"[Device request] {model}",
        "body": body,
        "labels": [{"name": name} for name in (labels if labels is not None else ["device request"])],
        "user": {"login": "reporter", "type": "User"},
        "author_association": "NONE",
        "html_url": f"https://github.com/hex-dump/perihub/issues/{number}",
    }


def make_sibling_issue(number: int, usb: str = SIBLING_USB, model: str = "Redragon K552 RGB", **kwargs) -> dict:
    saw_extra = (
        "HID collections:\n"
        "  interface 1, usage page ff1c, usage 0001\n"
        "Report descriptors (lengths in bytes, with the id byte):\n"
        "  interface 1, 64 bytes: usage page ff1c, usage 0001: id 04 (in 64, out 64)"
    )
    return make_request_issue(number, usb, model=model, saw_extra=saw_extra, **kwargs)


def make_test_report_issue(number: int, usb: str = GEN_USB, model: str = "Razer Viper V3 Pro") -> dict:
    body = (
        "### What PeriHub saw\n\n```\n"
        "PeriHub 0.9.8 on Windows 11\n"
        f"Mouse: {model}, USB ID {usb}\n"
        "```\n"
    )
    return {
        "number": number,
        "state": "open",
        "title": f"[Test report] {model}",
        "body": body,
        "labels": [{"name": "test report"}],
        "user": {"login": "tester", "type": "User"},
        "author_association": "NONE",
        "html_url": f"https://github.com/hex-dump/perihub/issues/{number}",
    }


def make_fake_gh_runner(
    *,
    issues: list[dict] | None = None,
    comments: list[dict] | None = None,
    prs: list[dict] | None = None,
    test_branches: list[str] | None = None,
    remote_main_sha: str = MAIN_SHA,
    calls: list[list[str]] | None = None,
):
    issue_list = issues or []
    comment_list = comments or []
    pr_list = prs or []
    branch_list = test_branches or []

    def runner(args: list[str]) -> str:
        if calls is not None:
            calls.append(list(args))
        joined = " ".join(args)
        if "issues?state=all" in joined:
            return "\n".join(json.dumps(i) for i in issue_list) + ("\n" if issue_list else "")
        if "issues/comments" in joined:
            return "\n".join(json.dumps(c) for c in comment_list) + ("\n" if comment_list else "")
        if "pulls?state=open" in joined:
            return "\n".join(json.dumps(p) for p in pr_list) + ("\n" if pr_list else "")
        if "git/matching-refs/heads/test/" in joined:
            return "\n".join(f"refs/heads/{b.removeprefix('refs/heads/')}" for b in branch_list) + (
                "\n" if branch_list else ""
            )
        if "git/ref/heads/main" in joined:
            return f"{remote_main_sha}\n"
        raise AssertionError(f"unexpected gh call: {args}")

    return runner


def make_fake_git_runner(
    *,
    origin_url: str = "https://github.com/hex-dump/perihub.git",
    dirty_status: str = "",
    head_sha: str = MAIN_SHA,
    origin_main_sha: str = MAIN_SHA,
    is_ancestor: bool = True,
    is_repo: bool = True,
):
    def runner(cmd: list[str], cwd: Path) -> subprocess.CompletedProcess:
        assert cmd[0] == "git", f"unexpected command: {cmd}"
        sub = cmd[1:]
        if sub == ["rev-parse", "--show-toplevel"]:
            return subprocess.CompletedProcess(cmd, 0 if is_repo else 128, str(cwd) + "\n" if is_repo else "", "")
        if sub == ["remote", "get-url", "origin"]:
            if not origin_url:
                return subprocess.CompletedProcess(cmd, 2, "", "error: No such remote 'origin'\n")
            return subprocess.CompletedProcess(cmd, 0, origin_url + "\n", "")
        if sub == ["status", "--porcelain", "--untracked-files=no"]:
            return subprocess.CompletedProcess(cmd, 0, dirty_status, "")
        if sub == ["rev-parse", "--verify", "HEAD"]:
            return subprocess.CompletedProcess(cmd, 0, head_sha + "\n", "")
        if sub == ["rev-parse", "--verify", "refs/remotes/origin/main"]:
            if not origin_main_sha:
                return subprocess.CompletedProcess(cmd, 128, "", "fatal: Needed a single revision\n")
            return subprocess.CompletedProcess(cmd, 0, origin_main_sha + "\n", "")
        if sub == ["merge-base", "--is-ancestor", "refs/remotes/origin/main", "HEAD"]:
            return subprocess.CompletedProcess(cmd, 0 if is_ancestor else 1, "", "")
        raise AssertionError(f"unexpected git call: {cmd}")

    return runner


class PrepareDeviceTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory(prefix="test-prepare-device-")
        self.tmp_path = Path(self._tmp.name)
        self.repo = self.tmp_path / "repo"
        (self.repo / "tools").mkdir(parents=True)
        (self.repo / "tools" / "auto_add.py").write_text("# stub\n", encoding="utf-8")
        self.patch_path = self.tmp_path / "out.patch"

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def _run_prepare(
        self,
        issue_raw: str,
        *,
        issues: list[dict],
        comments: list[dict] | None = None,
        prs: list[dict] | None = None,
        test_branches: list[str] | None = None,
        remote_main_sha: str = MAIN_SHA,
        git_kwargs: dict | None = None,
        auto_add_runner=None,
        patch_raw: str | Path | None = None,
        devices: list[dict] | None = None,
        upstream: dict[str, list[str]] | None = None,
        gh_calls: list[list[str]] | None = None,
    ) -> dict:
        reader = device_queue.GitHubReader(
            repo=prepare_device.EXPECTED_REPO,
            runner=make_fake_gh_runner(
                issues=issues,
                comments=comments,
                prs=prs,
                test_branches=test_branches,
                remote_main_sha=remote_main_sha,
                calls=gh_calls,
            ),
        )
        git_runner = make_fake_git_runner(**(git_kwargs or {}))
        if auto_add_runner is None:
            def auto_add_runner(cmd, cwd):
                raise AssertionError(f"auto_add.py must not be invoked for blocked request: {cmd}")

        return prepare_device.prepare_device(
            issue_raw,
            self.patch_path if patch_raw is None else patch_raw,
            repo=self.repo,
            reader=reader,
            devices=DEVICES if devices is None else devices,
            upstream=UPSTREAM if upstream is None else upstream,
            git_runner=git_runner,
            auto_add_runner=auto_add_runner,
        )

    def test_accepts_generator_request_and_passes_pinned_temp_src(self) -> None:
        issue = make_request_issue(42, GEN_USB)
        seen: dict = {}

        def fake_auto_add(cmd: list[str], cwd: Path) -> subprocess.CompletedProcess:
            seen["cmd"] = list(cmd)
            seen["cwd"] = cwd
            src_idx = cmd.index("--src") + 1
            seen["src_path"] = Path(cmd[src_idx])
            seen["src_parent_exists_during_run"] = seen["src_path"].parent.is_dir()
            patch_idx = cmd.index("--patch") + 1
            Path(cmd[patch_idx]).write_text("diff --git a/x b/x\n", encoding="utf-8")
            payload = {"branch": "test/auto-dry-run-1532-00c1", "name": "Razer Viper V3 Pro", "usb": GEN_USB, "commit": "c" * 40}
            return subprocess.CompletedProcess(cmd, 0, json.dumps(payload) + "\n", "")

        rel_patch = Path(os.path.relpath(self.patch_path, Path.cwd()))
        result = self._run_prepare("42", issues=[issue], auto_add_runner=fake_auto_add, patch_raw=rel_patch)

        self.assertEqual(result["issue"], 42)
        self.assertEqual(result["usb"], GEN_USB)
        self.assertEqual(result["mode"], "generator")
        self.assertEqual(result["patch"], os.path.abspath(self.patch_path))
        self.assertEqual(seen["cwd"], self.repo)

        cmd = seen["cmd"]
        self.assertEqual(cmd[:7], [
            sys.executable,
            "-I",
            str(self.repo / "tools" / "auto_add.py"),
            GEN_USB,
            "42",
            "--dry-run",
            "--patch",
        ])
        self.assertEqual(cmd[7], os.path.abspath(self.patch_path))
        self.assertIn("--src", cmd)
        self.assertNotIn("--request", cmd)
        self.assertNotIn("--keep", cmd)
        self.assertNotIn("--skip-checks", cmd)
        self.assertTrue(seen["src_parent_exists_during_run"])
        self.assertFalse(seen["src_path"].parent.exists())

    def test_accepts_sibling_request_with_private_temp_request_file(self) -> None:
        issue = make_sibling_issue(77, SIBLING_USB)
        seen: dict = {}

        def fake_auto_add(cmd: list[str], cwd: Path) -> subprocess.CompletedProcess:
            seen["cmd"] = list(cmd)
            req_path = Path(cmd[cmd.index("--request") + 1])
            seen["req_path"] = req_path
            seen["req_mode"] = stat.S_IMODE(req_path.stat().st_mode)
            seen["req_data"] = json.loads(req_path.read_text(encoding="utf-8"))
            Path(cmd[cmd.index("--patch") + 1]).write_text("diff --git a/d b/d\n", encoding="utf-8")
            payload = {"branch": "test/auto-dry-run-320f-5055", "name": "EVision Redragon K552 RGB", "usb": SIBLING_USB, "commit": "d" * 40}
            return subprocess.CompletedProcess(cmd, 0, json.dumps(payload) + "\n", "")

        result = self._run_prepare("77", issues=[issue], auto_add_runner=fake_auto_add)

        self.assertEqual(result["mode"], "sibling")
        self.assertEqual(result["usb"], SIBLING_USB)
        self.assertNotIn("--src", seen["cmd"])
        self.assertNotIn("--keep", seen["cmd"])
        self.assertNotIn("--skip-checks", seen["cmd"])
        self.assertEqual(seen["req_mode"], 0o600)
        self.assertEqual(seen["req_data"]["number"], 77)
        self.assertEqual(seen["req_data"]["body"], issue["body"])
        self.assertFalse(seen["req_path"].exists())

    def test_rejects_receiver_and_shared_usb_from_closed_evidence(self) -> None:
        # Known receiver USB ID
        receiver_issue = make_request_issue(10, RECEIVER_USB, model="Logitech Receiver")
        with self.assertRaisesRegex(prepare_device.Blocked, "receiver"):
            self._run_prepare("10", issues=[receiver_issue])

        # Shared USB ID with a distinct model in a CLOSED issue (evidence includes closed issues)
        open_issue = make_request_issue(42, GEN_USB, model="Razer Viper V3 Pro")
        closed_other = make_request_issue(11, GEN_USB, model="Razer DeathAdder V4", state="closed")
        with self.assertRaisesRegex(prepare_device.Blocked, "ambiguous|shared"):
            self._run_prepare("42", issues=[open_issue, closed_other])

        # Shared chip-maker USB ID across a CLOSED sibling issue
        open_sibling = make_sibling_issue(77, SIBLING_USB, model="Redragon K552 RGB")
        closed_sibling = make_sibling_issue(12, SIBLING_USB, model="Redragon K552 RGB", state="closed")
        with self.assertRaisesRegex(prepare_device.Blocked, "ambiguous|shared"):
            self._run_prepare("77", issues=[open_sibling, closed_sibling])

    def test_rejects_already_known_device(self) -> None:
        issue = make_request_issue(43, KNOWN_USB, model="Razer Viper V3 Pro Wired")
        with self.assertRaisesRegex(prepare_device.Blocked, "already-known"):
            self._run_prepare("43", issues=[issue])

    def test_rejects_waiting_for_reporter_even_if_auto_addable(self) -> None:
        issue = make_request_issue(44, GEN_USB, labels=["device request", "waiting for reporter"])
        with self.assertRaisesRegex(prepare_device.Blocked, "waiting for reporter"):
            self._run_prepare("44", issues=[issue])

    def test_rejects_duplicate_open_requests_for_both_first_and_second(self) -> None:
        first = make_request_issue(45, GEN_USB, model="Razer Viper V3 Pro")
        second = make_request_issue(46, GEN_USB, model="Razer Viper V3 Pro")
        with self.assertRaisesRegex(prepare_device.Blocked, "not unique|related"):
            self._run_prepare("45", issues=[first, second])
        with self.assertRaisesRegex(prepare_device.Blocked, "related"):
            self._run_prepare("46", issues=[first, second])

    def test_rejects_test_report_and_closed_issue(self) -> None:
        test_issue = make_test_report_issue(47, GEN_USB)
        with self.assertRaisesRegex(prepare_device.Blocked, "test report"):
            self._run_prepare("47", issues=[test_issue])

        closed_issue = make_request_issue(48, GEN_USB, state="closed")
        with self.assertRaisesRegex(prepare_device.Blocked, "not open"):
            self._run_prepare("48", issues=[closed_issue])

    def test_rejects_conflicting_typed_and_reported_ids(self) -> None:
        conflict = make_request_issue(49, GEN_USB, typed_usb="1532:00c2")
        with self.assertRaisesRegex(prepare_device.Blocked, "conflicting"):
            self._run_prepare("49", issues=[conflict])

        block_conflict = make_request_issue(
            50,
            GEN_USB,
            block={"v": 1, "form": "request", "usb": "1532:00c9", "name": "Razer Viper V3 Pro"},
        )
        with self.assertRaisesRegex(prepare_device.Blocked, "conflicting"):
            self._run_prepare("50", issues=[block_conflict])

    def test_rejects_unrelated_current_repo_without_echoing_remote_url(self) -> None:
        issue = make_request_issue(51, GEN_USB)
        secret = "ghp_supersecret123456"
        for bad_url in (
            f"https://{secret}@github.com/someone-else/perihub.git",
            f"https://user:{secret}@gitlab.com/hex-dump/perihub.git",
            "",
        ):
            with self.subTest(bad_url=bad_url):
                with self.assertRaisesRegex(prepare_device.Blocked, "origin") as cm:
                    self._run_prepare("51", issues=[issue], git_kwargs={"origin_url": bad_url})
                msg = str(cm.exception)
                self.assertNotIn(secret, msg)
                if bad_url:
                    self.assertNotIn(bad_url, msg)

    def test_rejects_dirty_tracked_checkout_and_stale_or_diverged_origin_main(self) -> None:
        issue = make_request_issue(52, GEN_USB)

        with self.assertRaisesRegex(prepare_device.Blocked, "uncommitted tracked changes"):
            self._run_prepare("52", issues=[issue], git_kwargs={"dirty_status": " M tools/auto_add.py\n"})

        with self.assertRaisesRegex(prepare_device.Blocked, "not based on origin/main"):
            self._run_prepare("52", issues=[issue], git_kwargs={"is_ancestor": False})

        with self.assertRaisesRegex(prepare_device.Blocked, "current GitHub main"):
            self._run_prepare("52", issues=[issue], remote_main_sha=OTHER_SHA)

    def test_rejects_existing_test_branches_and_open_pr_references(self) -> None:
        issue = make_request_issue(53, GEN_USB)

        # Exact test/auto-VVVV-PPPP branch
        with self.assertRaisesRegex(prepare_device.Blocked, "branch"):
            self._run_prepare("53", issues=[issue], test_branches=["test/auto-1532-00c1"])

        # Manual test/* branch containing product ID
        with self.assertRaisesRegex(prepare_device.Blocked, "00c1"):
            self._run_prepare("53", issues=[issue], test_branches=["test/viper-00c1"])

        # test/auto branch referencing issue via open PR title
        pr_title = {
            "number": 900,
            "head": {"ref": "test/auto"},
            "title": "Add Razer Viper V3 Pro (#53)",
            "body": "",
            "html_url": "https://github.com/hex-dump/perihub/pull/900",
        }
        with self.assertRaisesRegex(prepare_device.Blocked, "PR #900"):
            self._run_prepare("53", issues=[issue], prs=[pr_title], test_branches=["test/auto"])

        # Open PR referencing issue in body
        pr_body = {
            "number": 901,
            "head": {"ref": "feature/viper"},
            "title": "Add wireless mouse",
            "body": "Test: #53\n",
            "html_url": "https://github.com/hex-dump/perihub/pull/901",
        }
        with self.assertRaisesRegex(prepare_device.Blocked, "PR #901"):
            self._run_prepare("53", issues=[issue], prs=[pr_body])

        # Open PR referencing USB ID in body
        pr_usb = {
            "number": 902,
            "head": {"ref": "feature/other"},
            "title": "Mouse support",
            "body": "Adds support for 1532:00c1",
            "html_url": "https://github.com/hex-dump/perihub/pull/902",
        }
        with self.assertRaisesRegex(prepare_device.Blocked, "PR #902"):
            self._run_prepare("53", issues=[issue], prs=[pr_usb])

    def test_fails_clearly_when_auto_add_fails_or_writes_no_patch(self) -> None:
        issue = make_request_issue(54, GEN_USB)

        def failing_runner(cmd, cwd):
            return subprocess.CompletedProcess(cmd, 1, "", "auto-add: checks failed\n")

        with self.assertRaisesRegex(prepare_device.Blocked, "auto_add.py failed"):
            self._run_prepare("54", issues=[issue], auto_add_runner=failing_runner)

        def skip_runner(cmd, cwd):
            return subprocess.CompletedProcess(cmd, 0, "", "auto-add: already known\n")

        with self.assertRaisesRegex(prepare_device.Blocked, "no result"):
            self._run_prepare("54", issues=[issue], auto_add_runner=skip_runner)

        def missing_patch_runner(cmd, cwd):
            payload = {"branch": "test/auto-dry-run-1532-00c1", "name": "Razer", "usb": GEN_USB, "commit": "e" * 40}
            return subprocess.CompletedProcess(cmd, 0, json.dumps(payload) + "\n", "")

        with self.assertRaisesRegex(prepare_device.Blocked, "non-empty patch"):
            self._run_prepare("54", issues=[issue], auto_add_runner=missing_patch_runner)

    def test_parses_final_non_empty_json_line_after_cargo_test_logs(self) -> None:
        issue = make_request_issue(55, GEN_USB)
        payload = {
            "branch": "test/auto-dry-run-1532-00c1",
            "name": "Razer Viper V3 Pro",
            "usb": GEN_USB,
            "commit": "f" * 40,
        }
        noisy_stdout = (
            "running 128 tests\n"
            "test peripheral::razer::tests::model_table ... ok\n"
            "test result: ok. 128 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n\n"
            + json.dumps(payload)
            + "\n\n   \n"
        )

        def noisy_runner(cmd, cwd):
            Path(cmd[cmd.index("--patch") + 1]).write_text("diff --git a/x b/x\n", encoding="utf-8")
            return subprocess.CompletedProcess(cmd, 0, noisy_stdout, "")

        result = self._run_prepare("55", issues=[issue], auto_add_runner=noisy_runner)
        self.assertEqual(result["usb"], GEN_USB)
        self.assertEqual(result["name"], "Razer Viper V3 Pro")

        # Logs without a final JSON line must be rejected.
        def logs_only_runner(cmd, cwd):
            Path(cmd[cmd.index("--patch") + 1]).write_text("diff --git a/x b/x\n", encoding="utf-8")
            return subprocess.CompletedProcess(cmd, 0, "running 1 test\ntest result: ok.\n", "")

        with self.assertRaisesRegex(prepare_device.Blocked, "not valid JSON"):
            self._run_prepare("55", issues=[issue], auto_add_runner=logs_only_runner, patch_raw=self.tmp_path / "p2.patch")

        # Final JSON missing required commit SHA must be rejected.
        def bad_payload_runner(cmd, cwd):
            Path(cmd[cmd.index("--patch") + 1]).write_text("diff --git a/x b/x\n", encoding="utf-8")
            bad = {"branch": "test/auto-dry-run-1532-00c1", "name": "Razer", "usb": GEN_USB, "commit": "not-a-sha"}
            return subprocess.CompletedProcess(cmd, 0, "running 1 test\n" + json.dumps(bad) + "\n", "")

        with self.assertRaisesRegex(prepare_device.Blocked, "commit SHA"):
            self._run_prepare("55", issues=[issue], auto_add_runner=bad_payload_runner, patch_raw=self.tmp_path / "p3.patch")

    def test_validate_patch_path_rejects_existing_and_dangling_symlinks_without_resolving_leaf(self) -> None:
        existing_file = self.tmp_path / "existing.patch"
        existing_file.write_text("already here\n", encoding="utf-8")
        with self.assertRaisesRegex(prepare_device.Blocked, "already exists"):
            prepare_device.validate_patch_path(existing_file)

        existing_dir = self.tmp_path / "patch-dir"
        existing_dir.mkdir()
        with self.assertRaisesRegex(prepare_device.Blocked, "already exists"):
            prepare_device.validate_patch_path(existing_dir)

        with self.assertRaisesRegex(prepare_device.Blocked, "directory does not exist"):
            prepare_device.validate_patch_path(self.tmp_path / "missing-dir" / "out.patch")

        live_link = self.tmp_path / "live-link.patch"
        live_link.symlink_to(existing_file)
        with self.assertRaisesRegex(prepare_device.Blocked, "already exists"):
            prepare_device.validate_patch_path(live_link)

        dangling_link = self.tmp_path / "dangling-link.patch"
        dangling_link.symlink_to(self.tmp_path / "does-not-exist.patch")
        with self.assertRaisesRegex(prepare_device.Blocked, "already exists"):
            prepare_device.validate_patch_path(dangling_link)

    def test_blocks_duplicate_locked_closed_waiting_and_test_report_before_expensive_fetches(self) -> None:
        cases = [
            ("duplicate label", make_request_issue(60, GEN_USB, labels=["device request", "duplicate"]), "duplicate"),
            ("locked issue", make_request_issue(61, GEN_USB, locked=True), "locked"),
            ("closed issue", make_request_issue(62, GEN_USB, state="closed"), "not open"),
            ("waiting label", make_request_issue(63, GEN_USB, labels=["device request", "waiting for reporter"]), "waiting for reporter"),
            ("test report", make_test_report_issue(64, GEN_USB), "test report"),
        ]
        for label, issue, pattern in cases:
            with self.subTest(case=label):
                calls: list[list[str]] = []
                with self.assertRaisesRegex(prepare_device.Blocked, pattern):
                    self._run_prepare(str(issue["number"]), issues=[issue], gh_calls=calls)
                joined_calls = [" ".join(c) for c in calls]
                self.assertFalse(any("issues/comments" in c for c in joined_calls), joined_calls)
                self.assertFalse(any("pulls?state=open" in c for c in joined_calls), joined_calls)
                self.assertFalse(any("git/matching-refs/heads/test/" in c for c in joined_calls), joined_calls)

    def test_cli_validation_rejects_bad_issue_and_disallowed_flags(self) -> None:
        for bad in ("0", "-5", "#42", "abc", "1234567"):
            with self.subTest(bad=bad):
                with self.assertRaises(prepare_device.Blocked):
                    prepare_device.validate_issue_arg(bad)

        for disallowed in ("--keep", "--skip-checks"):
            with self.subTest(disallowed=disallowed):
                err = io.StringIO()
                with contextlib.redirect_stderr(err), self.assertRaises(SystemExit) as cm:
                    prepare_device.parse_args(["42", "--patch", str(self.patch_path), disallowed])
                self.assertEqual(cm.exception.code, 2)

        # CLI isolated mode (-I) smoke check: rejects invalid issue with exit 1 and does not import device_intake
        tools_dir = Path(__file__).resolve().parent
        proc = subprocess.run(
            [sys.executable, "-I", str(tools_dir / "prepare_device.py"), "not-a-num", "--patch", str(self.patch_path)],
            capture_output=True,
            text=True,
        )
        self.assertEqual(proc.returncode, 1)
        self.assertIn("invalid issue number", proc.stderr)
        import_check = subprocess.run(
            [
                sys.executable,
                "-I",
                "-c",
                f"import sys; sys.path.insert(0, {str(tools_dir)!r}); import prepare_device; assert 'device_intake' not in sys.modules",
            ],
            capture_output=True,
            text=True,
        )
        self.assertEqual(import_check.returncode, 0, import_check.stderr)


if __name__ == "__main__":
    unittest.main()
