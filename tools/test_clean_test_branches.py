"""Tests for tools/clean_test_branches.py: the decision, and the git facts on a throwaway repository."""

import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import clean_test_branches as ctb  # noqa: E402
from clean_test_branches import DELETE, KEEP, REPORT, Facts, decide, issues_named  # noqa: E402


def facts(branch="test/x", unreleased=0, open_prs=(), issues=None):
    return Facts(branch=branch, tag="v1.0.0", unreleased=unreleased, open_prs=list(open_prs), issues=issues or {})


class IssuesNamed(unittest.TestCase):
    def test_test_lines_only(self):
        text = "Add the thing\n\nTest: #12\nTests: #13 and #14\n  test: #15\nFixes #99\nSee Test: #98 here\n"
        self.assertEqual(issues_named(text), [12, 13, 14, 15])

    def test_nothing(self):
        self.assertEqual(issues_named(""), [])
        self.assertEqual(issues_named("Merge main into test/x: a test build (#124)\n"), [])


class Decide(unittest.TestCase):
    def test_released_and_closed_is_deleted(self):
        d = decide(facts(issues={5: "closed", 6: "closed"}))
        self.assertEqual(d.action, DELETE)
        self.assertIn("#5, #6 closed", d.reason)

    def test_released_without_a_test_line_is_deleted(self):
        self.assertEqual(decide(facts()).action, DELETE)

    def test_an_open_issue_is_only_reported(self):
        d = decide(facts(issues={5: "closed", 6: "open"}))
        self.assertEqual(d.action, REPORT)
        self.assertIn("#6", d.reason)
        self.assertNotIn("#5", d.reason)

    def test_unreleased_commits_keep_it_whatever_the_issues_say(self):
        for issues in ({}, {5: "closed"}, {5: "open"}):
            self.assertEqual(decide(facts(unreleased=2, issues=issues)).action, KEEP)

    def test_an_open_pull_request_keeps_it(self):
        d = decide(facts(open_prs=[41], issues={5: "closed"}))
        self.assertEqual((d.action, d.reason), (KEEP, "open pull request #41"))

    def test_an_issue_that_could_not_be_read_keeps_it(self):
        for issues in ({5: "unknown"}, {5: "closed", 6: "unknown"}, {5: "open", 6: "unknown"}):
            self.assertEqual(decide(facts(issues=issues)).action, KEEP, issues)

    def test_only_test_branches(self):
        for name in ("main", "assets", "aur", "confirm/1532-00b7", "release/1", "test", "test/", "test/a b", "feature/test/x"):
            self.assertEqual(decide(facts(branch=name)).action, KEEP, name)


class Fake:
    """What plan() needs, without git or gh."""

    def __init__(self, heads, unreleased, messages, prs=None, states=None):
        self.heads, self._unreleased, self.messages = heads, unreleased, messages
        self.prs, self.states = prs or {}, states or {}

    def latest_tag(self):
        return "v1.0.0"

    def branches(self):
        return self.heads

    def unreleased(self, tag, branch):
        return self._unreleased[branch]

    def own_messages(self, branch):
        return self.messages[branch]

    def open_prs(self):
        return self.prs

    def issue_state(self, number):
        return self.states.get(number, "unknown")


class Plan(unittest.TestCase):
    def test_a_week_of_branches(self):
        source = Fake(
            heads={"test/done": "a" * 40, "test/waiting": "b" * 40, "test/new": "c" * 40, "test/pr": "d" * 40, "test/bare": "e" * 40},
            unreleased={"test/done": 0, "test/waiting": 0, "test/new": 3, "test/pr": 0, "test/bare": 0},
            messages={
                "test/done": "Device\n\nTest: #1\n",
                "test/waiting": "Device\n\nTest: #2\n",
                "test/new": "Device\n\nTest: #1\n",
                "test/pr": "Device\n\nTest: #1\n",
                "test/bare": "A fix\n",
            },
            prs={"test/pr": [7]},
            states={1: "closed", 2: "open"},
        )
        tag, result = ctb.plan(source)
        self.assertEqual(tag, "v1.0.0")
        self.assertEqual({b: d.action for b, _, d in result}, {
            "test/done": DELETE, "test/waiting": REPORT, "test/new": KEEP, "test/pr": KEEP, "test/bare": DELETE,
        })
        text = ctb.summary(tag, result, dry_run=True)
        self.assertIn("would be deleted: `test/done`", text)
        self.assertIn("released, issue still open: left: `test/waiting`", text)
        self.assertNotIn("deleted:", ctb.summary(tag, [], dry_run=False).replace("nothing deleted", ""))


def git(cwd, *args):
    done = subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false", *args],
        cwd=cwd, capture_output=True, text=True, check=True,
    )  # fmt: skip
    return done.stdout.strip()


class OnGit(unittest.TestCase):
    """own_messages and unreleased on a real repository, with branches as GitHub leaves them after pull requests."""

    @classmethod
    def setUpClass(cls):
        cls.dir = tempfile.TemporaryDirectory()
        d = cls.dir.name
        git(d, "init", "-q", "-b", "main")

        def commit(msg, name):
            Path(d, name).write_text(msg)
            git(d, "add", name)
            git(d, "commit", "-q", "-m", msg)
            return git(d, "rev-parse", "HEAD")

        commit("start", "start")
        # test/merged: a pull request merged with a merge commit.
        git(d, "checkout", "-q", "-b", "test/merged")
        commit("Device\n\nTest: #5", "merged")
        git(d, "checkout", "-q", "main")
        git(d, "merge", "-q", "--no-ff", "-m", "Merge pull request #1", "test/merged")
        # test/picked: its commit was cherry-picked to main.
        git(d, "checkout", "-q", "-b", "test/picked", "main")
        picked = commit("Other\n\nTest: #6", "picked")
        git(d, "checkout", "-q", "main")
        git(d, "cherry-pick", picked)
        # test/forward: main fast-forwarded to it.
        git(d, "checkout", "-q", "-b", "test/forward", "main")
        commit("Forwarded\n\nTest: #7", "forward")
        git(d, "checkout", "-q", "main")
        git(d, "merge", "-q", "--ff-only", "test/forward")
        git(d, "tag", "v1")
        # test/open: not in main; it also has a merge of main in it, which has no Test line.
        git(d, "checkout", "-q", "-b", "test/open", "v1")
        commit("Newer\n\nTest: #8", "open")
        git(d, "checkout", "-q", "main")
        commit("after the release", "after")
        git(d, "checkout", "-q", "test/open")
        git(d, "merge", "-q", "--no-ff", "-m", "Merge main into test/open: a test build (#8)", "main")
        # test/late: in main but after the release.
        git(d, "checkout", "-q", "-b", "test/late", "main")
        commit("Late\n\nTest: #9", "late")
        git(d, "checkout", "-q", "main")
        git(d, "merge", "-q", "--no-ff", "-m", "Merge pull request #2", "test/late")
        for b in ("main", "test/merged", "test/picked", "test/forward", "test/open", "test/late"):
            git(d, "update-ref", f"refs/remotes/origin/{b}", git(d, "rev-parse", b))
        cls.source = ctb.Github("o/r", cwd=d)

    @classmethod
    def tearDownClass(cls):
        cls.dir.cleanup()

    def test_what_the_branch_added_is_what_is_read(self):
        s = self.source
        self.assertEqual(issues_named(s.own_messages("test/merged")), [5])
        self.assertEqual(issues_named(s.own_messages("test/picked")), [6])
        self.assertEqual(issues_named(s.own_messages("test/forward")), [7])  # only its tip can be told
        self.assertEqual(issues_named(s.own_messages("test/open")), [8])
        self.assertEqual(issues_named(s.own_messages("test/late")), [9])

    def test_released_means_in_the_tag_by_patch(self):
        s = self.source
        self.assertEqual(s.unreleased("v1", "test/merged"), 0)
        self.assertEqual(s.unreleased("v1", "test/picked"), 0)
        self.assertEqual(s.unreleased("v1", "test/forward"), 0)
        # Its own commit, and the one of main that its merge brought in: neither is in the release (a merge is no commit).
        self.assertEqual(s.unreleased("v1", "test/open"), 2)
        self.assertEqual(s.unreleased("v1", "test/late"), 2)  # merged into main, but after the release

    def test_deleting_keeps_a_branch_that_moved(self):
        with tempfile.TemporaryDirectory() as remote, tempfile.TemporaryDirectory() as work:
            git(remote, "init", "-q", "--bare", "-b", "main")
            git(work, "init", "-q", "-b", "main")
            git(work, "remote", "add", "origin", remote)
            Path(work, "f").write_text("1")
            git(work, "add", "f")
            git(work, "commit", "-q", "-m", "one")
            first = git(work, "rev-parse", "HEAD")
            git(work, "push", "-q", "origin", "main", "main:test/a", "main:test/b", "main:other")
            Path(work, "f").write_text("2")
            git(work, "commit", "-q", "-am", "two")
            git(work, "push", "-q", "origin", "main:test/b")
            s = ctb.Github("o/r", cwd=work)
            s.delete("test/a", first)
            with self.assertRaises(RuntimeError):
                s.delete("test/b", first)  # it moved since it was looked at
            with self.assertRaises(RuntimeError):
                s.delete("other", first)  # not a test branch: refused before git is asked
            heads = git(remote, "for-each-ref", "--format=%(refname)", "refs/heads")
            self.assertEqual(sorted(heads.split()), ["refs/heads/main", "refs/heads/other", "refs/heads/test/b"])


if __name__ == "__main__":
    unittest.main()
