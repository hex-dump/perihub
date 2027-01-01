#!/usr/bin/env python3
"""Postprocess the Italian device catalog (dst/it/devices.html) to localize English notes and labels.

Translates English technical feature notes, guide blocks, and GitHub issue report labels
into natural Italian using the curated dictionary in italian_catalog_data.json (plus a strict
compositional fallback for structured DPI/brightness capability notes). Any untranslated or
mixed-language future content remains explicitly marked in English (lang="en" and "(in inglese)").

Usage:
    python site/essential/italian_catalog.py ../base ../preview
"""

from __future__ import annotations

import argparse
import html as html_lib
import json
import re
from pathlib import Path
from typing import Any

ESSENTIAL_DIR = Path(__file__).resolve().parent
DATA_PATH = ESSENTIAL_DIR / "italian_catalog_data.json"

_SPEC_ROW_RE = re.compile(
    r'(<div class="cat-spec-row"><dt>)(.*?)(</dt><dd)([^>]*)(>)(.*?)(</dd></div>)',
    re.S,
)
_GUIDE_ITEM_RE = re.compile(
    r'<div class="cat-guide"><strong class="cat-guide-title">(.*?)</strong>\s*<span>(.*?)</span></div>',
    re.S,
)
_LANG_EN_ATTR_RE = re.compile(r'\s*\blang=(["\'])en\1', re.I)
_ISSUE_LINK_RE = re.compile(
    r'(<a\b[^>]*\bhref=["\']https://github\.com/hex-dump/perihub/issues/\d+["\'][^>]*>)Issue #(\d+)(</a>)',
    re.I,
)
_DPI_CLAUSE_RE = re.compile(
    r'^DPI up to (\d+)(?:,\s*(polling rate(?: shown)?))?$',
    re.I,
)
_BRIGHTNESS_CLAUSE_RE = re.compile(r'^brightness of (.+)$', re.I)

_ENGLISH_DT_MAP: dict[str, str] = {
    "Note funzioni": "Note funzioni (in inglese)",
    "Note funzioni (in inglese)": "Note funzioni (in inglese)",
    "Guida": "Guida (in inglese)",
    "Guida (in inglese)": "Guida (in inglese)",
    "Note report": "Note report (in inglese)",
    "Note report (in inglese)": "Note report (in inglese)",
}


def _is_within(child: Path, parent: Path) -> bool:
    try:
        child.relative_to(parent)
        return True
    except ValueError:
        return False


def validate_paths(src: Path, dst: Path) -> tuple[Path, Path]:
    """Validate read-only src and existing essential output dst safely."""
    src_r = src.resolve()
    dst_r = dst.resolve()

    if not src_r.is_dir():
        raise ValueError(f"Source directory does not exist or is not a directory: {src_r}")
    if not dst_r.is_dir():
        raise ValueError(f"Destination directory does not exist or is not a directory: {dst_r}")

    repo_root = ESSENTIAL_DIR.parent.parent.resolve()
    cwd = Path.cwd().resolve()
    forbidden_exact = {
        Path("/"),
        Path("/tmp").resolve(),
        Path.home().resolve(),
        src_r,
        repo_root,
        cwd,
    }
    if dst_r in forbidden_exact:
        raise ValueError(f"Refusing unsafe destination directory: {dst_r}")
    if _is_within(dst_r, src_r) or _is_within(src_r, dst_r):
        raise ValueError(f"Destination must be separate from source: src={src_r}, dst={dst_r}")
    if _is_within(repo_root, dst_r) or _is_within(cwd, dst_r):
        raise ValueError(f"Refusing destination directory that contains repo/cwd: {dst_r}")

    target_file = dst_r / "it" / "devices.html"
    if not target_file.is_file():
        raise ValueError(f"Destination missing Italian catalog file: {target_file}")

    return src_r, dst_r


def load_translation_data(data_path: Path = DATA_PATH) -> dict[str, Any]:
    """Load the Italian catalog translation dictionary from JSON."""
    return json.loads(data_path.read_text(encoding="utf-8"))


def _normalize_key(text: str) -> str:
    return " ".join(html_lib.unescape(text).split())


def _translate_structured_note(text: str, data: dict[str, Any]) -> str | None:
    """Strict compositional translator for future Razer-style semicolon capability notes.

    Returns None if any clause is unrecognized so mixed/unknown text stays marked as English.
    """
    raw = text.strip()
    if not raw:
        return None
    has_period = raw.endswith(".")
    body = raw[:-1].strip() if has_period else raw
    clauses = [c.strip() for c in body.split(";")]
    if not clauses:
        return None

    zones_plural: dict[str, str] = data.get("structured_zones", {})
    zones_singular: dict[str, str] = data.get("structured_zones_singular", {})
    out_clauses: list[str] = []

    for clause in clauses:
        low = clause.lower()
        m_dpi = _DPI_CLAUSE_RE.match(clause)
        if m_dpi:
            dpi_max = m_dpi.group(1)
            poll = m_dpi.group(2)
            if poll is None:
                out_clauses.append(f"DPI fino a {dpi_max}")
            elif poll.lower() == "polling rate":
                out_clauses.append(f"DPI fino a {dpi_max}, polling rate")
            elif poll.lower() == "polling rate shown":
                out_clauses.append(f"DPI fino a {dpi_max}, polling rate mostrato")
            else:
                return None
            continue

        if low == "polling rate":
            out_clauses.append("polling rate")
            continue
        if low == "polling rate shown":
            out_clauses.append("polling rate mostrato")
            continue
        if low == "one colour, not saved":
            out_clauses.append("un colore, non salvato")
            continue
        if low == "battery shown":
            out_clauses.append("batteria mostrata")
            continue
        if low == "what the dongle light shows":
            out_clauses.append("indicazione della spia del dongle")
            continue
        if low == "no lighting":
            out_clauses.append("nessuna illuminazione")
            continue

        m_br = _BRIGHTNESS_CLAUSE_RE.match(clause)
        if m_br:
            parts_raw = m_br.group(1).strip()
            # Split "a, b and c" or "a and b" or "a"
            parts = [p.strip().lower() for p in re.split(r",\s*|\s+and\s+", parts_raw) if p.strip()]
            if not parts:
                return None
            if len(parts) == 1:
                if parts[0] not in zones_singular:
                    return None
                out_clauses.append(f"luminosità {zones_singular[parts[0]]}")
            else:
                if any(p not in zones_plural for p in parts):
                    return None
                it_parts = [zones_plural[p] for p in parts]
                joined = ", ".join(it_parts[:-1]) + " e " + it_parts[-1]
                out_clauses.append(f"luminosità di {joined}")
            continue

        return None

    result = "; ".join(out_clauses)
    if result and not result.startswith("DPI"):
        result = result[0].upper() + result[1:]
    if has_period:
        result += "."
    return result


def _translate_feature_text(raw_dd_html: str, data: dict[str, Any]) -> str | None:
    # Only translate plain-text notes (no embedded HTML tags).
    if "<" in raw_dd_html or ">" in raw_dd_html:
        return None
    key = _normalize_key(raw_dd_html)
    feature_notes: dict[str, str] = data.get("feature_notes", {})
    if key in feature_notes:
        return feature_notes[key]
    return _translate_structured_note(key, data)


def _strip_lang_en(attrs: str) -> str:
    return _LANG_EN_ATTR_RE.sub("", attrs)


def _ensure_lang_en(attrs: str) -> str:
    if _LANG_EN_ATTR_RE.search(attrs):
        return attrs
    return f'{attrs} lang="en"'


def _translate_guide_dd(
    raw_dd_html: str,
    data: dict[str, Any],
) -> tuple[str, str]:
    """Translate <div class="cat-guide"> items inside a Guida <dd>.

    Returns (new_dd_html, status) where status is one of:
    - "full": all guide items fully translated to Italian
    - "mixed": some items/parts translated and some fell back to English (marked lang="en")
    - "none": nothing translated (keep whole <dd lang="en">)
    """
    matches = list(_GUIDE_ITEM_RE.finditer(raw_dd_html))
    if not matches:
        return raw_dd_html, "none"

    # Verify the <dd> contains only guide divs and optional whitespace between them.
    cursor = 0
    for m in matches:
        if raw_dd_html[cursor : m.start()].strip():
            return raw_dd_html, "none"
        cursor = m.end()
    if raw_dd_html[cursor:].strip():
        return raw_dd_html, "none"

    guide_titles: dict[str, str] = data.get("guide_titles", {})
    guide_bodies: dict[str, str] = data.get("guide_bodies", {})

    rendered: list[str] = []
    fully_translated = 0
    any_translated = 0

    for m in matches:
        raw_title = m.group(1)
        raw_body = m.group(2)
        title_key = _normalize_key(raw_title)
        body_key = _normalize_key(raw_body)

        it_title = guide_titles.get(title_key)
        it_body = guide_bodies.get(body_key)

        if it_title is not None and it_body is not None:
            fully_translated += 1
            any_translated += 1
            rendered.append(
                f'<div class="cat-guide">'
                f'<strong class="cat-guide-title">{html_lib.escape(it_title, quote=True)}</strong> '
                f'<span>{html_lib.escape(it_body, quote=True)}</span>'
                f'</div>'
            )
        elif it_title is not None or it_body is not None:
            any_translated += 1
            title_html = (
                f'<strong class="cat-guide-title">{html_lib.escape(it_title, quote=True)}</strong>'
                if it_title is not None
                else f'<strong class="cat-guide-title" lang="en">{raw_title}</strong>'
            )
            body_html = (
                f'<span>{html_lib.escape(it_body, quote=True)}</span>'
                if it_body is not None
                else f'<span lang="en">{raw_body}</span>'
            )
            rendered.append(f'<div class="cat-guide">{title_html} {body_html}</div>')
        else:
            rendered.append(
                f'<div class="cat-guide" lang="en">'
                f'<strong class="cat-guide-title">{raw_title}</strong> '
                f'<span>{raw_body}</span>'
                f'</div>'
            )

    if fully_translated == len(matches):
        return "".join(rendered), "full"
    if any_translated == 0:
        return raw_dd_html, "none"
    return "".join(rendered), "mixed"


def translate_catalog_html(
    doc: str,
    data: dict[str, Any] | None = None,
) -> tuple[str, dict[str, int]]:
    """Translate English technical notes, guide blocks, and report labels in Italian devices.html."""
    if data is None:
        data = load_translation_data()

    dt_labels: dict[str, str] = data.get("dt_labels", {})
    issue_prefix: str = data.get("report_labels", {}).get("Issue #", "Segnalazione #")

    stats = {
        "feature_notes_translated": 0,
        "feature_notes_untranslated": 0,
        "guides_translated": 0,
        "guides_mixed": 0,
        "guides_untranslated": 0,
        "report_labels_translated": 0,
    }

    def _replace_row(m: re.Match[str]) -> str:
        prefix, dt_raw, dd_open, dd_attrs, dd_gt, dd_body, suffix = m.groups()
        dt_text = html_lib.unescape(dt_raw).strip()
        has_lang_en = bool(_LANG_EN_ATTR_RE.search(dd_attrs))

        # 1. Translate GitHub issue report labels inside "Prove di test" while preserving links.
        if dt_text == "Prove di test":
            new_body, count = _ISSUE_LINK_RE.subn(
                lambda im: f"{im.group(1)}{html_lib.escape(issue_prefix, quote=True)}{im.group(2)}{im.group(3)}",
                dd_body,
            )
            stats["report_labels_translated"] += count
            return f"{prefix}{dt_raw}{dd_open}{dd_attrs}{dd_gt}{new_body}{suffix}"

        # 2. Translate English guide blocks.
        if dt_text in ("Guida (in inglese)", "Guida") and (has_lang_en or dt_text == "Guida (in inglese)"):
            new_body, status = _translate_guide_dd(dd_body, data)
            if status == "full":
                stats["guides_translated"] += 1
                new_dt = html_lib.escape(dt_labels.get(dt_text, "Guida"), quote=True)
                new_attrs = _strip_lang_en(dd_attrs)
                return f"{prefix}{new_dt}{dd_open}{new_attrs}{dd_gt}{new_body}{suffix}"
            if status == "mixed":
                stats["guides_mixed"] += 1
                en_dt = html_lib.escape(_ENGLISH_DT_MAP.get(dt_text, "Guida (in inglese)"), quote=True)
                new_attrs = _strip_lang_en(dd_attrs)
                return f"{prefix}{en_dt}{dd_open}{new_attrs}{dd_gt}{new_body}{suffix}"
            stats["guides_untranslated"] += 1
            en_dt = html_lib.escape(_ENGLISH_DT_MAP.get(dt_text, "Guida (in inglese)"), quote=True)
            en_attrs = _ensure_lang_en(dd_attrs)
            return f"{prefix}{en_dt}{dd_open}{en_attrs}{dd_gt}{dd_body}{suffix}"

        # 3. Translate English feature / report notes.
        if dt_text in (
            "Note funzioni (in inglese)",
            "Note report (in inglese)",
            "Note funzioni",
            "Note report",
        ) and (has_lang_en or dt_text.endswith("(in inglese)")):
            translated = _translate_feature_text(dd_body, data)
            if translated is not None:
                stats["feature_notes_translated"] += 1
                new_dt = html_lib.escape(dt_labels.get(dt_text, dt_text), quote=True)
                new_attrs = _strip_lang_en(dd_attrs)
                new_body = html_lib.escape(translated, quote=True)
                return f"{prefix}{new_dt}{dd_open}{new_attrs}{dd_gt}{new_body}{suffix}"
            stats["feature_notes_untranslated"] += 1
            en_dt = html_lib.escape(_ENGLISH_DT_MAP.get(dt_text, dt_text), quote=True)
            en_attrs = _ensure_lang_en(dd_attrs)
            return f"{prefix}{en_dt}{dd_open}{en_attrs}{dd_gt}{dd_body}{suffix}"

        return m.group(0)

    updated = _SPEC_ROW_RE.sub(_replace_row, doc)
    return updated, stats


def apply(src: Path, dst: Path) -> dict[str, Any]:
    """Postprocess dst/it/devices.html in place while keeping src strictly read-only."""
    src_r, dst_r = validate_paths(Path(src), Path(dst))
    target = dst_r / "it" / "devices.html"
    original = target.read_text(encoding="utf-8")
    updated, stats = translate_catalog_html(original)
    changed = updated != original
    if changed:
        target.write_text(updated, encoding="utf-8")
    return {
        "src": str(src_r),
        "dst": str(dst_r),
        "file": str(target),
        "changed": changed,
        **stats,
    }


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Localize English technical notes and report labels in dst/it/devices.html."
    )
    parser.add_argument("src", type=Path, help="Legacy built site directory (read-only).")
    parser.add_argument("dst", type=Path, help="Essential output directory containing it/devices.html.")
    args = parser.parse_args(argv)
    result = apply(args.src, args.dst)
    print(
        f"Updated {result['file']}: "
        f"{result['feature_notes_translated']} feature notes, "
        f"{result['guides_translated']} guides, "
        f"{result['report_labels_translated']} report labels "
        f"(untranslated: {result['feature_notes_untranslated']} notes, "
        f"{result['guides_untranslated']} guides, {result['guides_mixed']} mixed)"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
