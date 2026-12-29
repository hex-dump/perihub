#!/usr/bin/env python3
"""Builds and updates test-builds-manifest.json for the rolling `test-builds` prerelease.

Uses only the Python standard library so CI can run it without extra packages:
    python3 tools/test_builds_manifest.py stage ...
    python3 -I -m unittest discover -s tools -p 'test_*.py'
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import shutil
import subprocess
import sys
from collections.abc import Callable
from datetime import datetime, timedelta, timezone
from pathlib import Path

REPO = "hex-dump/perihub"
RELEASE_TAG = "test-builds"
MANIFEST_NAME = "test-builds-manifest.json"
SCHEMA_VERSION = 1
MAX_UNCERTAIN_RETENTION_DAYS = 30

SAFE_NAME = re.compile(r"^[A-Za-z0-9._-]+$")
REPO_RE = re.compile(r"^[A-Za-z0-9._-]+/[A-Za-z0-9._-]+$")
TAG_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$")
BRANCH_RE = re.compile(r"^[A-Za-z0-9._/-]{1,200}$")
GIT_REF_RE = re.compile(r"^(?:[0-9a-f]{40}|refs/(?:heads|tags|remotes/[A-Za-z0-9._-]+)/[A-Za-z0-9._/-]+)$")
RUN_URL_RE = re.compile(r"^https://github\.com/[A-Za-z0-9._/-]+$")
COMMIT_RE = re.compile(r"^[0-9a-f]{7,40}$")
FULL_COMMIT_RE = re.compile(r"^[0-9a-f]{40}$")
USB_ID_RE = re.compile(r"^[0-9a-f]{4}:[0-9a-f]{4}$")
TEST_LINE_RE = re.compile(r"^\s*Tests?:\s*(#\d{1,6}(?:\s*,\s*#\d{1,6})*)\s*$", re.I)

ASSET_SUFFIXES = {
    "windows-nsis": "x64-setup.exe",
    "linux-appimage": "amd64.AppImage",
    "linux-deb": "amd64.deb",
    "linux-flatpak": "x86_64.flatpak",
}


def download_prefix(repo: str = REPO, tag: str = RELEASE_TAG) -> str:
    return f"https://github.com/{repo}/releases/download/{tag}/"


def is_safe_filename(name: str) -> bool:
    """True when `name` is a plain single filename without path or control characters."""
    if not name or len(name) > 200 or name in (".", "..") or ".." in name:
        return False
    if name.startswith(".") or name.endswith((".", " ")):
        return False
    return bool(SAFE_NAME.fullmatch(name))


def is_valid_repo(repo: str) -> bool:
    if not REPO_RE.fullmatch(repo) or ".." in repo:
        return False
    owner, name = repo.split("/", 1)
    for part in (owner, name):
        if part.startswith(("-", ".")) or part.endswith("."):
            return False
    return True


def is_valid_tag(tag: str) -> bool:
    if not TAG_RE.fullmatch(tag) or ".." in tag or tag.endswith("."):
        return False
    return True


def is_valid_branch(branch: str) -> bool:
    if not BRANCH_RE.fullmatch(branch):
        return False
    if branch.startswith(("-", ".", "/")) or branch.endswith(("/", ".", ".lock")):
        return False
    if ".." in branch or "//" in branch or "/." in branch or ".lock/" in branch:
        return False
    return True


def is_valid_git_ref(ref: str) -> bool:
    if not GIT_REF_RE.fullmatch(ref):
        return False
    if ".." in ref or "//" in ref or "/." in ref or ".lock/" in ref:
        return False
    if ref.endswith(("/", ".", ".lock")):
        return False
    return True


def normalize_issues(raw: object) -> list[int]:
    if not isinstance(raw, list):
        return []
    found: set[int] = set()
    for item in raw:
        if type(item) is int and 1 <= item <= 999999:
            found.add(item)
    return sorted(found)


def normalize_usb_ids(raw: object) -> list[str]:
    if not isinstance(raw, list):
        return []
    found: set[str] = set()
    for item in raw:
        if isinstance(item, str):
            usb_id = item.strip().lower()
            if USB_ID_RE.fullmatch(usb_id):
                found.add(usb_id)
    return sorted(found)


def _parse_utc_timestamp(value: str | None) -> datetime | None:
    if not value or not isinstance(value, str):
        return None
    raw = value.strip()
    if not raw:
        return None
    try:
        dt = datetime.fromisoformat(raw.replace("Z", "+00:00"))
    except ValueError:
        return None
    if dt.tzinfo is None:
        return None
    return dt.astimezone(timezone.utc)


def _run_git(repo_dir: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", "-C", str(repo_dir), *args],
        capture_output=True,
        text=True,
        check=False,
    )


def resolve_git_commit(repo_dir: Path, ref: str | None) -> str | None:
    """Resolves a validated git ref or 40-char commit SHA to a full lowercase commit SHA."""
    if not ref or not is_valid_git_ref(ref):
        return None
    proc = _run_git(repo_dir, "rev-parse", "--verify", f"{ref}^{{commit}}")
    if proc.returncode != 0:
        return None
    sha = proc.stdout.strip().lower()
    return sha if FULL_COMMIT_RE.fullmatch(sha) else None


def is_shallow_repo(repo_dir: Path) -> bool | None:
    proc = _run_git(repo_dir, "rev-parse", "--is-shallow-repository")
    if proc.returncode != 0:
        return None
    out = proc.stdout.strip().lower()
    if out == "true":
        return True
    if out == "false":
        return False
    return None


def is_git_ancestor(
    repo_dir: Path,
    ancestor: str,
    descendant: str,
    *,
    shallow: bool | None = None,
) -> bool | None:
    """Returns True/False for git ancestry, or None when ancestry cannot be reliably determined."""
    anc = ancestor.strip().lower()
    desc = descendant.strip().lower()
    if not COMMIT_RE.fullmatch(anc) or not FULL_COMMIT_RE.fullmatch(desc):
        return None
    proc = _run_git(repo_dir, "merge-base", "--is-ancestor", anc, desc)
    if proc.returncode == 0:
        return True
    if proc.returncode == 1:
        return None if shallow is True else False
    # Exit code 128 commonly means `anc` is not in the object database. In a full non-shallow clone
    # where `desc` exists, a missing object cannot be an ancestor of `desc`.
    if shallow is None:
        shallow = is_shallow_repo(repo_dir)
    if shallow is False:
        desc_ok = _run_git(repo_dir, "cat-file", "-e", f"{desc}^{{commit}}").returncode == 0
        anc_ok = _run_git(repo_dir, "cat-file", "-e", f"{anc}^{{commit}}").returncode == 0
        if desc_ok and not anc_ok:
            return False
    return None


def should_retain_deleted_build(
    build: dict,
    *,
    repo_dir: Path | None,
    main_sha: str | None,
    latest_stable_sha: str | None,
    shallow: bool | None,
    now_dt: datetime | None,
    max_uncertain_age_days: int = MAX_UNCERTAIN_RETENTION_DAYS,
) -> bool:
    """Decides whether a deleted `test/*` branch's published build should remain in the manifest.

    - Confirmed in latest stable -> prune.
    - Confirmed on trusted main and not in latest stable -> keep until released.
    - Confirmed not on trusted main -> prune.
    - Uncertain ancestry -> preserve only previously linked builds within a bounded age window.
    """
    raw_commit = build.get("commit")
    if not isinstance(raw_commit, str):
        return False
    commit = raw_commit.strip().lower()
    if not COMMIT_RE.fullmatch(commit):
        return False

    in_stable: bool | None = None
    if repo_dir is not None and latest_stable_sha is not None:
        in_stable = is_git_ancestor(repo_dir, commit, latest_stable_sha, shallow=shallow)
        if in_stable is True:
            return False

    in_main: bool | None = None
    if repo_dir is not None and main_sha is not None:
        in_main = is_git_ancestor(repo_dir, commit, main_sha, shallow=shallow)
        if in_main is False:
            return False

    if in_main is True and in_stable is False:
        return True

    # Uncertain ancestry: conservatively preserve previously linked builds within a bounded age
    # window so transient ref/API failures do not drop active issue builds or accumulate orphans.
    is_linked = bool(normalize_issues(build.get("issues")) or normalize_usb_ids(build.get("usb_ids")))
    if not is_linked:
        return False
    built_dt = _parse_utc_timestamp(build.get("built_at") if isinstance(build.get("built_at"), str) else None)
    if built_dt is None or now_dt is None:
        return False
    age = now_dt - built_dt
    return timedelta(days=-1) <= age <= timedelta(days=max_uncertain_age_days)


def should_retain_prior_metadata(
    prior_build: dict,
    new_commit: str,
    *,
    repo_dir: Path | None = None,
    shallow: bool | None = None,
) -> bool:
    """Retains same-branch metadata only when the SHA matches or the prior commit is a proven ancestor."""
    raw_prior = prior_build.get("commit")
    if not isinstance(raw_prior, str):
        return False
    prior_commit = raw_prior.strip().lower()
    target_commit = new_commit.strip().lower()
    if not COMMIT_RE.fullmatch(prior_commit) or not COMMIT_RE.fullmatch(target_commit):
        return False
    if prior_commit == target_commit:
        return True
    if repo_dir is None:
        return False
    return is_git_ancestor(repo_dir, prior_commit, target_commit, shallow=shallow) is True


def parse_existing_manifest(raw: str) -> dict | None:
    """Parses and validates a prior manifest JSON string, returning None if invalid."""
    if not raw.strip():
        return None
    try:
        data = json.loads(raw)
    except json.JSONDecodeError:
        return None
    if (
        not isinstance(data, dict)
        or type(data.get("v")) is not int
        or data.get("v") != SCHEMA_VERSION
        or not isinstance(data.get("builds"), list)
        or not all(isinstance(b, dict) and isinstance(b.get("branch"), str) for b in data["builds"])
    ):
        return None
    return data


def extract_branch_messages_from_git(
    repo_dir: Path,
    commit: str,
    main_sha: str | None,
    latest_stable_sha: str | None,
    *,
    max_commits: int = 200,
) -> str:
    """Extracts commit messages for branch-specific commits of `commit` without leaking unrelated `main` commits.

    Walks `commit`'s first-parent line since `latest_stable_sha` (when available) and stops at the first
    commit on `main`'s first-parent line. When `commit` itself is on `main`'s first-parent line (fast-forward
    merge) and not yet in `latest_stable_sha`, inspects only `commit` itself.
    """
    raw_commit = commit.strip().lower()
    if not COMMIT_RE.fullmatch(raw_commit):
        return ""
    rev_proc = _run_git(repo_dir, "rev-parse", "--verify", f"{raw_commit}^{{commit}}")
    if rev_proc.returncode != 0:
        return ""
    commit_sha = rev_proc.stdout.strip().lower()
    if not FULL_COMMIT_RE.fullmatch(commit_sha) or main_sha is None or not FULL_COMMIT_RE.fullmatch(main_sha):
        return ""
    if latest_stable_sha is not None:
        if not FULL_COMMIT_RE.fullmatch(latest_stable_sha):
            return ""
        if is_git_ancestor(repo_dir, commit_sha, latest_stable_sha) is True:
            return ""

    chain_args = ["rev-list", "--first-parent", f"--max-count={max_commits}", commit_sha]
    if latest_stable_sha is not None:
        chain_args.append(f"^{latest_stable_sha}")
    chain_proc = _run_git(repo_dir, *chain_args)
    if chain_proc.returncode != 0:
        return ""
    chain = [line.strip().lower() for line in chain_proc.stdout.splitlines() if FULL_COMMIT_RE.fullmatch(line.strip().lower())]
    if not chain:
        return ""

    main_args = ["rev-list", "--first-parent", main_sha]
    if latest_stable_sha is not None:
        main_args.append(f"^{latest_stable_sha}")
    main_proc = _run_git(repo_dir, *main_args)
    if main_proc.returncode != 0:
        return ""
    main_fp = {line.strip().lower() for line in main_proc.stdout.splitlines() if FULL_COMMIT_RE.fullmatch(line.strip().lower())}

    own: list[str] = []
    for sha in chain:
        if sha in main_fp:
            break
        own.append(sha)
    if not own:
        own = chain[:1]

    log_proc = _run_git(repo_dir, "log", "--no-walk=unsorted", "--format=%B", *own, "--")
    if log_proc.returncode != 0:
        return ""
    return log_proc.stdout


def branch_slug(branch: str) -> str:
    """Turns a git branch name into a short safe lowercase filename segment."""
    clean = branch.strip().removeprefix("refs/heads/").removeprefix("test/")
    slug = re.sub(r"[^A-Za-z0-9._-]+", "-", clean)
    slug = re.sub(r"-{2,}", "-", slug).strip("._-").lower()
    if len(slug) > 60:
        slug = slug[:60].rstrip("._-")
    return slug or "build"


def asset_filename(branch: str, commit: str, kind: str) -> str:
    if kind not in ASSET_SUFFIXES:
        raise ValueError(f"unknown asset kind: {kind!r}")
    sha = commit.strip().lower()
    if not COMMIT_RE.fullmatch(sha):
        raise ValueError(f"invalid commit sha: {commit!r}")
    name = f"perihub-test-{branch_slug(branch)}-{sha[:7]}-{ASSET_SUFFIXES[kind]}"
    if not is_safe_filename(name):
        raise ValueError(f"generated unsafe filename: {name!r}")
    return name


def classify_asset(filename: str) -> str | None:
    lower = filename.lower()
    if lower.endswith(".exe"):
        return "windows-nsis"
    if lower.endswith(".appimage"):
        return "linux-appimage"
    if lower.endswith(".deb"):
        return "linux-deb"
    if lower.endswith(".flatpak"):
        return "linux-flatpak"
    return None


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(65536), b""):
            digest.update(chunk)
    return digest.hexdigest()


def extract_issues(commit_messages: str) -> list[int]:
    """Issue numbers named by `Test: #N` or `Tests: #N, #M` trailers, sorted and unique."""
    found: set[int] = set()
    for line in commit_messages.splitlines():
        if TEST_LINE_RE.fullmatch(line):
            found.update(int(n) for n in re.findall(r"#(\d{1,6})\b", line))
    return sorted(found)


def _devices_by_usb_id(raw_json: str) -> dict[str, set[str]]:
    if not raw_json.strip():
        return {}
    data = json.loads(raw_json)
    devices = data.get("devices", []) if isinstance(data, dict) else []
    by_id: dict[str, set[str]] = {}
    for entry in devices:
        if not isinstance(entry, dict):
            continue
        signature = json.dumps(entry, sort_keys=True, separators=(",", ":"))
        for raw_id in entry.get("usb_ids", []) or []:
            if not isinstance(raw_id, str):
                continue
            usb_id = raw_id.strip().lower()
            if USB_ID_RE.fullmatch(usb_id):
                by_id.setdefault(usb_id, set()).add(signature)
    return by_id


def extract_usb_ids(base_devices_json: str, head_devices_json: str) -> list[str]:
    """USB IDs added or modified in `head_devices_json` relative to `base_devices_json`."""
    try:
        head = _devices_by_usb_id(head_devices_json)
    except json.JSONDecodeError:
        return []
    try:
        base = _devices_by_usb_id(base_devices_json)
    except json.JSONDecodeError:
        base = {}
    return sorted(usb_id for usb_id, sigs in head.items() if base.get(usb_id) != sigs)


def stage_assets(
    input_dir: Path,
    output_dir: Path,
    branch: str,
    commit: str,
    repo: str = REPO,
    tag: str = RELEASE_TAG,
) -> list[dict]:
    """Copies recognized installer artifacts under unique branch+commit names with size and SHA-256."""
    output_dir.mkdir(parents=True, exist_ok=True)
    candidates: list[tuple[str, Path]] = []
    for path in sorted(p for p in input_dir.rglob("*") if p.is_file()):
        kind = classify_asset(path.name)
        if kind is not None:
            candidates.append((kind, path))
    if not candidates:
        raise ValueError(f"no test build assets found under {input_dir}")

    seen_kinds: set[str] = set()
    prefix = download_prefix(repo, tag)
    assets: list[dict] = []
    order = list(ASSET_SUFFIXES.keys())
    for kind, src in sorted(candidates, key=lambda item: (order.index(item[0]), item[1].name)):
        if kind in seen_kinds:
            raise ValueError(f"multiple assets found for kind {kind!r}")
        seen_kinds.add(kind)
        name = asset_filename(branch, commit, kind)
        dest = output_dir / name
        if src.resolve() != dest.resolve():
            shutil.copy2(src, dest)
        assets.append(
            {
                "name": name,
                "kind": kind,
                "url": f"{prefix}{name}",
                "size": dest.stat().st_size,
                "sha256": sha256_file(dest),
            }
        )
    return assets


def _asset_names_of(builds: list[dict]) -> set[str]:
    names: set[str] = set()
    for build in builds:
        for asset in build.get("assets", []) or []:
            name = asset.get("name")
            if isinstance(name, str) and is_safe_filename(name):
                names.add(name)
    return names


def update_manifest(
    existing: dict | None,
    new_build: dict,
    active_test_branches: set[str] | None,
    existing_release_assets: list[str] | None = None,
    now: str | None = None,
    retain_deleted_build: Callable[[dict], bool] | None = None,
    retain_prior_metadata: Callable[[dict], bool] | None = None,
) -> tuple[dict, list[str]]:
    """Merges `new_build` into `existing`, prunes deleted `test/*` branches, and lists assets to delete."""
    prior_builds: list[dict] = []
    if (
        isinstance(existing, dict)
        and type(existing.get("v")) is int
        and existing.get("v") == SCHEMA_VERSION
        and isinstance(existing.get("builds"), list)
    ):
        prior_builds = [b for b in existing["builds"] if isinstance(b, dict) and isinstance(b.get("branch"), str)]

    new_branch = new_build["branch"].removeprefix("refs/heads/")
    new_commit = new_build.get("commit") if isinstance(new_build.get("commit"), str) else ""
    kept: list[dict] = []
    removed: list[dict] = []
    prior_issues: set[int] = set()
    prior_usb_ids: set[str] = set()
    for build in prior_builds:
        branch = build["branch"].removeprefix("refs/heads/")
        if not is_valid_branch(branch):
            removed.append(build)
            continue
        if branch == new_branch:
            if should_retain_prior_metadata(build, new_commit) or (
                retain_prior_metadata is not None and retain_prior_metadata(build)
            ):
                prior_issues.update(normalize_issues(build.get("issues")))
                prior_usb_ids.update(normalize_usb_ids(build.get("usb_ids")))
            removed.append(build)
            continue
        if active_test_branches is not None and branch.startswith("test/") and branch not in active_test_branches:
            if retain_deleted_build is not None and retain_deleted_build(build):
                kept_build = dict(build)
                kept_build["branch"] = branch
                kept.append(kept_build)
            else:
                removed.append(build)
            continue
        kept.append(build)

    merged_build = dict(new_build)
    merged_build["branch"] = new_branch
    merged_build["issues"] = sorted(set(normalize_issues(new_build.get("issues"))) | prior_issues)
    merged_build["usb_ids"] = sorted(set(normalize_usb_ids(new_build.get("usb_ids"))) | prior_usb_ids)

    kept.append(merged_build)
    kept.sort(key=lambda b: b["branch"])
    kept.sort(key=lambda b: b.get("built_at", ""), reverse=True)

    keep_assets = {MANIFEST_NAME} | _asset_names_of(kept)
    delete_candidates = _asset_names_of(removed) - keep_assets
    if existing_release_assets is not None:
        for name in existing_release_assets:
            if is_safe_filename(name) and name.startswith("perihub-test-") and name not in keep_assets:
                delete_candidates.add(name)

    updated_at = now or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    manifest = {
        "v": SCHEMA_VERSION,
        "updated_at": updated_at,
        "builds": kept,
    }
    return manifest, sorted(delete_candidates)


def _read_optional(path: str | None) -> str:
    if not path:
        return ""
    p = Path(path)
    return p.read_text(encoding="utf-8") if p.is_file() else ""


def _read_lines(path: str | None) -> list[str] | None:
    if not path:
        return None
    p = Path(path)
    if not p.is_file():
        return None
    return [line.strip() for line in p.read_text(encoding="utf-8").splitlines() if line.strip()]


def cmd_stage(args: argparse.Namespace) -> int:
    repo = args.repo.strip()
    tag = args.tag.strip()
    branch = args.branch.strip().removeprefix("refs/heads/")
    commit = args.commit.strip().lower()
    if not is_valid_repo(repo):
        sys.exit(f"test_builds_manifest.py: invalid --repo {args.repo!r}")
    if not is_valid_tag(tag):
        sys.exit(f"test_builds_manifest.py: invalid --tag {args.tag!r}")
    if not is_valid_branch(branch):
        sys.exit(f"test_builds_manifest.py: invalid --branch {args.branch!r}")
    if not COMMIT_RE.fullmatch(commit):
        sys.exit(f"test_builds_manifest.py: invalid --commit {args.commit!r}")
    run_url = args.run_url.strip()
    if run_url and not RUN_URL_RE.fullmatch(run_url):
        sys.exit(f"test_builds_manifest.py: untrusted --run-url {run_url!r}")

    built_at_arg = args.built_at.strip()
    if built_at_arg:
        parsed_built_at = _parse_utc_timestamp(built_at_arg)
        if parsed_built_at is None:
            sys.exit(f"test_builds_manifest.py: invalid --built-at {args.built_at!r}")
        built_at = parsed_built_at.strftime("%Y-%m-%dT%H:%M:%SZ")
    else:
        parsed_built_at = datetime.now(timezone.utc)
        built_at = parsed_built_at.strftime("%Y-%m-%dT%H:%M:%SZ")

    main_ref = args.main_ref.strip()
    if main_ref and not is_valid_git_ref(main_ref):
        sys.exit(f"test_builds_manifest.py: invalid --main-ref {args.main_ref!r}")
    stable_ref = args.latest_stable_ref.strip()
    if stable_ref and not is_valid_git_ref(stable_ref):
        sys.exit(f"test_builds_manifest.py: invalid --latest-stable-ref {args.latest_stable_ref!r}")

    existing_assets = _read_lines(args.existing_assets_file)
    manifest_listed = existing_assets is not None and MANIFEST_NAME in existing_assets
    existing_manifest_path = Path(args.existing_manifest) if args.existing_manifest else None
    existing: dict | None = None
    if manifest_listed:
        if existing_manifest_path is None or not existing_manifest_path.is_file():
            sys.exit(
                f"test_builds_manifest.py: {MANIFEST_NAME} is listed in --existing-assets-file "
                "but --existing-manifest is missing"
            )
        try:
            existing_raw = existing_manifest_path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            existing_raw = ""
        existing = parse_existing_manifest(existing_raw)
        if existing is None:
            sys.exit(f"test_builds_manifest.py: invalid existing manifest {args.existing_manifest!r}")
    elif existing_manifest_path is not None and existing_manifest_path.is_file():
        try:
            existing_raw = existing_manifest_path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError):
            existing_raw = ""
        existing = parse_existing_manifest(existing_raw)

    repo_dir: Path | None = None
    main_sha: str | None = None
    latest_stable_sha: str | None = None
    shallow: bool | None = None
    if args.repo_dir:
        repo_dir = Path(args.repo_dir)
        if main_ref:
            main_sha = resolve_git_commit(repo_dir, main_ref)
        if stable_ref:
            latest_stable_sha = resolve_git_commit(repo_dir, stable_ref)
        shallow = is_shallow_repo(repo_dir)

    assets = stage_assets(
        input_dir=Path(args.input),
        output_dir=Path(args.output),
        branch=branch,
        commit=commit,
        repo=repo,
        tag=tag,
    )
    messages_text = _read_optional(args.messages_file)
    issues = extract_issues(messages_text)
    if (
        not messages_text.strip()
        and repo_dir is not None
        and main_sha is not None
        and is_git_ancestor(repo_dir, commit, main_sha, shallow=shallow) is True
    ):
        fallback_messages = extract_branch_messages_from_git(
            repo_dir,
            commit,
            main_sha,
            latest_stable_sha,
        )
        issues = extract_issues(fallback_messages)

    usb_ids = extract_usb_ids(_read_optional(args.base_devices), _read_optional(args.head_devices))

    new_build = {
        "branch": branch,
        "commit": commit,
        "built_at": built_at,
        "issues": issues,
        "usb_ids": usb_ids,
        "run_url": run_url,
        "assets": assets,
    }

    active_list = _read_lines(args.active_branches_file)
    active_set = (
        {
            b.removeprefix("refs/heads/")
            for b in active_list
            if is_valid_branch(b.removeprefix("refs/heads/"))
        }
        if active_list is not None
        else None
    )

    retain_deleted_build: Callable[[dict], bool] | None = None
    retain_prior_metadata: Callable[[dict], bool] | None = None
    if repo_dir is not None:
        def _retain(build: dict) -> bool:
            return should_retain_deleted_build(
                build,
                repo_dir=repo_dir,
                main_sha=main_sha,
                latest_stable_sha=latest_stable_sha,
                shallow=shallow,
                now_dt=parsed_built_at,
            )

        def _retain_prior(build: dict) -> bool:
            return should_retain_prior_metadata(
                build,
                commit,
                repo_dir=repo_dir,
                shallow=shallow,
            )

        retain_deleted_build = _retain
        retain_prior_metadata = _retain_prior

    manifest, delete_assets = update_manifest(
        existing=existing,
        new_build=new_build,
        active_test_branches=active_set,
        existing_release_assets=existing_assets,
        now=built_at,
        retain_deleted_build=retain_deleted_build,
        retain_prior_metadata=retain_prior_metadata,
    )

    published = next((b for b in manifest["builds"] if b["branch"] == branch), new_build)

    manifest_path = Path(args.write_manifest) if args.write_manifest else Path(args.output) / MANIFEST_NAME
    manifest_path.parent.mkdir(parents=True, exist_ok=True)
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")

    if args.write_delete_list:
        delete_path = Path(args.write_delete_list)
        delete_path.parent.mkdir(parents=True, exist_ok=True)
        content = ("\n".join(delete_assets) + "\n") if delete_assets else ""
        delete_path.write_text(content, encoding="utf-8")

    print(
        json.dumps(
            {
                "branch": branch,
                "commit": commit,
                "assets": [a["name"] for a in assets],
                "issues": published["issues"],
                "usb_ids": published["usb_ids"],
                "delete_assets": delete_assets,
            },
            indent=2,
        )
    )
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Build and update test-builds-manifest.json.")
    sub = parser.add_subparsers(dest="command", required=True)

    stage = sub.add_parser("stage", help="Rename artifacts, compute SHA-256, and update the manifest.")
    stage.add_argument("--input", required=True, help="Directory holding downloaded workflow artifacts.")
    stage.add_argument("--output", required=True, help="Directory where renamed assets are copied.")
    stage.add_argument("--branch", required=True, help="Branch name (e.g. test/foo-123).")
    stage.add_argument("--commit", required=True, help="Full or short lowercase commit SHA.")
    stage.add_argument("--built-at", default="", help="ISO-8601 UTC timestamp for the build.")
    stage.add_argument("--run-url", default="", help="GitHub Actions workflow run URL.")
    stage.add_argument("--base-devices", default="", help="Path to base site/devices.json.")
    stage.add_argument("--head-devices", default="", help="Path to branch site/devices.json.")
    stage.add_argument("--messages-file", default="", help="Path to commit messages for Test: #N extraction.")
    stage.add_argument("--existing-manifest", default="", help="Path to previous test-builds-manifest.json.")
    stage.add_argument("--active-branches-file", default="", help="Newline-separated active test/* branches.")
    stage.add_argument("--existing-assets-file", default="", help="Newline-separated assets on the release.")
    stage.add_argument("--repo-dir", default="", help="Git repository path for ancestry retention and fallback log.")
    stage.add_argument("--main-ref", default="", help="Trusted main git ref or 40-char commit SHA.")
    stage.add_argument("--latest-stable-ref", default="", help="Trusted latest stable release git ref or 40-char SHA.")
    stage.add_argument("--write-manifest", default="", help="Where to write updated test-builds-manifest.json.")
    stage.add_argument("--write-delete-list", default="", help="Where to write asset names to delete.")
    stage.add_argument("--repo", default=REPO, help="GitHub repository OWNER/NAME.")
    stage.add_argument("--tag", default=RELEASE_TAG, help="Rolling prerelease tag name.")
    stage.set_defaults(func=cmd_stage)

    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
