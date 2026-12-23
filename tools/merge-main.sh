# Sourced by tools/refresh-test-branches.sh and tools/refresh-confirm-prs.sh, not run by itself: main merged into a
# branch of the bot's, with the conflicts that have one right answer solved.
#
#   merge_init                      once: the helper scripts as they are here, the bot's name, the clean-up on exit
#   merge_main_into BRANCH MODE     MODE is "test" (a test/... branch) or "confirm" (a confirm/... branch)
#
# Both branches (origin/main and origin/BRANCH) are fetched by the caller. The merge is left staged and not
# committed, with the generated files written again, for the caller to commit and push. The result is the exit
# code, and merge_why says what happened in words:
#   0  merged, ready to commit
#   1  a conflict that has no right answer here: a file to solve by hand (or one of the steps that solve the others
#      refused the branch's content), the branch is as it was. This is a state of the branch, not an error
#   2  an error: git or the checks could not do their work (the merge did not start, CHANGELOG.md could not be written
#      again, its lint or cargo xtask gen failed), the branch is as it was
#   3  nothing left to merge: everything the branch has but its CHANGELOG entries is in main already
# Conflicts are solved only where there is one right answer: the generated files are taken from main and written again
# by cargo xtask gen, the files with generated blocks keep the lines of both sides (with the blocks emptied first in the
# three versions by tools/blank_generated.py, so that a count that differs is no conflict, and then written again),
# and CHANGELOG.md is main's with the branch's own entries moved to "## Unreleased" (tools/changelog_carry.py: a
# device on a branch is in no release yet). A confirm branch also has two files that every confirmation edits:
# site/index.html is main's with the rows the branch added written again the way `cargo xtask confirm` writes them,
# and crates/perihub-core/src/confirmed.rs keeps the lines of both and is put in order again (`cargo xtask
# carry-confirm`, which also runs when git merged them by itself, and then changes nothing).
# Needs git, python3 and cargo; works on a detached HEAD.

# Written whole by cargo xtask gen, and the files it writes blocks of (crates/xtask).
merge_whole=(site/devices.json site/catalog-index.json packaging/linux/70-perihub.rules app/preview/data.json app/src/lib/devices.generated.json)
merge_lines_of_both=(README.md docs/devices.md site/index.html packaging/linux/io.github.hex_dump.perihub.metainfo.xml)
# What every confirmation edits too (MODE confirm): cargo xtask carry-confirm writes the rows of the page again.
merge_confirm_lines_of_both=(crates/perihub-core/src/confirmed.rs)
merge_confirm_page=site/index.html

merge_in_list() { local f=$1; shift; for x in "$@"; do [ "$x" = "$f" ] && return 0; done; return 1; }

merge_init() {
  # The helpers as they are here, whatever the branches have: every script, since they import each other.
  helpers=$(mktemp -d)
  cp "$(dirname "${BASH_SOURCE[0]}")"/*.py "$helpers/"
  start=$(git rev-parse HEAD)
  trap 'git merge --abort 2>/dev/null || true; git checkout --quiet --detach "$start"; rm -rf "$helpers"' EXIT
  BOT_GIT=(-c user.name="github-actions[bot]" -c user.email="41898282+github-actions[bot]@users.noreply.github.com")
  MERGE_BOT_EMAIL="41898282+github-actions[bot]@users.noreply.github.com"
}

merge_abort() { git merge --abort 2>/dev/null || git reset --quiet --hard; }

# The callers run merge_main_into with "|| rc=$?", which turns `set -e` off inside it: every command whose failure
# matters is checked by hand, and ends here (an error, the branch as it was).
merge_error() { merge_abort; merge_why=$1; }

merge_main_into() {
  local branch=$1 mode=$2 f tmp mb rc conflicted unsolved=()
  merge_why=""
  git checkout --quiet --detach "origin/$branch" || { merge_error "the branch could not be checked out"; return 2; }
  if ! git "${BOT_GIT[@]}" merge --quiet --no-ff --no-commit origin/main > "$helpers/merge.log" 2>&1; then
    if ! git rev-parse -q --verify MERGE_HEAD > /dev/null 2>&1; then
      tail -n 20 "$helpers/merge.log" >&2
      merge_why="git merge failed"
      return 2
    fi
    conflicted=$(git diff --name-only --diff-filter=U) || { merge_error "the conflicts could not be listed"; return 2; }
    while IFS= read -r f; do
      [ -z "$f" ] && continue
      if [ "$f" = CHANGELOG.md ]; then
        continue  # written below, from the three versions
      elif [ "$mode" = confirm ] && [ "$f" = "$merge_confirm_page" ]; then
        # Main's page: the rows of the branch are written again below. (It fails when main deleted the file.)
        git checkout --quiet --theirs -- "$f" || { unsolved+=("$f"); continue; }
      elif merge_in_list "$f" "${merge_whole[@]}"; then
        git checkout --quiet --theirs -- "$f" || { unsolved+=("$f"); continue; }
      elif merge_in_list "$f" "${merge_lines_of_both[@]}" || { [ "$mode" = confirm ] && merge_in_list "$f" "${merge_confirm_lines_of_both[@]}"; }; then
        tmp=$(mktemp -d)
        git show ":1:$f" > "$tmp/base" 2>/dev/null || : > "$tmp/base"
        # One side deleted the file: there are no lines of both.
        if ! git show ":2:$f" > "$tmp/ours" || ! git show ":3:$f" > "$tmp/theirs"; then
          rm -rf "$tmp"
          unsolved+=("$f")
          continue
        fi
        if ! python3 "$helpers/blank_generated.py" "$tmp/base" "$tmp/ours" "$tmp/theirs"; then
          rm -rf "$tmp"
          merge_error "the generated blocks of $f could not be emptied"
          return 2
        fi
        # The exit code is the number of conflicts (solved by --union), or above 127 for an error.
        rc=0
        git merge-file --union -p "$tmp/ours" "$tmp/base" "$tmp/theirs" > "$f" || rc=$?
        rm -rf "$tmp"
        if [ "$rc" -gt 127 ]; then
          merge_error "git merge-file failed on $f"
          return 2
        fi
      else
        unsolved+=("$f")
        continue
      fi
      git add -- "$f" || { merge_error "$f could not be staged"; return 2; }
    done <<< "$conflicted"
    if [ ${#unsolved[@]} -gt 0 ]; then
      merge_abort
      merge_why="conflicts in ${unsolved[*]}"
      return 1
    fi
  fi
  if ! git rev-parse -q --verify MERGE_HEAD > /dev/null 2>&1; then
    merge_why="merge left no MERGE_HEAD"
    return 2
  fi
  # If everything except CHANGELOG.md is already in main (e.g. merged or cherry-picked via another branch),
  # there is nothing left on this branch to build.
  rc=0
  git diff --quiet origin/main -- . ':!CHANGELOG.md' || rc=$?
  if [ "$rc" -eq 0 ]; then
    merge_abort
    merge_why="already in main"
    return 3
  elif [ "$rc" -ne 1 ]; then
    merge_error "the merge could not be compared with main"
    return 2
  fi
  # CHANGELOG.md, conflict or not: main's, with the branch's entries under Unreleased.
  mb=$(git merge-base origin/main "origin/$branch") || { merge_error "no common commit with main"; return 2; }
  if ! git show "$mb:CHANGELOG.md" > "$helpers/base.md" || ! git show "origin/main:CHANGELOG.md" > "$helpers/main.md" \
    || ! git show "origin/$branch:CHANGELOG.md" > "$helpers/branch.md"; then
    merge_error "CHANGELOG.md could not be read"
    return 2
  fi
  if ! python3 "$helpers/changelog_carry.py" "$helpers/base.md" "$helpers/main.md" "$helpers/branch.md" > CHANGELOG.md \
    || ! git add CHANGELOG.md; then
    merge_error "CHANGELOG.md could not be written again"
    return 2
  fi
  if ! python3 tools/release.py lint > /dev/null 2>&1; then
    merge_abort
    merge_why="CHANGELOG.md does not pass the lint after the merge"
    return 2
  fi
  if [ "$mode" = confirm ]; then
    if ! git show "$mb:$merge_confirm_page" > "$helpers/base-page.html" \
      || ! git show "origin/$branch:$merge_confirm_page" > "$helpers/branch-page.html"; then
      merge_error "$merge_confirm_page could not be read"
      return 2
    fi
    if ! cargo xtask carry-confirm "$helpers/base-page.html" "$helpers/branch-page.html" > "$helpers/carry.log" 2>&1; then
      tail -n 5 "$helpers/carry.log" >&2
      merge_abort
      merge_why="the confirmation could not be written again on main: $(tail -n 1 "$helpers/carry.log")"
      return 1
    fi
  fi
  if ! cargo xtask gen > "$helpers/gen.log" 2>&1; then
    # Its end, for the person who takes over (to stderr: the summary lists only the outcomes).
    tail -n 30 "$helpers/gen.log" >&2
    merge_abort
    merge_why="cargo xtask gen failed after the merge"
    return 2
  fi
  git add -u || { merge_error "the merge could not be staged"; return 2; }
  return 0
}
