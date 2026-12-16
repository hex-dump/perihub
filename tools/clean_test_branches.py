#!/usr/bin/env python3
"""Deletes the test/* branches whose work is released and that nobody waits on (the weekly "Clean test branches").

  clean_test_branches.py [--repo OWNER/NAME] [--summary FILE]           says what it would do (a dry run)
  clean_test_branches.py [--repo OWNER/NAME] [--summary FILE] --delete  deletes the ones it says "delete"

A test/... branch is made for a tester's test build (tools/refresh-test-branches.sh keeps it up to date while an
issue waits on it). Once the release has the work and the issue is closed it only gets in the way: Refresh test
branches looks at it at every release, and the list of branches hides the ones that matter. The decision, for each
test/... branch of origin, is made by decide() from facts the rest of this file reads with git and gh:

  delete  every commit of it is in the latest published release (git cherry TAG BRANCH shows no "+": a commit that
          was rebased or cherry-picked counts), no open pull request has it as its head, and every issue its own
          commits name in a "Test: #N" line is closed (or it names none at all)
  report  all of that, but an issue it names is still open: someone may be waiting on its test build, so it is only
          listed (the summary says which issue) and the maintainer decides
  keep    anything else: a commit not in the release yet, an open pull request, an issue that could not be read

Never touched: main, assets, aur, confirm/..., and anything else that is not test/... (decide() checks the name again
before anything is deleted, and so does the deleting code). A deleted branch's commit is in the summary, which is how
to make it again (git push origin SHA:refs/heads/NAME). The branch's own commits are the ones on its first-parent
line down to the first one that main's first-parent line has: a branch merged into main by a pull request keeps its
"Test:" lines that way, and one that main only fast-forwarded to has its tip commit looked at (nothing more can be told).
Uses git (origin) and the gh command line, with GH_TOKEN in the workflow. Without --delete nothing is written to
GitHub: the only change is to this clone's remote-tracking refs, which are fetched first.
"""

import argparse
import re
import subprocess
import sys
from dataclasses import dataclass, field

REPO = "hex-dump/perihub"
DELETE, REPORT, KEEP = "delete", "report", "keep"
TEST_BRANCH = re.compile(r"^test/[A-Za-z0-9._/-]+$")
TAG = re.compile(r"^[A-Za-z0-9._-]+$")
# The same lines tools/refresh-test-branches.sh looks for: "Test: #12", "Tests: #12 #13".
TEST_LINE = re.compile(r"^\s*Tests?:\s*#[0-9]", re.IGNORECASE)


def issues_named(messages: str) -> list[int]:
    """The issue numbers on the "Test: #N" lines of commit messages, sorted, once each."""
    found = set()
    for line in messages.splitlines():
        if TEST_LINE.match(line):
            found.update(int(n) for n in re.findall(r"#([0-9]+)", line))
    return sorted(found)


@dataclass
class Facts:
    branch: str
    tag: str
    # Commits of the branch that are not in the release (git cherry TAG BRANCH, the lines with "+").
    unreleased: int
    # Numbers of the open pull requests that have the branch as their head.
    open_prs: list[int] = field(default_factory=list)
    # The issues its own commits name, with their state: "open", "closed" or "unknown" (could not be read).
    issues: dict[int, str] = field(default_factory=dict)


@dataclass
class Decision:
    action: str
    reason: str


def decide(f: Facts) -> Decision:
    if not TEST_BRANCH.match(f.branch):
        return Decision(KEEP, "not a test/... branch: never touched")
    if f.unreleased:
        return Decision(KEEP, f"{f.unreleased} commit(s) are not in {f.tag} yet")
    if f.open_prs:
        return Decision(KEEP, "open pull request " + ", ".join(f"#{n}" for n in sorted(f.open_prs)))
    unknown = [n for n, s in f.issues.items() if s not in ("open", "closed")]
    if unknown:
        return Decision(KEEP, "could not read " + ", ".join(f"#{n}" for n in sorted(unknown)))
    open_ = [n for n, s in f.issues.items() if s == "open"]
    if open_:
        return Decision(REPORT, f"in {f.tag}, but " + ", ".join(f"#{n}" for n in sorted(open_)) + " is still open")
    if f.issues:
        return Decision(DELETE, f"in {f.tag}, and " + ", ".join(f"#{n}" for n in sorted(f.issues)) + " closed")
    return Decision(DELETE, f"in {f.tag}, and no Test: line names an issue")


class Github:
    """The facts, read with git and gh. Tests use a fake with the same methods."""

    def __init__(self, repo: str, remote: str = "origin", cwd: str | None = None):
        self.repo = repo
        self.remote = remote
        self.cwd = cwd

    def run(self, *args: str, stdin: str | None = None) -> str:
        done = subprocess.run(args, input=stdin, capture_output=True, text=True, cwd=self.cwd)
        if done.returncode != 0:
            raise RuntimeError(f"{' '.join(args)}: {done.stderr.strip()}")
        return done.stdout

    def git(self, *args: str, stdin: str | None = None) -> str:
        return self.run("git", *args, stdin=stdin)

    def latest_tag(self) -> str:
        tag = self.run("gh", "api", f"repos/{self.repo}/releases/latest", "--jq", ".tag_name").strip()
        if not TAG.match(tag):
            raise RuntimeError(f"the latest release has an odd tag name: {tag!r}")
        # The tag as the remote has it, whatever the clone fetched.
        self.git("fetch", "--quiet", "--no-tags", self.remote, f"+refs/tags/{tag}:refs/tags/{tag}")
        return tag

    def branches(self) -> dict[str, str]:
        """Name and commit of every test/... branch of the remote (the clone's view is refreshed, and stale ones pruned)."""
        self.git(
            "fetch", "--quiet", "--prune", "--no-tags", self.remote,
            f"+refs/heads/main:refs/remotes/{self.remote}/main", f"+refs/heads/test/*:refs/remotes/{self.remote}/test/*",
        )  # fmt: skip
        out = self.git("for-each-ref", "--format=%(objectname) %(refname)", f"refs/remotes/{self.remote}/test/")
        prefix = f"refs/remotes/{self.remote}/"
        return {ref[len(prefix):]: sha for sha, ref in (line.split(" ", 1) for line in out.splitlines())}

    def unreleased(self, tag: str, branch: str) -> int:
        out = self.git("cherry", f"refs/tags/{tag}", f"refs/remotes/{self.remote}/{branch}")
        return sum(1 for line in out.splitlines() if line.startswith("+"))

    def own_messages(self, branch: str) -> str:
        """The messages of the branch's own commits (see the top of this file)."""
        ref = f"refs/remotes/{self.remote}/{branch}"
        on_main = set(self.git("rev-list", "--first-parent", f"refs/remotes/{self.remote}/main").split())
        chain = self.git("rev-list", "--first-parent", ref).split()
        own = []
        for sha in chain:
            if sha in on_main:
                break
            own.append(sha)
        if not own:
            own = chain[:1]
        return self.git("log", "--no-walk=unsorted", "--stdin", "--format=%B", stdin="\n".join(own) + "\n")

    def open_prs(self) -> dict[str, list[int]]:
        out = self.run(
            "gh", "api", f"repos/{self.repo}/pulls?state=open&per_page=100", "--paginate",
            "--jq", '.[] | [(.head.repo.full_name // ""), .head.ref, .number] | @tsv',
        )  # fmt: skip
        heads: dict[str, list[int]] = {}
        for line in out.splitlines():
            repo, ref, number = line.split("\t")
            if repo == self.repo:
                heads.setdefault(ref, []).append(int(number))
        return heads

    def issue_state(self, number: int) -> str:
        try:
            state = self.run("gh", "api", f"repos/{self.repo}/issues/{number}", "--jq", ".state").strip()
        except RuntimeError:
            return "unknown"
        return state if state in ("open", "closed") else "unknown"

    def delete(self, branch: str, sha: str) -> None:
        # Only if the branch is still at the commit that was looked at: a push since then keeps it.
        if not TEST_BRANCH.match(branch):
            raise RuntimeError(f"{branch!r} is not a test/... branch")
        self.git("push", "--quiet", self.remote, f"--force-with-lease=refs/heads/{branch}:{sha}", f":refs/heads/{branch}")


def plan(source) -> tuple[str, list[tuple[str, str, Decision]]]:
    """The latest release's tag, and for every test/... branch its commit and what to do with it."""
    tag = source.latest_tag()
    heads = source.open_prs()
    result = []
    for branch, sha in sorted(source.branches().items()):
        named = issues_named(source.own_messages(branch))
        facts = Facts(
            branch=branch,
            tag=tag,
            unreleased=source.unreleased(tag, branch),
            open_prs=heads.get(branch, []),
            issues={n: source.issue_state(n) for n in named},
        )
        result.append((branch, sha, decide(facts)))
    return tag, result


def summary(tag: str, result: list[tuple[str, str, Decision]], dry_run: bool) -> str:
    lines = [f"### Test branches ({'dry run, nothing deleted' if dry_run else 'deleting'}; latest release {tag})", ""]
    if not result:
        lines.append("There is no test/... branch.")
    names = {DELETE: "deleted" if not dry_run else "would be deleted", REPORT: "released, issue still open: left", KEEP: "kept"}
    for action in (DELETE, REPORT, KEEP):
        for branch, sha, d in result:
            if d.action == action:
                lines.append(f"- {names[action]}: `{branch}` ({sha[:9]}): {d.reason}")
    return "\n".join(lines) + "\n"


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--repo", default=REPO)
    ap.add_argument("--delete", action="store_true", help="delete the branches (default: say what would be deleted)")
    ap.add_argument("--summary", help="append the Markdown summary to this file (GITHUB_STEP_SUMMARY)")
    args = ap.parse_args(argv)
    source = Github(args.repo)
    tag, result = plan(source)
    text = summary(tag, result, dry_run=not args.delete)
    print(text, end="")
    failed = []
    if args.delete:
        for branch, sha, d in result:
            if d.action == DELETE:
                try:
                    source.delete(branch, sha)
                except RuntimeError as e:
                    failed.append(branch)
                    print(f"::error::{branch} was not deleted: {e}")
    if args.summary:
        with open(args.summary, "a", encoding="utf-8") as out:
            out.write(text)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
