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
import sys
from datetime import datetime, timezone
from pathlib import Path

REPO = "hex-dump/perihub"
RELEASE_TAG = "test-builds"
MANIFEST_NAME = "test-builds-manifest.json"
SCHEMA_VERSION = 1

SAFE_NAME = re.compile(r"^[A-Za-z0-9._-]+$")
COMMIT_RE = re.compile(r"^[0-9a-f]{7,40}$")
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
) -> tuple[dict, list[str]]:
    """Merges `new_build` into `existing`, prunes deleted `test/*` branches, and lists assets to delete."""
    prior_builds: list[dict] = []
    if isinstance(existing, dict) and existing.get("v") == SCHEMA_VERSION and isinstance(existing.get("builds"), list):
        prior_builds = [b for b in existing["builds"] if isinstance(b, dict) and isinstance(b.get("branch"), str)]

    kept: list[dict] = []
    removed: list[dict] = []
    for build in prior_builds:
        branch = build["branch"].removeprefix("refs/heads/")
        if branch == new_build["branch"]:
            removed.append(build)
            continue
        if active_test_branches is not None and branch.startswith("test/") and branch not in active_test_branches:
            removed.append(build)
            continue
        kept.append(build)

    kept.append(new_build)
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
    branch = args.branch.strip().removeprefix("refs/heads/")
    commit = args.commit.strip().lower()
    if not branch:
        sys.exit("test_builds_manifest.py: --branch must not be empty")
    if not COMMIT_RE.fullmatch(commit):
        sys.exit(f"test_builds_manifest.py: invalid --commit {args.commit!r}")
    run_url = args.run_url.strip()
    if run_url and not run_url.startswith("https://github.com/"):
        sys.exit(f"test_builds_manifest.py: untrusted --run-url {run_url!r}")

    assets = stage_assets(
        input_dir=Path(args.input),
        output_dir=Path(args.output),
        branch=branch,
        commit=commit,
        repo=args.repo,
        tag=args.tag,
    )
    issues = extract_issues(_read_optional(args.messages_file))
    usb_ids = extract_usb_ids(_read_optional(args.base_devices), _read_optional(args.head_devices))
    built_at = args.built_at.strip() or datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    new_build = {
        "branch": branch,
        "commit": commit,
        "built_at": built_at,
        "issues": issues,
        "usb_ids": usb_ids,
        "run_url": run_url,
        "assets": assets,
    }

    existing_raw = _read_optional(args.existing_manifest)
    existing: dict | None = None
    if existing_raw.strip():
        try:
            existing = json.loads(existing_raw)
        except json.JSONDecodeError:
            existing = None

    active_list = _read_lines(args.active_branches_file)
    active_set = {b.removeprefix("refs/heads/") for b in active_list} if active_list is not None else None
    existing_assets = _read_lines(args.existing_assets_file)

    manifest, delete_assets = update_manifest(
        existing=existing,
        new_build=new_build,
        active_test_branches=active_set,
        existing_release_assets=existing_assets,
        now=built_at,
    )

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
                "issues": issues,
                "usb_ids": usb_ids,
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
    stage.add_argument("--write-manifest", default="", help="Where to write updated test-builds-manifest.json.")
    stage.add_argument("--write-delete-list", default="", help="Where to write asset names to delete.")
    stage.add_argument("--repo", default=REPO, help="GitHub repository OWNER/NAME.")
    stage.add_argument("--tag", default=RELEASE_TAG, help="Rolling prerelease tag name.")
    stage.set_defaults(func=cmd_stage)

    args = parser.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
