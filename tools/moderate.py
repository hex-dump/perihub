#!/usr/bin/env python3
"""Removes ClickFix and malware download-and-execute payloads from issues and comments.

  moderate.py EVENT.json [--apply]
      Reads a GitHub Actions issue_comment or issues event JSON and scans untrusted text
      against high-confidence malware command patterns. Without --apply it prints what it
      would do without calling gh. With --apply it deletes matching comments (or wipes,
      closes and locks matching issues) and appends a maintainer report to
      GITHUB_STEP_SUMMARY.
"""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path
from urllib.parse import quote

DEFAULT_REPO = "hex-dump/perihub"
MAINTAINER = "hex-dump"
TRUSTED_ASSOCIATIONS = frozenset({"OWNER", "MEMBER", "COLLABORATOR"})
SAFE_INSTALLER_URLS = frozenset({"https://sh.rustup.rs"})

REMOVED_TITLE = "[Removed]"
REMOVED_BODY = "Removed automatically: contained a disallowed command pattern."

# Zero-width / invisible / soft-hyphen characters commonly used to break keyword matching.
_INVISIBLE_RE = re.compile(r"[\u200b\u200c\u200d\u2060\ufeff\u00ad]")
# Fullwidth ASCII (U+FF01..U+FF5E) and ideographic space (U+3000) -> plain ASCII.
_FULLWIDTH_TABLE = str.maketrans(
    {cp: cp - 0xFEE0 for cp in range(0xFF01, 0xFF5F)} | {0x3000: 0x20}
)
# PowerShell inline backtick (`) and Windows CMD caret (^) escapes inside words/flags/URLs.
# Does not touch newlines or markdown code fences (```).
_INLINE_ESCAPE_RE = re.compile(r"(?<=[A-Za-z0-9_:/.-])[`^](?=[A-Za-z0-9_:/.-])")

_URL_RE = re.compile(r"https?://[^\s'\"`)|;&<>]+", re.I)

# 1. powershell-iex-cradle
_PS_EXEC = r"\b(?:iex|Invoke-Expression)\b"
_PS_CRADLE = (
    r"(?:https?://"
    r"|\b(?:irm|iwr|Invoke-RestMethod|Invoke-WebRequest|DownloadString|DownloadFile|FromBase64String)\b"
    r"|\bNet\.WebClient\b)"
)
_PS_IEX_PATTERNS = (
    re.compile(rf"\biex\s*\(\s*(?:irm|iwr)\b", re.I),
    re.compile(rf"(?:{_PS_EXEC}[^\n]*{_PS_CRADLE}|{_PS_CRADLE}[^\n]*{_PS_EXEC})", re.I),
    re.compile(rf"(?:{_PS_EXEC}[\s\S]{{0,160}}{_PS_CRADLE}|{_PS_CRADLE}[\s\S]{{0,160}}{_PS_EXEC})", re.I),
)

# 2. powershell-encoded
_PS_ENCODED_RE = re.compile(
    r"\b(?:powershell(?:\.exe)?|pwsh(?:\.exe)?)\b[^\n]*?\s-"
    r"(?:(?:enc|encodedcommand|ec)\s+['\"]?[A-Za-z0-9+/=]{24,}"
    r"|e\s+['\"]?[A-Za-z0-9+/]{32,}={0,2}(?=\s|$|['\"`]))",
    re.I | re.M,
)

# 3. powershell-hidden-download
_PS_BIN_RE = re.compile(r"\b(?:powershell(?:\.exe)?|pwsh(?:\.exe)?)\b", re.I)
_PS_HIDDEN_OR_BYPASS_RE = re.compile(
    r"\s-(?:w(?:indowstyle)?\s+hidden|(?:ep|executionpolicy)\s+bypass)\b",
    re.I,
)
_PS_REMOTE_RE = re.compile(
    r"(?:https?://"
    r"|\b(?:irm|iwr|iex|Invoke-WebRequest|Invoke-RestMethod|Invoke-Expression"
    r"|DownloadString|DownloadFile|FromBase64String)\b)",
    re.I,
)

# 4. windows-lolbin-remote
_LOLBIN_PATTERNS = (
    re.compile(r"\bmshta(?:\.exe)?\s+[^\n]*(?:https?://|vbscript:|javascript:|about:)", re.I),
    re.compile(r"\bcertutil(?:\.exe)?\b[^\n]*[-/]urlcache\b", re.I),
    re.compile(r"\bbitsadmin(?:\.exe)?\b[^\n]*/transfer\b[^\n]*https?://", re.I),
    re.compile(r"\bregsvr32(?:\.exe)?\b[^\n]*/i:\s*https?://", re.I),
    re.compile(r"\brundll32(?:\.exe)?\b[^\n]*(?:javascript:|mshtml,RunHTMLApplication)", re.I),
    re.compile(r"\b(?:cscript|wscript)(?:\.exe)?\b[^\n]*https?://", re.I),
)

# 5. shell-pipe-exec
_SHELL_INTERP = r"(?:(?:ba|z|da|k|a)?sh|python3?|perl|ruby)"
_NO_CMD_SEP = r"(?:(?!&&|\|\|)[^\n|;])"
_SHELL_PIPE_PATTERNS = (
    re.compile(
        rf"\b(?:curl|wget)\b{_NO_CMD_SEP}*https?://{_NO_CMD_SEP}*"
        rf"\|\s*(?:base64\s+(?:-d|-D|--decode)\s*\|\s*)?(?:sudo\s+)?{_SHELL_INTERP}\b",
        re.I,
    ),
    re.compile(r"\b(?:ba|z|da|k|a)?sh\s+<\(\s*(?:curl|wget)\b[^\n)]*https?://[^\n)]*", re.I),
    re.compile(r"\beval\s+[\"']?\$\(\s*(?:curl|wget)\b[^\n)]*https?://[^\n)]*", re.I),
)

# 6. base64-pipe-exec
_BASE64_PIPE_RE = re.compile(
    rf"\becho\s+(?:-[neE]+\s+)?['\"]?[A-Za-z0-9+/=]{{32,}}['\"]?"
    rf"\s*\|\s*base64\s+(?:-d|-D|--decode)\s*\|\s*(?:sudo\s+)?{_SHELL_INTERP}\b",
    re.I,
)


def normalize_unicode(text: str) -> str:
    """Strip zero-width/invisible/soft-hyphen characters and normalize fullwidth ASCII."""
    return _INVISIBLE_RE.sub("", text).translate(_FULLWIDTH_TABLE)


def strip_obfuscation(text: str) -> str:
    """Strip inline PowerShell backtick and CMD caret escapes while keeping newlines and fences."""
    return _INLINE_ESCAPE_RE.sub("", normalize_unicode(text))


def _matches_powershell_hidden_download(text: str) -> bool:
    for line in text.splitlines():
        for match in _PS_BIN_RE.finditer(line):
            tail = line[match.end() :]
            if _PS_HIDDEN_OR_BYPASS_RE.search(tail) and _PS_REMOTE_RE.search(tail):
                return True
    return False


def _matches_shell_pipe_exec(text: str) -> bool:
    for pattern in _SHELL_PIPE_PATTERNS:
        for match in pattern.finditer(text):
            urls = [u.rstrip("/").lower() for u in _URL_RE.findall(match.group(0))]
            if urls and all(u in SAFE_INSTALLER_URLS for u in urls):
                continue
            return True
    return False


def _scan_variant(text: str) -> set[str]:
    matched: set[str] = set()
    if any(p.search(text) for p in _PS_IEX_PATTERNS):
        matched.add("powershell-iex-cradle")
    if _PS_ENCODED_RE.search(text):
        matched.add("powershell-encoded")
    if _matches_powershell_hidden_download(text):
        matched.add("powershell-hidden-download")
    if any(p.search(text) for p in _LOLBIN_PATTERNS):
        matched.add("windows-lolbin-remote")
    if _matches_shell_pipe_exec(text):
        matched.add("shell-pipe-exec")
    if _BASE64_PIPE_RE.search(text):
        matched.add("base64-pipe-exec")
    return matched


def scan_text(text: str) -> list[str]:
    """Return sorted unique rule IDs matched in `text` (checked against unicode-cleaned and
    obfuscation-stripped forms)."""
    if not text:
        return []
    cleaned = normalize_unicode(text)
    deobfuscated = strip_obfuscation(text)
    matched = _scan_variant(cleaned)
    if deobfuscated != cleaned:
        matched.update(_scan_variant(deobfuscated))
    return sorted(matched)


def is_trusted_author(item: dict) -> bool:
    """True for repository owners/members/collaborators, the maintainer account, or bots."""
    assoc = str(item.get("author_association") or "").upper()
    if assoc in TRUSTED_ASSOCIATIONS:
        return True
    user = item.get("user") or {}
    login = str(user.get("login") or "")
    if login == MAINTAINER or user.get("type") == "Bot" or login.endswith("[bot]"):
        return True
    return False


def resolve_repo(event: dict) -> str:
    env_repo = os.environ.get("GITHUB_REPOSITORY", "").strip()
    if env_repo:
        return env_repo
    repo_obj = event.get("repository") or {}
    full_name = str(repo_obj.get("full_name") or "").strip()
    return full_name or DEFAULT_REPO


def gh(*args: str) -> str:
    return subprocess.run(["gh", *args], capture_output=True, text=True, check=True).stdout


def _is_not_found_error(err: subprocess.CalledProcessError) -> bool:
    combined = f"{err.stderr or ''}\n{err.stdout or ''}"
    return bool(
        re.search(
            r'\bHTTP\s+(?:404|410)\b|"status"\s*:\s*"?(?:404|410)"?\b|\b(?:404\s+Not\s+Found|410\s+Gone)\b',
            combined,
            re.I,
        )
    )


def _gh_ignore_gone(*args: str) -> bool:
    """Run `gh`, returning False cleanly on HTTP 404/410 instead of failing."""
    try:
        gh(*args)
        return True
    except subprocess.CalledProcessError as err:
        if _is_not_found_error(err):
            return False
        raise


def write_step_summary(
    *,
    kind: str,
    number: int,
    login: str,
    rules: list[str],
    comment_id: int | None = None,
    is_pr: bool = False,
    already_removed: bool = False,
) -> None:
    summary_path = os.environ.get("GITHUB_STEP_SUMMARY", "").strip()
    if not summary_path:
        return
    target = f"PR #{number}" if is_pr else f"Issue #{number}"
    if kind == "issue_comment" and comment_id is not None:
        target = f"{target} (comment `{comment_id}`)"
    if kind == "issue_comment":
        action = "Comment already deleted (404)" if already_removed else "Deleted comment"
    else:
        action = (
            "Issue already removed (404/410)"
            if already_removed
            else "Replaced title/body, closed as `not_planned`, and locked as `spam`"
        )
    rule_list = ", ".join(f"`{r}`" for r in rules)
    report_url = f"https://github.com/contact/report-abuse?report={quote(login, safe='')}"
    lines = [
        "### Automated moderation action",
        "",
        f"- **Target**: {target}",
        f"- **Author**: `{login}`",
        f"- **Matched rules**: {rule_list}",
        f"- **Action**: {action}",
        f"- **Report abuse**: {report_url}",
        f"- **Block user**: `gh api -X PUT user/blocks/{login}`",
        "",
    ]
    with open(summary_path, "a", encoding="utf-8") as handle:
        handle.write("\n".join(lines))


def moderate_event(event: dict, apply: bool) -> dict:
    """Inspect a GitHub Actions `issue_comment` or `issues` event and moderate if matched."""
    repo = resolve_repo(event)
    issue = event.get("issue")
    comment = event.get("comment")
    if not isinstance(issue, dict):
        print("moderate: unsupported event payload (no issue object)")
        return {"action": "unsupported", "rules": []}

    number = int(issue["number"])
    is_pr = "pull_request" in issue

    if isinstance(comment, dict):
        comment_id = int(comment["id"])
        login = str((comment.get("user") or {}).get("login") or "unknown")
        if is_trusted_author(comment):
            print(f"#{number} comment {comment_id}: skipped trusted author ({login})")
            return {"action": "skip", "rules": []}
        rules = scan_text(str(comment.get("body") or ""))
        if not rules:
            print(f"#{number} comment {comment_id}: clean")
            return {"action": "clean", "rules": []}
        if not apply:
            print(
                f"#{number} comment {comment_id} by {login}: "
                f"matched {', '.join(rules)} (dry-run: would delete)"
            )
            return {"action": "dry_run_delete_comment", "rules": rules}
        deleted = _gh_ignore_gone("api", "-X", "DELETE", f"repos/{repo}/issues/comments/{comment_id}")
        status = "deleted" if deleted else "already deleted (404)"
        print(f"#{number} comment {comment_id} by {login}: matched {', '.join(rules)} ({status})")
        write_step_summary(
            kind="issue_comment",
            number=number,
            login=login,
            rules=rules,
            comment_id=comment_id,
            is_pr=is_pr,
            already_removed=not deleted,
        )
        return {"action": "delete_comment", "rules": rules, "already_removed": not deleted}

    login = str((issue.get("user") or {}).get("login") or "unknown")
    if is_trusted_author(issue):
        print(f"#{number}: skipped trusted author ({login})")
        return {"action": "skip", "rules": []}
    text = f"{issue.get('title') or ''}\n{issue.get('body') or ''}"
    rules = scan_text(text)
    if not rules:
        print(f"#{number}: clean")
        return {"action": "clean", "rules": []}
    if not apply:
        print(
            f"#{number} by {login}: "
            f"matched {', '.join(rules)} (dry-run: would remove and lock)"
        )
        return {"action": "dry_run_remove_issue", "rules": rules}
    patched = _gh_ignore_gone(
        "api",
        "-X",
        "PATCH",
        f"repos/{repo}/issues/{number}",
        "-f",
        f"title={REMOVED_TITLE}",
        "-f",
        f"body={REMOVED_BODY}",
        "-f",
        "state=closed",
        "-f",
        "state_reason=not_planned",
    )
    locked = False
    if patched:
        locked = _gh_ignore_gone(
            "api",
            "-X",
            "PUT",
            f"repos/{repo}/issues/{number}/lock",
            "-f",
            "lock_reason=spam",
        )
    status = "removed and locked" if (patched and locked) else (
        "removed (lock returned 404/410)" if patched else "already removed (404/410)"
    )
    print(f"#{number} by {login}: matched {', '.join(rules)} ({status})")
    write_step_summary(
        kind="issues",
        number=number,
        login=login,
        rules=rules,
        is_pr=is_pr,
        already_removed=not patched,
    )
    return {"action": "remove_issue", "rules": rules, "already_removed": not patched}


def main(argv: list[str] | None = None) -> None:
    args = list(sys.argv[1:] if argv is None else argv)
    apply = "--apply" in args
    positional = [a for a in args if a != "--apply"]
    if len(positional) != 1 or positional[0].startswith("-"):
        sys.exit(__doc__)
    event = json.loads(Path(positional[0]).read_text(encoding="utf-8"))
    moderate_event(event, apply=apply)


if __name__ == "__main__":
    main()
