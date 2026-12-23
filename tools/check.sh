#!/usr/bin/env bash
# Local mirror of .github/workflows/ci.yml: run it before pushing, so GitHub CI has nothing left to find.
# It runs every step (no stop at the first failure), so one run shows every problem, then exits non-zero. The
# frontend and the tools tests run beside the cargo steps; their output is printed at the end.
#   tools/check.sh              steps for what differs from origin/main
#   tools/check.sh --all        every step, whatever changed
#   tools/check.sh --no-frontend  skip npm
set -euo pipefail
cd "$(dirname "$0")/.."

all=0
frontend=1
for arg in "$@"; do
    case "$arg" in
        --all) all=1 ;;
        --no-frontend) frontend=0 ;;
        -h|--help) sed -n '2,6p' "$0"; exit 0 ;;
        *) echo "unknown option: $arg" >&2; exit 2 ;;
    esac
done

# Same idea as the "What changed" step of ci.yml: the same path patterns, applied to the diff against
# origin/main (committed, uncommitted and new files). Without origin/main everything runs. grep without -q:
# with pipefail, -q quitting early could make echo die of SIGPIPE and read as "no match".
run_rust=1
run_frontend=1
run_generated=1
if [ "$all" -eq 0 ] && git rev-parse --verify -q origin/main > /dev/null; then
    changed=$( { git diff --name-only origin/main; git ls-files --others --exclude-standard; } | sort -u)
    if [ -n "$changed" ]; then
        echo "$changed" | grep -E '^(Cargo\.(toml|lock)|rustfmt\.toml|\.cargo/|crates/|app/src-tauri/|packaging/|docs/protocols/|\.github/actions/|\.github/workflows/ci\.yml$)' > /dev/null || run_rust=0
        echo "$changed" | grep -v '^app/src-tauri/' | grep -E '^(app/|\.github/workflows/ci\.yml$)' > /dev/null || run_frontend=0
        echo "$changed" | grep -E '^(Cargo\.(toml|lock)$|crates/|README\.md$|docs/devices\.md$|site/(index\.html|devices\.json|catalog-index\.json)$|app/src/lib/devices\.generated\.json$|app/preview/catalog\.generated\.ts$|packaging/linux/(70-perihub\.rules|io\.github\.hex_dump\.perihub\.metainfo\.xml)$|\.github/workflows/ci\.yml$)' > /dev/null || run_generated=0
    fi
fi
[ "$frontend" -eq 0 ] && run_frontend=0

failed=()
summary=()

# step NAME CMD...: run it, time it, remember the result, never abort the script.
step() {
    local name=$1; shift
    echo; echo "==> $name"
    local start=$SECONDS rc=0
    "$@" || rc=$?
    local took=$((SECONDS - start))
    if [ "$rc" -eq 0 ]; then
        summary+=("ok       ${took}s  $name")
    else
        summary+=("FAILED   ${took}s  $name")
        failed+=("$name")
    fi
}

# beside NAME CMD...: like step, in the background; finish_beside waits for them and prints what they said.
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT
beside_names=()
beside_pids=()
beside() {
    local name=$1 log="$logs/${#beside_names[@]}"; shift
    echo; echo "==> $name (in the background)"
    (
        start=$SECONDS rc=0
        "$@" > "$log" 2>&1 || rc=$?
        echo "$((SECONDS - start))" > "$log.time"
        exit "$rc"
    ) &
    beside_names+=("$name")
    beside_pids+=($!)
}

finish_beside() {
    local i rc
    for i in "${!beside_names[@]}"; do
        rc=0
        wait "${beside_pids[$i]}" || rc=$?
        echo; echo "==> ${beside_names[$i]}"
        cat "$logs/$i"
        if [ "$rc" -eq 0 ]; then
            summary+=("ok       $(cat "$logs/$i.time")s  ${beside_names[$i]}")
        else
            summary+=("FAILED   $(cat "$logs/$i.time" 2> /dev/null || echo '?')s  ${beside_names[$i]}")
            failed+=("${beside_names[$i]}")
        fi
    done
}

skip() {
    echo; echo "==> $1: skipped ($2)"
    summary+=("skipped  -     $1 ($2)")
}

# Windows-only code (#[cfg(windows)]) is invisible to the Linux clippy. CI lints with windows-latest (MSVC);
# the gnu target is a close proxy for cfg(windows) lints and cross-checks from Linux in ~16 s.
windows_clippy() {
    cargo clippy --workspace --all-targets --target x86_64-pc-windows-gnu -- -D warnings
}

frontend_steps() {
    # npm ci only when node_modules is missing or older than the lock file.
    if [ ! -d app/node_modules ] || [ app/package-lock.json -nt app/node_modules ]; then
        (cd app && npm ci) || return 1
    fi
    # Not into app/dist, which the cargo steps read at the same time.
    (cd app && npm run check && npm test && npm run build -- --outDir "$logs/dist" --emptyOutDir)
}

if [ "$run_frontend" -eq 1 ]; then
    beside "frontend (npm ci/check/test/build)" frontend_steps
else
    skip "frontend" "nothing under app/ changed or --no-frontend, use --all"
fi
beside "tools tests" python3 -I -m unittest discover -s tools -p "test_*.py"

# Many tests only wait for a timeout: more of them at once than there are cores, as in ci.yml.
export RUST_TEST_THREADS="${RUST_TEST_THREADS:-$(($(nproc) * 2 > 16 ? $(nproc) * 2 : 16))}"

if [ "$run_rust" -eq 1 ]; then
    # Tauri's generate_context! expects frontendDist (app/dist) to exist when compiling app/src-tauri.
    mkdir -p app/dist
    step "cargo fmt" cargo fmt --all --check
    step "clippy (Linux)" cargo clippy --workspace --all-targets -- -D warnings
    if ! command -v x86_64-w64-mingw32-gcc > /dev/null; then
        echo "WARNING: x86_64-w64-mingw32-gcc not found (hidapi's build script needs it): sudo pacman -S mingw-w64-gcc" >&2
        skip "clippy (Windows)" "mingw-w64-gcc missing"
    elif ! rustup target list --installed 2> /dev/null | grep -qx x86_64-pc-windows-gnu; then
        echo "WARNING: Rust target x86_64-pc-windows-gnu missing: rustup target add x86_64-pc-windows-gnu" >&2
        skip "clippy (Windows)" "rustup target missing"
    else
        step "clippy (Windows, gnu target)" windows_clippy
    fi
    step "cargo test" cargo test --workspace
else
    skip "Rust steps" "no Rust-relevant path changed, use --all"
fi

if [ "$run_rust" -eq 1 ] || [ "$run_generated" -eq 1 ]; then
    step "cargo xtask check" cargo xtask check
else
    skip "cargo xtask check" "no generated output or Rust source changed, use --all"
fi

step "CHANGELOG lint" python3 tools/release.py lint
finish_beside

echo; echo "==> Summary"
printf '%s\n' "${summary[@]}"
if [ "${#failed[@]}" -gt 0 ]; then
    echo; echo "FAILED: ${failed[*]}" >&2
    exit 1
fi
echo; echo "All checks passed."
