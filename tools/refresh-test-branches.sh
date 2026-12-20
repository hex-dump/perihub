#!/usr/bin/env bash
# Brings main into the test/* branches a tester is still waiting on, so that their test builds have every fix
# of the latest release (a test build made before 0.9.6 lacked, for one, report links that fit through GitHub's
# login page). Run by refresh-test-branches.yml after a release is published, or by hand:
#
#   tools/refresh-test-branches.sh [--push] [BRANCH]
#
# A branch is refreshed when main is not in it yet and a commit of its own (not on main) has a "Test: #N" line for
# an issue that is still open. Conflicts are solved only where there is one right answer: the generated files are
# taken from main and written again by cargo xtask gen, the files with generated blocks keep the lines of both
# sides (the blocks are then written again), and CHANGELOG.md is main's with the branch's own entries moved to
# "## Unreleased" (tools/changelog_carry.py: a device on a test branch is in no release yet): the merge itself is
# in tools/merge-main.sh, which tools/refresh-confirm-prs.sh uses too. Any other conflict leaves the branch alone
# and is listed at the end, for a person.
# With --push the merge is pushed and the branch's test build started (a push made with GITHUB_TOKEN does not start
# it by itself; with a personal token it would, so this is only for the workflow). Without it nothing leaves this
# clone. Needs git, gh (GH_TOKEN), cargo; works on a detached HEAD and leaves it as it found it.
#
# What counts as a failure: a branch whose merge conflicts where there is no right answer (the old test branches
# of a device nobody finished, which conflict at every release) is a state, not an error: it is named in the log
# ("NEEDS A PERSON", which the workflow turns into a warning and a line of the summary) and the run still succeeds.
# A branch whose commits are all in main already (git cherry shows no "+": it was merged, rebased or cherry-picked)
# is left alone with a log line: merging main into it is pointless. Anything else that goes wrong (git, the
# CHANGELOG lint, cargo xtask gen, the push, starting the build) is "FAILED" and the exit code is 1.
set -euo pipefail

push=false
only=""
for arg in "$@"; do
  case "$arg" in
    --push) push=true ;;
    test/*) only=$arg ;;
    *) echo "usage: $0 [--push] [test/BRANCH]" >&2; exit 2 ;;
  esac
done
repo=${GITHUB_REPOSITORY:-$(gh repo view --json nameWithOwner --jq .nameWithOwner)}

source "$(dirname "$0")/merge-main.sh"
merge_init

git fetch --quiet --no-tags origin "+refs/heads/main:refs/remotes/origin/main" "+refs/heads/test/*:refs/remotes/origin/test/*"

refreshed=() skipped=() conflicts=() failed=()
for branch in $(git for-each-ref --format='%(refname:strip=3)' refs/remotes/origin/test/); do
  [ -n "$only" ] && [ "$branch" != "$only" ] && continue
  if git merge-base --is-ancestor origin/main "origin/$branch"; then
    skipped+=("$branch: has main already")
    continue
  fi
  # No commit of its own is missing from main (by patch, so a rebased or cherry-picked one counts): nothing to test.
  if ! git cherry origin/main "origin/$branch" | grep -q '^+'; then
    skipped+=("$branch: all its commits are in main already")
    continue
  fi
  waiting=()
  for n in $(git log --format=%B "origin/main..origin/$branch" | grep -iE '^\s*Tests?:\s*#[0-9]' | grep -oE '#[0-9]+' | tr -d '#' | sort -un); do
    state=$(gh api "repos/$repo/issues/$n" --jq 'if .pull_request then "pr" else .state end' 2>/dev/null || echo none)
    [ "$state" = open ] && waiting+=("#$n")
  done
  if [ ${#waiting[@]} -eq 0 ]; then
    skipped+=("$branch: no open issue waits on it")
    continue
  fi

  rc=0
  merge_main_into "$branch" test || rc=$?
  case $rc in
    0) ;;
    1)
      base_date=$(git show -s --format=%cs "origin/$branch" 2>/dev/null || echo unknown)
      conflicts+=("$branch (base $base_date): $merge_why")
      continue
      ;;
    3) skipped+=("$branch: $merge_why"); continue ;;
    *) failed+=("$branch: $merge_why"); continue ;;
  esac
  git "${BOT_GIT[@]}" \
    commit --quiet --no-verify -m "Merge main into $branch: a test build with the latest release (${waiting[*]})"
  if $push; then
    git push --quiet origin "HEAD:refs/heads/$branch"
    # One build per refresh: the push above (GITHUB_TOKEN) starts none by itself.
    gh workflow run test-build.yml --repo "$repo" --ref "$branch"
  fi
  refreshed+=("$branch ($(git rev-parse --short HEAD), for ${waiting[*]})")
done

for s in "${refreshed[@]}"; do echo "refreshed: $s"; done
for s in "${skipped[@]}"; do echo "left as it is: $s"; done
for s in "${conflicts[@]}"; do echo "NEEDS A PERSON: $s"; done
for s in "${failed[@]}"; do echo "FAILED: $s"; done
echo "summary: refreshed=${#refreshed[@]} skipped=${#skipped[@]} conflicts=${#conflicts[@]} failed=${#failed[@]}"
[ ${#failed[@]} -eq 0 ]
