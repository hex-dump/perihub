#!/usr/bin/env python3
"""Production publisher for the essential PeriHub site.

Uses the legacy site/build.py as an input generator into a temporary directory,
then postprocesses it with site/essential/build.py, site/essential/localized_tools.py,
site/essential/italian.py, and site/essential/social.py, moving the finished site
into a fresh destination directory.

Usage:
    python3 site/essential/publish.py <release.json> <output_dir>
"""

from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ESSENTIAL_DIR = Path(__file__).resolve().parent
SITE_DIR = ESSENTIAL_DIR.parent
REPO_ROOT = SITE_DIR.parent

if str(ESSENTIAL_DIR) not in sys.path:
    sys.path.insert(0, str(ESSENTIAL_DIR))

import build as essential_build  # noqa: E402
import italian  # noqa: E402
import localized_tools  # noqa: E402
import social  # noqa: E402


def _is_within(child: Path, parent: Path) -> bool:
    try:
        child.relative_to(parent)
        return True
    except ValueError:
        return False


def _validate_out_dir(out: Path) -> Path:
    if out.is_symlink() or out.exists():
        raise ValueError(f"Output path already exists: {out}")
    out_r = out.resolve()
    cwd = Path.cwd().resolve()
    forbidden = {
        Path("/"),
        Path("/tmp").resolve(),
        Path.home().resolve(),
        REPO_ROOT.resolve(),
        SITE_DIR.resolve(),
        ESSENTIAL_DIR.resolve(),
        cwd,
    }
    if out_r in forbidden or _is_within(REPO_ROOT.resolve(), out_r) or _is_within(cwd, out_r):
        raise ValueError(f"Refusing unsafe output directory: {out_r}")
    if out_r.is_symlink() or out_r.exists():
        raise ValueError(f"Output path already exists: {out_r}")
    return out_r


def publish(release_json: Path, out_dir: Path) -> Path:
    """Build the legacy site into a temp dir, postprocess it, and publish to out_dir."""
    release_r = release_json.resolve()
    if not release_r.is_file():
        raise FileNotFoundError(f"Release JSON not found: {release_r}")
    out_r = _validate_out_dir(out_dir)

    with tempfile.TemporaryDirectory(prefix="perihub-publish-") as tmp:
        tmp_dir = Path(tmp)
        legacy_dir = tmp_dir / "legacy"
        stage_dir = tmp_dir / "site"
        report_path = tmp_dir / "migration-report.json"

        subprocess.run(
            [sys.executable, str(SITE_DIR / "build.py"), str(release_r), str(legacy_dir)],
            check=True,
        )
        essential_build.build_site(legacy_dir, stage_dir, report_path)
        localized_tools.apply_localized_tools(legacy_dir, stage_dir, report_path=report_path)
        italian.apply(legacy_dir, stage_dir)
        social.apply(stage_dir)

        out_r.parent.mkdir(parents=True, exist_ok=True)
        if out_dir.is_symlink() or out_dir.exists() or out_r.is_symlink() or out_r.exists():
            raise ValueError(f"Output path already exists: {out_r}")
        shutil.move(str(stage_dir), str(out_r))

    return out_r


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    if len(args) != 2:
        print(
            "Usage: python3 site/essential/publish.py <release.json> <output_dir>",
            file=sys.stderr,
        )
        return 2
    publish(Path(args[0]), Path(args[1]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
