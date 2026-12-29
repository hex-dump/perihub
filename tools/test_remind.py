#!/usr/bin/env python3
"""Tests of tools/remind.py: python3 -I -m unittest discover -s tools -p "test_*.py"
"""

import sys
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import remind  # noqa: E402

NOW = datetime(2026, 12, 1, tzinfo=timezone.utc)


def stamp(days_ago: float) -> str:
    return (NOW - timedelta(days=days_ago)).strftime("%Y-%m-%dT%H:%M:%SZ")


def issue(labels=("device request", "waiting for reporter"), author="tester", number=5, **extra):
    return {"number": number, "state": "open", "user": {"login": author}, "labels": [{"name": n} for n in labels], **extra}


def comment(who: str, days_ago: float, body: str) -> dict:
    return {"user": {"login": who}, "created_at": stamp(days_ago), "body": body}


QUESTION = "Which program changes the lighting?"
BOT = "github-actions[bot]"


def thread(asked: float, reminded: float | None = None) -> list[dict]:
    out = [comment("tester", asked + 1, "Here is my keyboard."), comment(remind.MAINTAINER, asked, QUESTION)]
    if reminded is not None:
        out.append(comment(BOT, reminded, remind.reminder(issue(), True)))
    return out


class Decide(unittest.TestCase):
    def test_the_reminder_after_a_week_then_the_close_a_week_after_it(self):
        self.assertIsNone(remind.decide(issue(), thread(6), NOW, set()))
        self.assertEqual(remind.decide(issue(), thread(7), NOW, set()), "remind")
        self.assertIsNone(remind.decide(issue(), thread(10, reminded=3), NOW, set()))
        self.assertEqual(remind.decide(issue(), thread(14, reminded=7), NOW, set()), "close")

    def test_the_bot_s_request_for_an_empty_report_is_followed_up(self):
        ask = comment(BOT, 7, "Please paste the report.\n" + remind.EMPTY_REPORT)
        asked_for_report = issue(labels=("test report", "brand: Logitech", "mouse", "waiting for reporter"), body="### Test report\n\n_No response_")
        self.assertEqual(remind.decide(asked_for_report, [ask], NOW, set()), "remind")
        self.assertIsNone(remind.decide(asked_for_report, [comment(BOT, 6, remind.EMPTY_REPORT)], NOW, set()))
        reminded = [comment(BOT, 14, remind.EMPTY_REPORT), comment(BOT, 7, remind.reminder(asked_for_report, True))]
        self.assertEqual(remind.decide(asked_for_report, reminded, NOW, set()), "close")
        # The reporter answered: nothing is waited for. Another bot comment is no request.
        self.assertIsNone(remind.decide(asked_for_report, [*reminded[:1], comment("tester", 3, "pasted")], NOW, set()))
        self.assertIsNone(remind.decide(asked_for_report, [comment(BOT, 20, "Thanks!\n<!-- perihub-triage -->")], NOW, set()))
        # The report was added by editing the issue: not waiting any more.
        edited = issue(body="### Test report\n\n```text\nPeriHub 0.11.1 on linux x86_64\nDevice: X\n```")
        self.assertIsNone(remind.decide(edited, [comment(BOT, 20, remind.EMPTY_REPORT)], NOW, set()))

    def test_the_bot_s_question_on_a_device_with_no_settings_channel_is_followed_up(self):
        ask = comment(BOT, 7, "Which official program changes its settings?\n" + remind.ASKS_AUTHOR)
        self.assertEqual(remind.decide(issue(), [ask], NOW, set()), "remind")
        self.assertIsNone(remind.decide(issue(), [comment(BOT, 6, remind.ASKS_AUTHOR)], NOW, set()))
        reminded = [comment(BOT, 14, remind.ASKS_AUTHOR), comment(BOT, 7, remind.reminder(issue(), True))]
        self.assertEqual(remind.decide(issue(), reminded, NOW, set()), "close")
        # The author answered: nothing to follow up.
        answered = [comment(BOT, 14, remind.ASKS_AUTHOR), comment("tester", 8, "It is CM Storm's own tool.")]
        self.assertIsNone(remind.decide(issue(), answered, NOW, set()))
        # Another automatic comment of the triage bot is not a question.
        self.assertIsNone(remind.decide(issue(), [comment(BOT, 20, "Thanks! <!-- perihub-triage -->")], NOW, set()))
        # The marker is the triage bot's own.
        import triage
        self.assertEqual(remind.ASKS_AUTHOR, triage.ASKS_AUTHOR)

    def test_never_closed_without_a_week_of_warning(self):
        # An old question reminded only yesterday (the reminder workflow was off): a week more.
        self.assertIsNone(remind.decide(issue(), thread(30, reminded=1), NOW, set()))
        self.assertEqual(remind.decide(issue(), thread(30, reminded=7), NOW, set()), "close")

    def test_a_reminder_that_did_not_warn_never_leads_to_a_close(self):
        quiet = thread(30) + [comment(BOT, 10, remind.reminder(issue(), False))]
        self.assertNotEqual(remind.decide(issue(), quiet, NOW, set()), "close")  # it gets the warning first
        self.assertIsNone(remind.decide(issue(), quiet, NOW, {5}))

    def test_a_reminder_without_the_warning_gets_one_more_when_the_issue_becomes_closable(self):
        quiet = thread(10) + [comment(BOT, 3, remind.reminder(issue(), False))]
        # Still held by a test branch: nothing yet.
        self.assertIsNone(remind.decide(issue(number=7), quiet, NOW, {7}))
        # Closable now: one more reminder, with the warning.
        self.assertEqual(remind.decide(issue(number=7), quiet, NOW, set()), "remind")
        self.assertIn(remind.WARNED, remind.reminder(issue(), True))
        # A label that is not safe: no warning, so no second reminder.
        self.assertIsNone(remind.decide(issue(labels=("device request", "ready to add")), quiet, NOW, set()))
        # Once the second one is there, no third; it closes a week after it.
        both = quiet + [comment(BOT, 1, remind.reminder(issue(), True))]
        self.assertIsNone(remind.decide(issue(), both, NOW, set()))
        both = thread(30) + [comment(BOT, 20, remind.reminder(issue(), False)), comment(BOT, 7, remind.reminder(issue(), True))]
        self.assertEqual(remind.decide(issue(), both, NOW, set()), "close")
        self.assertIsNone(remind.decide(issue(), both, NOW, {5}))

    def test_a_request_that_is_not_a_question_mark_waits_too(self):
        for text in [
            "If you can, paste the report here.",
            "It would help to know which program changes the lighting.",
            "Tell me which version you have.",
            "The report from the receiver page is still what I need.",
            "If you'd like to help with that later, plug the mouse in with its cable.",
            "A new **Test my device** report would show the firmware.",
        ]:
            with self.subTest(text=text):
                self.assertEqual(remind.decide(issue(), [comment(remind.MAINTAINER, 8, text)], NOW, set()), "remind")

    def test_a_note_that_only_thanks_or_announces_waits_for_no_one(self):
        for text in [
            "Thanks, noted.",
            "Out in 0.11.1: https://github.com/hex-dump/perihub/releases/tag/v0.11.1",
            "Thanks @someone! I've answered on #159: the mouse goes into the next release, and I'll post here when it is out.",
            "Nothing else is needed from you for now, thanks again for the report!",
            "Sorry the bot is broken I will respond as soon as possible",
        ]:
            with self.subTest(text=text):
                self.assertIsNone(remind.decide(issue(), [comment(remind.MAINTAINER, 30, text)], NOW, set()))

    def test_an_answer_or_a_new_question_starts_again(self):
        answered = thread(20, reminded=10) + [comment("tester", 9, "It is the Skytech app.")]
        self.assertIsNone(remind.decide(issue(), answered, NOW, set()))
        # Someone else with the same device answered: not the maintainer's turn to wait.
        other = thread(20, reminded=10) + [comment("someone", 9, "Mine too.")]
        self.assertIsNone(remind.decide(issue(), other, NOW, set()))
        asked_again = thread(20, reminded=10) + [comment(remind.MAINTAINER, 2, "And which version?")]
        self.assertIsNone(remind.decide(issue(), asked_again, NOW, set()))

    def test_a_note_that_asks_nothing_waits_for_no_one(self):
        note = [comment(remind.MAINTAINER, 30, "Thanks, noted.")]
        self.assertIsNone(remind.decide(issue(), note, NOW, set()))

    def test_only_the_safe_cases_are_closed(self):
        old = thread(30, reminded=10)
        for labels in [
            ("device request", "waiting for reporter", "ready to add"),  # our work
            ("device request", "waiting for reporter", "needs maintainer"),
            ("device request", "waiting for reporter", "keep open"),
            ("bug", "waiting for reporter"),
            ("device request",),  # the question did not put the label on: not sure it waits
        ]:
            with self.subTest(labels=labels):
                self.assertNotEqual(remind.decide(issue(labels=labels), old, NOW, set()), "close")
        self.assertEqual(
            remind.decide(issue(labels=("test report", "waiting for reporter", "mouse", "brand: Razer")), old, NOW, set()), "close"
        )

    def test_needs_maintainer_is_never_reminded_or_closed(self):
        labels = ("device request", "waiting for reporter", "needs maintainer")
        nm_issue = issue(labels=labels)
        # Maintainer question, previous unwarned reminder, and previous warned reminder.
        self.assertIsNone(remind.decide(nm_issue, thread(7), NOW, set()))
        self.assertIsNone(remind.decide(nm_issue, thread(10) + [comment(BOT, 3, remind.reminder(nm_issue, False))], NOW, set()))
        self.assertIsNone(remind.decide(nm_issue, thread(30, reminded=10), NOW, set()))
        # Bot asks (empty report and asks author), both before and after a previous warning.
        empty_issue = issue(
            labels=("test report", "waiting for reporter", "needs maintainer"),
            body="### Test report\n\n_No response_",
        )
        self.assertIsNone(remind.decide(empty_issue, [comment(BOT, 7, remind.EMPTY_REPORT)], NOW, set()))
        self.assertIsNone(
            remind.decide(empty_issue, [comment(BOT, 14, remind.EMPTY_REPORT), comment(BOT, 7, remind.reminder(issue(), True))], NOW, set())
        )
        self.assertIsNone(remind.decide(nm_issue, [comment(BOT, 7, remind.ASKS_AUTHOR)], NOW, set()))
        self.assertIsNone(
            remind.decide(nm_issue, [comment(BOT, 14, remind.ASKS_AUTHOR), comment(BOT, 7, remind.reminder(issue(), True))], NOW, set())
        )
        # Other non-safe labels still receive reminders (without closing).
        ready = issue(labels=("device request", "waiting for reporter", "ready to add"))
        self.assertEqual(remind.decide(ready, thread(7), NOW, set()), "remind")

    def test_never_an_issue_a_test_branch_or_a_pull_request_waits_for(self):
        self.assertIsNone(remind.decide(issue(number=85), thread(30, reminded=10), NOW, {85}))

    def test_a_test_branch_holds_its_issue_only_until_a_newer_release_is_announced_on_it(self):
        built = NOW - timedelta(days=20)
        note = "0.17.0 has this\n\n<!-- perihub-release:0.17.0 -->"
        held = lambda comments, pulls=set(): remind.waited_for(5, comments, pulls, {5: built})  # noqa: E731
        self.assertEqual(held([]), {5})
        self.assertEqual(held([comment(BOT, 21, note)]), {5}, "an older release does not have the build's work")
        self.assertEqual(held([comment("tester", 19, note)]), {5}, "only the bot announces a release")
        self.assertEqual(held([comment(BOT, 19, note)]), set())
        self.assertEqual(held([comment(BOT, 19, note)], {5}), {5}, "an open pull request still waits for it")
        self.assertEqual(remind.waited_for(6, [], set(), {5: built}), set())
        # Released and still not answered: the reminder and the close as anywhere else.
        import inspect
        import notify
        self.assertIn(remind.RELEASED, inspect.getsource(notify))
        self.assertEqual(remind.decide(issue(), thread(7) + [comment(BOT, 5, note)], NOW, held([comment(BOT, 5, note)])), "remind")

    def test_never_the_maintainer_s_own_a_locked_or_a_closed_issue(self):
        old = thread(30, reminded=10)
        self.assertIsNone(remind.decide(issue(author=remind.MAINTAINER), old, NOW, set()))
        self.assertIsNone(remind.decide(issue(locked=True), old, NOW, set()))
        self.assertIsNone(remind.decide(issue(state="closed"), old, NOW, set()))

    def test_the_reminder_says_it_will_close_only_when_it_will(self):
        self.assertIn("closed for now", remind.reminder(issue(), True))
        self.assertNotIn("closed", remind.reminder(issue(labels=("device request", "ready to add")), False))


if __name__ == "__main__":
    unittest.main()
