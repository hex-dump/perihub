#!/usr/bin/env bash
# Keeps the confirmation pull requests of the "Confirm a device" bot up to date with main, so that two of them
# that touch the same lines (CHANGELOG.md, the rows of site/index.html, the table in confirmed.rs) do not wait for the
# maintainer to merge them by hand (a hand merge once left a row of the website unclosed, and "Website builds" failed).
# Run by refresh-confirm-prs.yml on every push to main, or by hand:
#
#   tools/refresh-confirm-prs.sh [--push] [--list] [confirm/BRANCH]
#
# A pull request is brought up to date when it is open, to main, from a confirm/... branch of this repository, opened by
# the github-actions bot, with commits of the bot only (a person's commit on the branch means a person is working on
# it: it is left alone), and main is not in its branch yet. The merge is tools/merge-main.sh's, the one the test
# branches get (generated files from `cargo xtask gen`, the CHANGELOG entries moved under Unreleased with
# tools/changelog_carry.py), and the row the confirmation adds to the website is written again on main's page by
# `cargo xtask carry-confirm` (crates/xtask/src/siterow.rs), the way `cargo xtask confirm` wrote it, not merged by hand.
# A pull request whose conflicts cannot be solved is left as it is, named in the log ("NEEDS A PERSON": the
# workflow makes a warning of it) and the run still succeeds; any other problem is "FAILED" and exits 1.
# With --push the merge is pushed and CI is started on the branch (`gh workflow run ci.yml`: a push made with
# GITHUB_TOKEN starts no workflow). With --list nothing is merged: the branches that are behind main are printed, one
# per line, which is how the workflow finds out whether it has anything to do before it installs Rust.
# Needs git, jq and gh (GH_TOKEN), and cargo to merge; works on a detached HEAD and leaves it as it found it.
set -euo pipefail

push=false
list=false
only=""
for arg in "$@"; do
  case "$arg" in
    --push) push=true ;;
    --list) list=true ;;
    confirm/*) only=$arg ;;
    *) echo "usage: $0 [--push] [--list] [confirm/BRANCH]" >&2; exit 2 ;;
  esac
done
repo=${GITHUB_REPOSITORY:-$(gh repo view --json nameWithOwner --jq .nameWithOwner)}

# The open pull requests to main from a branch of this repository named confirm/..., opened by the bot.
# (The branch names are checked for their shape again before anything is done with them.)
prs=$(gh api "repos/$repo/pulls?state=open&base=main&per_page=100" --paginate \
  | jq -r --arg repo "$repo" '.[] | select(.head.repo.full_name == $repo and .user.login == "github-actions[bot]") | .head.ref | select(startswith("confirm/"))' \
  | sort -u)

git fetch --quiet --no-tags origin "+refs/heads/main:refs/remotes/origin/main"
behind=() skipped=()
while IFS= read -r branch; do
  [ -z "$branch" ] && continue
  [ -n "$only" ] && [ "$branch" != "$only" ] && continue
  if ! [[ "$branch" =~ ^confirm/[A-Za-z0-9._-]+$ ]]; then
    skipped+=("$branch: not a confirmation branch name")
    continue
  fi
  git fetch --quiet --no-tags origin "+refs/heads/$branch:refs/remotes/origin/$branch"
  if git merge-base --is-ancestor origin/main "origin/$branch"; then
    skipped+=("$branch: has main already")
    continue
  fi
  # Only the bot's own commits (the confirmation, and merges of main like this one): a person's work is not touched.
  if git log --format=%ae "origin/main..origin/$branch" | grep -qvxF "41898282+github-actions[bot]@users.noreply.github.com"; then
    skipped+=("$branch: has a commit of a person")
    continue
  fi
  behind+=("$branch")
done <<< "$prs"

if $list; then
  for s in "${behind[@]}"; do echo "$s"; done
  exit 0
fi

source "$(dirname "$0")/merge-main.sh"
merge_init

refreshed=() conflicts=() failed=()
for branch in "${behind[@]}"; do
  rc=0
  merge_main_into "$branch" confirm || rc=$?
  case $rc in
    0) ;;
    1) conflicts+=("$branch: $merge_why"); continue ;;
    3) skipped+=("$branch: $merge_why"); continue ;;
    *) failed+=("$branch: $merge_why"); continue ;;
  esac
  git "${BOT_GIT[@]}" commit --quiet --no-verify -m "Merge main into $branch" \
    -m "Made by the refresh-confirm-prs workflow: the generated files written again, the CHANGELOG line under Unreleased, the website row written again by cargo xtask carry-confirm."
  if $push; then
    if ! git push --quiet origin "HEAD:refs/heads/$branch"; then
      failed+=("$branch: the push was refused (the branch moved?)")
      continue
    fi
    # A push made with GITHUB_TOKEN starts no workflow: CI is started on the branch by hand.
    if ! gh workflow run ci.yml --repo "$repo" --ref "$branch"; then
      failed+=("$branch: pushed, but CI could not be started")
      continue
    fi
  fi
  refreshed+=("$branch ($(git rev-parse --short HEAD))")
done

for s in "${refreshed[@]}"; do echo "refreshed: $s"; done
for s in "${skipped[@]}"; do echo "left as it is: $s"; done
for s in "${conflicts[@]}"; do echo "NEEDS A PERSON: $s"; done
for s in "${failed[@]}"; do echo "FAILED: $s"; done
[ ${#failed[@]} -eq 0 ]
