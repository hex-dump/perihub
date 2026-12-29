"""Tests for tools/notify.py: python3 -I -m unittest discover -s tools -p 'test_*.py'"""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import notify  # noqa: E402

S1, S2 = "a" * 40, "b" * 40


def comment(cid, login, body):
    return {"id": cid, "user": {"login": login}, "body": body, "created_at": "2000-01-01T00:00:00Z"}


class Trailers(unittest.TestCase):
    def test_only_test_lines(self):
        self.assertEqual(notify.trailers("fix\n\nTest: #30\nTests: #4, #5\nas in #99\n"), [30, 4, 5])


class Git(unittest.TestCase):
    def run_git(self, *a):
        return subprocess.run(["git", "-C", self.d, "-c", "user.name=t", "-c", "user.email=t@t", *a],
                              capture_output=True, text=True, check=True).stdout.strip()

    def commit(self, msg):
        self.run_git("commit", "--allow-empty", "-q", "-m", msg)
        return self.run_git("rev-parse", "HEAD")

    def test_new_commits_skip_other_branches(self):
        with tempfile.TemporaryDirectory() as self.d:
            self.run_git("init", "-q", "-b", "main")
            self.commit("base")
            self.run_git("update-ref", "refs/remotes/origin/main", "HEAD")
            self.run_git("checkout", "-q", "-b", "lights")
            self.commit("lights\n\nTest: #30")
            self.run_git("update-ref", "refs/remotes/origin/test/lights", "HEAD")
            self.run_git("checkout", "-q", "-b", "usb", "main")
            before = self.commit("usb\n\nTest: #31")
            self.run_git("merge", "-q", "--no-edit", "lights")
            after = self.run_git("rev-parse", "HEAD")
            self.run_git("update-ref", "refs/remotes/origin/test/usb", "HEAD")
            cwd = os.getcwd()
            os.chdir(self.d)
            self.addCleanup(os.chdir, cwd)
            with mock.patch.object(notify, "git", lambda *a: self.run_git(*a) + "\n"), \
                 mock.patch.object(notify, "is_ancestor", lambda *a: True):
                log = notify.new_commits(after, "origin/main", before, "test/usb")
                self.assertEqual(notify.trailers(log), [])
                # a new branch: its own commit counts, the merged branch's does not
                log = notify.new_commits(after, "origin/main", "0" * 40, "test/usb")
                self.assertEqual(notify.trailers(log), [31])


    def test_a_dispatched_build_of_an_auto_add_branch_names_its_issue(self):
        # A run started by hand (workflow_dispatch) has no "before" commit: the commits of the branch that are
        # not on main count, which is the one commit tools/auto_add.py makes.
        with tempfile.TemporaryDirectory() as self.d:
            self.run_git("init", "-q", "-b", "main")
            self.commit("base")
            self.run_git("update-ref", "refs/remotes/origin/main", "HEAD")
            self.run_git("checkout", "-q", "-b", "test/auto-1532-00c1")
            tip = self.commit("Razer Viper V3 Pro (Wireless) (1532:00c1), added automatically\n\nTest: #85")
            cwd = os.getcwd()
            os.chdir(self.d)
            self.addCleanup(os.chdir, cwd)
            with mock.patch.object(notify, "git", lambda *a: self.run_git(*a) + "\n"):
                log = notify.new_commits(tip, "origin/main", "", "test/auto-1532-00c1")
            self.assertEqual(notify.trailers(log), [85])


class Testbuild(unittest.TestCase):
    def run_tb(self, comments, branch="test/x", log="Test: #30"):
        calls = []
        with mock.patch.object(notify, "git", lambda *a: "2026-01-01T00:00:00+00:00" if a[0] == "show" else S2), \
             mock.patch.object(notify, "new_commits", lambda *a: log), \
             mock.patch.object(notify, "open_issue", lambda n: True), \
             mock.patch.object(notify, "api", lambda p: comments), \
             mock.patch.object(notify, "gh", lambda *a: calls.append(a) or ""):
            notify.testbuild(S2, "https://x/actions/runs/9", "9", "origin/main", True, "", branch)
        return calls

    def test_posts_then_deletes_own_same_branch_and_legacy(self):
        mk = notify.TESTBUILD_MARK
        comments = [
            comment(1, "github-actions[bot]", f"{mk}:test/x:{S1} -->"),
            comment(2, "github-actions[bot]", f"{mk}:{S1} -->"),
            comment(3, "github-actions[bot]", f"{mk}:test/other:{S1} -->"),
            comment(4, "someone", f"{mk}:test/x:{S1} -->"),
            comment(5, "github-actions[bot]", "hello"),
        ]
        calls = self.run_tb(comments)
        self.assertEqual(calls[0][:3], ("issue", "comment", "30"))
        body = calls[0][-1]
        self.assertIn(f"{mk}:test/x:{S2} -->", body)
        self.assertIn("Settings -> Try a test build", body)
        self.assertIn("#30", body)
        self.assertIn(notify.TEST_BUILDS_URL, body)
        self.assertIn("https://x/actions/runs/9", body)
        self.assertEqual([c[-1].split("/")[-1] for c in calls[1:]], ["1", "2"])

    def test_same_run_is_not_repeated(self):
        self.assertEqual(self.run_tb([comment(1, "github-actions[bot]", "https://x/actions/runs/9")]), [])



class ReopenAfterNoAnswer(unittest.TestCase):
    """An issue tools/remind.py closed for want of an answer opens again when its author answers."""

    def run_waiting(self, state, labels, who):
        import json as _json
        import tempfile
        from unittest import mock

        event = {
            "issue": {"number": 7, "state": state, "user": {"login": "tester"}, "labels": [{"name": n} for n in labels]},
            "comment": {"user": {"login": who, "type": "User"}, "body": "Here it is."},
        }
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            _json.dump(event, f)
        calls = []
        with mock.patch.object(notify, "gh", side_effect=lambda *a: calls.append(a) or ""):
            notify.waiting(f.name, True)
        return calls

    def test_the_author_s_answer_reopens_it(self):
        calls = self.run_waiting("closed", ["device request", "no answer", "waiting for reporter"], "tester")
        self.assertEqual(calls[0], ("issue", "reopen", "7", "--repo", notify.REPO))
        self.assertIn("no answer", calls[1])
        self.assertIn("waiting for reporter", calls[1])

    def test_nobody_else_and_no_other_closed_issue(self):
        self.assertFalse(any(c[:2] == ("issue", "reopen") for c in self.run_waiting("closed", ["no answer"], "someone")))
        self.assertFalse(any(c[:2] == ("issue", "reopen") for c in self.run_waiting("closed", ["device request"], "tester")))


class IncomingReportComments(unittest.TestCase):
    """Structured PeriHub report comments on closed and open device issues."""

    @staticmethod
    def make_block(**overrides):
        import json as _json

        data = {
            "v": 1,
            "form": "test",
            "usb": "1532:00c1",
            "receiver": None,
            "slot": None,
            "kind": "mouse",
            "brand": "Razer",
            "name": "Razer Viper V3 Pro (Wireless)",
            "connection": "usb",
            "version": "0.12.0",
            "build": None,
            "os": "Linux",
            "answers": {"name": "yes", "dpi": "yes"},
            "checks": {"read": "passed"},
        }
        data.update(overrides)
        return "<!-- perihub:report\n" + _json.dumps(data) + "\n-->"

    @classmethod
    def valid_report(cls, **block_overrides):
        usb = block_overrides.get("usb", "1532:00c1")
        name = block_overrides.get("name", "Razer Viper V3 Pro (Wireless)")
        return (
            f"PeriHub 0.12.0 on linux x86_64\n"
            f"Device: {name} (mouse), USB ID {usb}\n"
            f"Firmware: 1.02.03\n"
            f"DPI levels: 800 / 1600\n\n"
            f"{cls.make_block(**block_overrides)}"
        )

    def run_event(self, issue_overrides=None, comment_overrides=None):
        import json as _json

        issue = {
            "number": 42,
            "state": "closed",
            "locked": False,
            "title": "Device request: Razer Viper V3 Pro (1532:00c1)",
            "body": "### Brand\nRazer\n\n### USB ID (vendor:product)\n1532:00c1\n",
            "user": {"login": "original-reporter"},
            "labels": [{"name": "device request"}, {"name": "brand: Razer"}],
        }
        if issue_overrides:
            issue.update(issue_overrides)
        comment_obj = {
            "user": {"login": "second-user", "type": "User"},
            "body": self.valid_report(),
        }
        if comment_overrides:
            comment_obj.update(comment_overrides)

        event = {"issue": issue, "comment": comment_obj}
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False) as f:
            _json.dump(event, f)
            path = f.name
        self.addCleanup(lambda: os.path.exists(path) and os.unlink(path))
        calls = []
        with mock.patch.object(notify, "gh", side_effect=lambda *a: calls.append(a) or ""):
            notify.waiting(path, True)
        return calls

    def test_closed_matching_report_from_another_user_reopens_and_flags_review(self):
        calls = self.run_event()
        self.assertEqual(calls[0], ("issue", "reopen", "42", "--repo", notify.REPO))
        self.assertEqual(calls[1][:3], ("label", "create", notify.NEEDS_MAINTAINER))
        self.assertEqual(calls[2], ("issue", "edit", "42", "--repo", notify.REPO, "--add-label", notify.NEEDS_MAINTAINER))

    def test_closed_no_answer_matching_report_from_another_user_keeps_waiting(self):
        calls = self.run_event(
            issue_overrides={
                "labels": [
                    {"name": "device request"},
                    {"name": "no answer"},
                    {"name": "waiting for reporter"},
                ],
            },
        )
        self.assertEqual(calls[0], ("issue", "reopen", "42", "--repo", notify.REPO))
        edit = calls[-1]
        self.assertIn("--add-label", edit)
        self.assertIn(notify.NEEDS_MAINTAINER, edit)
        self.assertIn("--remove-label", edit)
        self.assertIn(notify.NO_ANSWER, edit)
        self.assertNotIn(notify.WAITING, edit)

    def test_closed_wireless_device_behind_shared_receiver_matches_by_wireless_id(self):
        body = (
            "PeriHub 0.12.0 on linux x86_64\n"
            "Mouse: G903 HERO\n"
            "Connection: LIGHTSPEED receiver 046d:c539, slot 1, wireless id 4087\n"
            "Firmware: 1.0.0\n\n"
            + self.make_block(
                usb="046d:4087",
                receiver="046d:c539",
                slot=1,
                brand="Logitech",
                name="G903 HERO",
                connection="receiver",
            )
        )
        calls = self.run_event(
            issue_overrides={
                "title": "Logitech G903 HERO",
                "body": "PeriHub 0.11.0 on windows x86_64\nMouse: G903 HERO\nConnection: LIGHTSPEED receiver 046d:c539, slot 1, wireless id 4087\n",
                "labels": [{"name": "test report"}, {"name": "brand: Logitech"}],
            },
            comment_overrides={"body": body},
        )
        self.assertEqual(calls[0], ("issue", "reopen", "42", "--repo", notify.REPO))
        self.assertIn(notify.NEEDS_MAINTAINER, calls[-1])

    def test_closed_exclusions_locked_wontfix_duplicate_nonreport_bot_pr(self):
        # Locked
        self.assertEqual(self.run_event(issue_overrides={"locked": True}), [])
        # Wontfix
        self.assertEqual(
            self.run_event(issue_overrides={"labels": [{"name": "device request"}, {"name": "wontfix"}]}),
            [],
        )
        # Duplicate label
        self.assertEqual(
            self.run_event(issue_overrides={"labels": [{"name": "device request"}, {"name": "duplicate"}]}),
            [],
        )
        # Duplicate state_reason
        self.assertEqual(self.run_event(issue_overrides={"state_reason": "duplicate"}), [])
        # Non-report issue
        self.assertEqual(self.run_event(issue_overrides={"labels": [{"name": "bug"}]}), [])
        # Bot comment (no bot loops)
        self.assertEqual(
            self.run_event(comment_overrides={"user": {"login": "github-actions[bot]", "type": "Bot"}}),
            [],
        )
        # Pull request
        self.assertEqual(self.run_event(issue_overrides={"pull_request": {"url": "https://example/pr/42"}}), [])

    def test_rejects_invalid_schema_nonsubstantive_ambiguous_or_conflicting_reports(self):
        # Bare block without substantive report text
        self.assertEqual(self.run_event(comment_overrides={"body": self.make_block()}), [])
        # Invalid schema (bad version / bool version / invalid answer value)
        self.assertEqual(self.run_event(comment_overrides={"body": self.valid_report(v=2)}), [])
        self.assertEqual(self.run_event(comment_overrides={"body": self.valid_report(v=True)}), [])
        self.assertEqual(self.run_event(comment_overrides={"body": self.valid_report(answers={"dpi": "maybe"})}), [])
        for bad in ({"form": []}, {"answers": {"dpi": {}}}, {"kind": {}}):
            self.assertEqual(self.run_event(comment_overrides={"body": self.valid_report(**bad)}), [])
        # Conflicting USB ID between block and comment text
        mismatch_text = (
            "PeriHub 0.12.0 on linux x86_64\n"
            "Device: Razer Viper V3 Pro (mouse), USB ID 1532:00b7\n"
            "Firmware: 1.02.03\n\n"
            + self.make_block(usb="1532:00c1")
        )
        self.assertEqual(self.run_event(comment_overrides={"body": mismatch_text}), [])
        # Different USB ID than parent
        self.assertEqual(self.run_event(comment_overrides={"body": self.valid_report(usb="1532:00b7")}), [])
        # Ambiguous shared receiver ID
        rx_body = (
            "PeriHub 0.12.0 on linux x86_64\n"
            "Device: Logitech G903 HERO (mouse), USB ID 046d:c539\n"
            "Firmware: 1.0.0\n\n"
            + self.make_block(usb="046d:c539", receiver="046d:c539", brand="Logitech", name="G903 HERO")
        )
        self.assertEqual(
            self.run_event(
                issue_overrides={
                    "title": "Logitech G903 HERO (046d:c539)",
                    "body": "### USB ID (vendor:product)\n046d:c539\n",
                },
                comment_overrides={"body": rx_body},
            ),
            [],
        )
        # Ambiguous parent with conflicting USB IDs
        self.assertEqual(
            self.run_event(
                issue_overrides={
                    "body": "### USB ID (vendor:product)\n1532:00c1 and 1532:00b7\n",
                },
            ),
            [],
        )
        # Same USB ID but conflicting model number (V2 vs V3)
        self.assertEqual(
            self.run_event(comment_overrides={"body": self.valid_report(name="Razer Viper V2 Pro")}),
            [],
        )
        # Same USB ID but generic model name with no model evidence
        self.assertEqual(
            self.run_event(comment_overrides={"body": self.valid_report(name="Gaming Mouse")}),
            [],
        )
        # Same USB ID but conflicting brand
        self.assertEqual(
            self.run_event(comment_overrides={"body": self.valid_report(brand="Logitech")}),
            [],
        )

    def test_open_issue_matching_report_from_another_user_flags_review_without_clearing_waiting(self):
        calls = self.run_event(
            issue_overrides={
                "state": "open",
                "labels": [{"name": "device request"}, {"name": notify.WAITING}],
            },
        )
        self.assertEqual(calls[0][:3], ("label", "create", notify.NEEDS_MAINTAINER))
        self.assertEqual(calls[1], ("issue", "edit", "42", "--repo", notify.REPO, "--add-label", notify.NEEDS_MAINTAINER))
        self.assertFalse(any("--remove-label" in c for c in calls))

    def test_open_issue_already_flagged_is_noop(self):
        calls = self.run_event(
            issue_overrides={
                "state": "open",
                "labels": [{"name": "device request"}, {"name": notify.NEEDS_MAINTAINER}],
            },
        )
        self.assertEqual(calls, [])

    def test_open_issue_reporter_matching_report_clears_waiting_and_flags_review(self):
        calls = self.run_event(
            issue_overrides={
                "state": "open",
                "labels": [{"name": "device request"}, {"name": notify.WAITING}],
            },
            comment_overrides={"user": {"login": "original-reporter", "type": "User"}},
        )
        self.assertEqual(calls[0][:3], ("label", "create", notify.NEEDS_MAINTAINER))
        self.assertEqual(
            calls[1],
            (
                "issue", "edit", "42", "--repo", notify.REPO,
                "--remove-label", notify.WAITING,
                "--add-label", notify.NEEDS_MAINTAINER,
            ),
        )

    def test_open_issue_plain_comment_from_another_user_is_ignored(self):
        calls = self.run_event(
            issue_overrides={
                "state": "open",
                "labels": [{"name": "device request"}, {"name": notify.WAITING}],
            },
            comment_overrides={"body": "I also have this mouse!"},
        )
        self.assertEqual(calls, [])


class ChangelogLinks(unittest.TestCase):
    def test_a_link_to_an_issue_of_this_repository_names_it(self):
        notes = "- **G903 HERO** ([#115](https://github.com/hex-dump/perihub/issues/115), [#22](https://github.com/hex-dump/perihub/issues/22)): format 4."
        self.assertEqual(list(notify.changelog_lines(notes)), [115, 22])

    def test_a_link_to_another_project_or_a_bare_number_does_not(self):
        notes = "- From [libratbag #774](https://github.com/libratbag/libratbag/issues/774) and PR #777."
        self.assertEqual(notify.changelog_lines(notes), {})

    def test_details_paragraphs_do_not_notify_incidental_issues(self):
        notes = (
            "- **Triage improved**\n"
            "  <details><summary>Details</summary>\n\n"
            "  Never says no docs (as [#80](https://github.com/hex-dump/perihub/issues/80) was).\n\n"
            "  </details>\n"
        )
        self.assertEqual(notify.changelog_lines(notes), {})

    def test_details_explicit_repo_issue_link_is_found_with_title_and_sentence(self):
        notes = (
            "- **Keyboard page**\n"
            "  <details><summary>Details</summary>\n\n"
            "  Clicking a key on the SteelSeries Apex 3 TKL in German no longer fails with `each_key_duplicate` "
            "([#597](https://github.com/hex-dump/perihub/issues/597)). Both key-group lists now key on their internal "
            "ids instead of translated labels, and German now labels the modifier group `Modifikatoren` instead of "
            "duplicating `Sondertasten`.\n\n"
            "  </details>\n"
        )
        found = notify.changelog_lines(notes)
        self.assertEqual(list(found), [597])
        self.assertEqual(
            found[597],
            ["Keyboard page: Clicking a key on the SteelSeries Apex 3 TKL in German no longer fails with each_key_duplicate (#597)."],
        )

    def test_details_ignores_bare_refs_and_other_project_issue_numbers_while_keeping_header_links(self):
        notes = (
            "- **Corsair SCIMITAR PRO RGB mouse (`1b1c:1b3e`), read-only** "
            "([#601](https://github.com/hex-dump/perihub/issues/601))\n"
            "  <details><summary>Details</summary>\n\n"
            "  Added from [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB) (GPL-2.0-or-later, issue #580 note) "
            "and identical to another model (#253), plus [external #774](https://github.com/libratbag/libratbag/issues/774).\n\n"
            "  </details>\n"
        )
        self.assertEqual(list(notify.changelog_lines(notes)), [601])

    def test_details_mismatched_label_and_url_number_is_ignored(self):
        notes = (
            "- **Fix**\n"
            "  <details><summary>Details</summary>\n\n"
            "  Something ([#12](https://github.com/hex-dump/perihub/issues/34)).\n\n"
            "  </details>\n"
        )
        self.assertEqual(notify.changelog_lines(notes), {})

    def test_details_link_with_issue_word_is_found(self):
        notes = (
            "- **Mouse page**\n"
            "  <details><summary>Details</summary>\n\n"
            "  Button order fixed ([issue #598](https://github.com/hex-dump/perihub/issues/598)).\n\n"
            "  </details>\n"
        )
        self.assertEqual(notify.changelog_lines(notes), {598: ["Mouse page: Button order fixed (issue #598)."]})


class ReleaseComments(unittest.TestCase):
    def test_quotes_all_matching_lines_and_skips_switch_hint_while_test_branch_active(self):
        notes = (
            "- **Fix A** ([#40](https://github.com/hex-dump/perihub/issues/40))\n"
            "- **Fix B** ([#40](https://github.com/hex-dump/perihub/issues/40))\n"
        )
        posted = []
        comments = [
            comment(1, "github-actions[bot]", f"{notify.TESTBUILD_MARK}:test/pro-kda:{S1} -->"),
        ]
        with mock.patch.object(notify, "previous_tag", lambda v: None), \
             mock.patch.object(notify, "open_issue", lambda n: True), \
             mock.patch.object(notify, "api", lambda p: comments), \
             mock.patch.object(notify, "active_test_issues", lambda: {40}), \
             mock.patch.object(notify, "post", lambda n, body, apply: posted.append((n, body))):
            notify.release("0.9.9", "https://example/v0.9.9", notes, True)
        self.assertEqual(len(posted), 1)
        body = posted[0][1]
        self.assertIn("> Fix A (#40)", body)
        self.assertIn("> Fix B (#40)", body)
        self.assertNotIn("switch to the release", body)


class ReleaseDeviceUpdates(unittest.TestCase):
    """Updating and closing open device issues (including twins by VID:PID) on release."""

    PREV = [
        {"brand": "Corsair", "name": "K70 RGB MK.2", "kind": "keyboard", "level": "read_only", "usb_ids": ["1b1c:1b49"]},
        {"brand": "SteelSeries", "name": "Apex 3 TKL", "kind": "keyboard", "level": "supported", "usb_ids": ["1038:1622"]},
        {"brand": "Logitech", "name": "LIGHTSPEED receiver", "kind": "receiver", "level": "read_only", "usb_ids": ["046d:c547"]},
        {"brand": "Logitech", "name": "G903 HERO", "kind": "mouse", "level": "experimental", "usb_ids": ["046d:c091"], "wireless_id": "4087"},
    ]
    CURR = [
        {"brand": "Corsair", "name": "K70 RGB MK.2", "kind": "keyboard", "level": "supported", "usb_ids": ["1b1c:1b49"]},
        {"brand": "Corsair", "name": "SCIMITAR PRO RGB", "kind": "mouse", "level": "read_only", "usb_ids": ["1b1c:1b3e"]},
        {"brand": "Logitech", "name": "G515 TKL", "kind": "keyboard", "level": "experimental", "usb_ids": ["046d:c358"]},
        {"brand": "SteelSeries", "name": "Apex 3 TKL", "kind": "keyboard", "level": "supported", "usb_ids": ["1038:1622"]},
        {"brand": "Logitech", "name": "LIGHTSPEED receiver", "kind": "receiver", "level": "read_only", "usb_ids": ["046d:c547"]},
        {"brand": "Logitech", "name": "G903 HERO", "kind": "mouse", "level": "supported", "usb_ids": ["046d:c091"], "wireless_id": "4087"},
    ]

    @staticmethod
    def issue(number, title, body, labels, *, locked=False, state="open", state_reason=None):
        return {
            "number": number,
            "title": title,
            "body": body,
            "state": state,
            "locked": locked,
            "state_reason": state_reason,
            "labels": [{"name": n} for n in labels],
        }

    def run_release(self, notes, issues, comments_by_issue=None, apply=True, prev=None, curr=None):
        comments_by_issue = comments_by_issue or {}
        gh_calls = []
        posted = []
        by_num = {i["number"]: i for i in issues}

        def fake_api(path):
            if "/comments" in path:
                num = int(path.split("/issues/")[1].split("/")[0])
                return comments_by_issue.get(num, [])
            if "labels=device%20request" in path:
                return [i for i in issues if any(l["name"] == "device request" for l in i["labels"])]
            if "labels=test%20report" in path:
                return [i for i in issues if any(l["name"] == "test report" for l in i["labels"])]
            raise AssertionError(f"Unexpected api path: {path}")

        def fake_gh(*args):
            gh_calls.append(args)
            return ""

        with mock.patch.object(notify, "previous_tag", lambda v: "v0.19.0"), \
             mock.patch.object(notify, "git", lambda *a: "2026-12-01T00:00:00+00:00" if a[0] == "log" else ""), \
             mock.patch.object(notify, "active_test_issues", lambda: set()), \
             mock.patch.object(notify, "fetch_issue", lambda n: by_num.get(n)), \
             mock.patch.object(notify, "open_issue", lambda n: bool(by_num.get(n) and by_num[n]["state"] == "open")), \
             mock.patch.object(notify, "api", side_effect=fake_api), \
             mock.patch.object(notify, "gh", side_effect=fake_gh), \
             mock.patch.object(notify, "post", lambda n, body, ap: posted.append((n, body, ap))):
            notify.release(
                "0.20.0",
                "https://github.com/hex-dump/perihub/releases/tag/v0.20.0",
                notes,
                apply,
                previous_devices=self.PREV if prev is None else prev,
                current_devices=self.CURR if curr is None else curr,
            )
        return posted, gh_calls

    def test_device_changes_detects_added_and_upgraded_and_skips_unchanged_and_receivers(self):
        changes = notify.device_changes(self.PREV, self.CURR)
        self.assertEqual(changes["1b1c:1b49"]["old_level"], "read_only")
        self.assertEqual(changes["1b1c:1b49"]["new_level"], "supported")
        self.assertEqual(changes["1b1c:1b3e"]["old_level"], None)
        self.assertEqual(changes["1b1c:1b3e"]["new_level"], "read_only")
        self.assertEqual(changes["046d:c358"]["old_level"], None)
        self.assertEqual(changes["046d:c358"]["new_level"], "experimental")
        self.assertEqual(changes["046d:4087"]["new_level"], "supported")
        self.assertNotIn("1038:1622", changes)  # already supported
        self.assertNotIn("046d:c547", changes)  # receiver

    def test_closes_confirmed_issue_and_twin_request_and_keeps_readonly_experimental_open(self):
        notes = (
            "- Corsair K70 RGB MK.2 confirmed on real hardware by a tester "
            "([#599](https://github.com/hex-dump/perihub/issues/599)): now supported.\n"
            "- **Corsair SCIMITAR PRO RGB mouse (`1b1c:1b3e`), read-only** "
            "([#601](https://github.com/hex-dump/perihub/issues/601))\n"
        )
        issues = [
            # #599: named as confirmed -> comment, strip obsolete labels, close completed.
            self.issue(599, "Test report: Corsair K70 RGB MK.2", "PeriHub 0.19.0 on windows x86_64\nDevice: Corsair K70 RGB MK.2 (keyboard), USB ID 1b1c:1b49\n", ["test report", "needs maintainer", "waiting for reporter"]),
            # #491: twin device request for 1b1c:1b49 not named in changelog -> comment, strip obsolete labels, close completed.
            self.issue(491, "Device request: Corsair K70 RGB MK.2", "### USB ID (vendor:product)\n1b1c:1b49\n", ["device request", "ready to add", "needs captures"]),
            # #601: named in changelog, read-only -> comment, remove ready to add, stay OPEN.
            self.issue(601, "Device request: Corsair Gaming SCIMITAR PRO RGB Mouse", "PeriHub 0.19.0 on windows x86_64\nDevice: Corsair Gaming SCIMITAR PRO RGB Mouse\nUSB ID: 1b1c:1b3e (USB)\n", ["device request", "ready to add"]),
            # #710: twin experimental request for 046d:c358 -> comment, remove ready to add, stay OPEN.
            self.issue(710, "Device request: Logitech G515 TKL", "### USB ID (vendor:product)\n046d:c358\n", ["device request", "ready to add"]),
            # #720: already-supported device (1038:1622) -> untouched.
            self.issue(720, "Test report: SteelSeries Apex 3 TKL", "### USB ID (vendor:product)\n1038:1622\n", ["test report", "needs maintainer"]),
            # #721: wrong brand/model pasted with 1b1c:1b49 -> untouched (no false positive).
            self.issue(721, "Device request: Logitech MX Master 3S", "### USB ID (vendor:product)\n1b1c:1b49\n", ["device request", "ready to add"]),
            # #722: shared receiver ID -> untouched.
            self.issue(722, "Device request: Logitech mouse", "### USB ID (vendor:product)\n046d:c547\n", ["device request", "ready to add"]),
            # #723: excluded labels / locked -> untouched.
            self.issue(723, "Device request: Corsair K70 RGB MK.2", "### USB ID (vendor:product)\n1b1c:1b49\n", ["device request", "wontfix"]),
            self.issue(724, "Device request: Corsair K70 RGB MK.2", "### USB ID (vendor:product)\n1b1c:1b49\n", ["device request", "duplicate"]),
            self.issue(725, "Device request: Corsair K70 RGB MK.2", "### USB ID (vendor:product)\n1b1c:1b49\n", ["device request", "ready to add"], locked=True),
        ]
        posted, gh_calls = self.run_release(notes, issues)
        posted_by = {n: body for n, body, _ in posted}
        self.assertEqual(sorted(posted_by), [491, 599, 601, 710])

        self.assertIn("confirmed and supported", posted_by[599])
        self.assertIn("<!-- perihub-release:0.20.0 -->", posted_by[599])
        self.assertIn("Corsair K70 RGB MK.2", posted_by[491])
        self.assertIn("1b1c:1b49", posted_by[491])
        self.assertIn("confirmed and supported", posted_by[491])
        self.assertIn("<!-- perihub-release:0.20.0 -->", posted_by[491])
        self.assertIn("experimental", posted_by[710])
        self.assertIn("046d:c358", posted_by[710])
        self.assertIn("<!-- perihub-release:0.20.0 -->", posted_by[710])

        closed = [c[2] for c in gh_calls if c[:2] == ("issue", "close")]
        self.assertEqual(sorted(closed), ["491", "599"])
        for c in gh_calls:
            if c[:2] == ("issue", "close"):
                self.assertIn("--reason", c)
                self.assertIn("completed", c)

        edits = {c[2]: c for c in gh_calls if c[:2] == ("issue", "edit")}
        self.assertIn("waiting for reporter", edits["599"])
        self.assertIn("needs maintainer", edits["599"])
        self.assertIn("ready to add", edits["491"])
        self.assertIn("needs captures", edits["491"])
        self.assertEqual(edits["601"], ("issue", "edit", "601", "--repo", notify.REPO, "--remove-label", "ready to add"))
        self.assertEqual(edits["710"], ("issue", "edit", "710", "--repo", notify.REPO, "--remove-label", "ready to add"))

    def test_already_commented_supported_issue_still_cleans_labels_and_closes_without_recommenting(self):
        # Case #520: commented during release, still open with needs maintainer.
        notes = "- EVision RGB keyboard 320f 5000 confirmed on real hardware by a tester ([#520](https://github.com/hex-dump/perihub/issues/520)): now supported.\n"
        prev = [{"brand": "EVision", "name": "RGB keyboard 320f 5000", "kind": "keyboard", "level": "experimental", "usb_ids": ["320f:5000"]}]
        curr = [{"brand": "EVision", "name": "RGB keyboard 320f 5000", "kind": "keyboard", "level": "supported", "usb_ids": ["320f:5000"]}]
        issues = [
            self.issue(520, "Test report: EVision RGB keyboard 320f 5000", "### USB ID (vendor:product)\n320f:5000\n", ["test report", "needs maintainer"]),
        ]
        comments = {520: [comment(1, "github-actions[bot]", "0.20.0 has this\n\n<!-- perihub-release:0.20.0 -->")]}
        posted, gh_calls = self.run_release(notes, issues, comments_by_issue=comments, prev=prev, curr=curr)
        self.assertEqual(posted, [])
        self.assertIn(("issue", "edit", "520", "--repo", notify.REPO, "--remove-label", "needs maintainer"), gh_calls)
        self.assertIn(("issue", "close", "520", "--repo", notify.REPO, "--reason", "completed"), gh_calls)

    def test_dry_run_makes_no_mutating_gh_calls(self):
        notes = ""
        issues = [
            self.issue(491, "Device request: Corsair K70 RGB MK.2", "### USB ID (vendor:product)\n1b1c:1b49\n", ["device request", "ready to add"]),
        ]
        posted, gh_calls = self.run_release(notes, issues, apply=False)
        self.assertEqual(gh_calls, [])
        self.assertEqual(len(posted), 1)
        self.assertIs(posted[0][2], False)  # apply=False passed to post()

    def test_wireless_id_behind_receiver_matches_twin_issue(self):
        issues = [
            self.issue(
                800,
                "Device request: Logitech G903 HERO",
                "PeriHub 0.19.0 on linux x86_64\nMouse: G903 HERO\nConnection: LIGHTSPEED receiver 046d:c547, slot 1, wireless id 4087\n",
                ["device request", "waiting for reporter"],
            ),
        ]
        posted, gh_calls = self.run_release("", issues)
        self.assertEqual([n for n, _, _ in posted], [800])
        self.assertIn(("issue", "close", "800", "--repo", notify.REPO, "--reason", "completed"), gh_calls)

    def test_api_uses_pagination(self):
        seen = []
        with mock.patch.object(notify, "gh", side_effect=lambda *a: seen.append(a) or '{"number": 1}\n'):
            res = notify.api("repos/hex-dump/perihub/issues?state=open&per_page=100")
        self.assertEqual(res, [{"number": 1}])
        self.assertEqual(seen[0][:2], ("api", "--paginate"))

if __name__ == "__main__":
    unittest.main()
