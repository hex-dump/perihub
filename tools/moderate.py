#!/usr/bin/env python3
"""Removes ClickFix and malware download-and-execute payloads from issues and comments.

  moderate.py EVENT.json [--apply]
      Reads a GitHub Actions issue_comment or issues event JSON and scans untrusted text
      against high-confidence malware command patterns. Without --apply it prints what it
      would do without calling gh. With --apply it appends a maintainer report with a
      defanged copy of the text to GITHUB_STEP_SUMMARY, then deletes matching comments
      (or wipes, closes and locks matching issues).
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
# Official installers people are told to run in one line: the exact host and path, see _drop_safe_installers.
SAFE_INSTALLER_URLS = (
    "sh.rustup.rs",
    "get.scoop.sh",
    "get.docker.com",
    "tailscale.com/install.sh",
    "astral.sh/uv/install.sh",
    "astral.sh/uv/install.ps1",
    "community.chocolatey.org/install.ps1",
    "raw.githubusercontent.com/Homebrew/install/HEAD/install.sh",
)
# This repository's own files, on main and on the release tags only: under any other ref (a commit, refs/pull/N)
# raw.githubusercontent.com also serves what a stranger pushed to a fork.
SAFE_REPO_RE = (
    r"raw\.githubusercontent\.com/hex-dump/perihub/(?:(?:refs/heads/)?main|HEAD|(?:refs/tags/)?v\d+\.\d+\.\d+)"
    r"/(?!\S*\.\.)[\w./-]+"
)
# How much of a removed text the step summary keeps.
COPY_LIMIT = 2000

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
# An HTML tag, which GitHub does not show: "ie<b></b>x" reads "iex". An autolink (<https://...>) is not one.
_HTML_TAG_RE = re.compile(r"</?[A-Za-z][A-Za-z0-9-]*(?:[\s/](?:[^<>\"']|\"[^\"]{0,200}\"|'[^']{0,200}'){0,200})?>")

# A comment can be 65,536 characters on one line, so no pattern may look for "A ... B" by itself: from each A it
# would read the rest of the text again. The rules below look for A, then for B after the first A of the line (or
# after each separator), so every character is read a fixed number of times.

_SCHEME_RE = re.compile(r"https?://", re.I)
# A host written without https://. The last label is letters only: 8.5.0 is a version.
_LABELS = r"(?:[a-z0-9](?:[a-z0-9-]{0,62})\.){1,10}"
_HOST = rf"(?:{_LABELS}[a-z]{{2,24}}(?![\w-])|\d{{1,3}}(?:\.\d{{1,3}}){{3}}(?=[:/]))"
_BARE_HOST_RE = re.compile(rf"(?<=[\s'\"@]){_HOST}", re.I)

# 1. powershell-iex-cradle: Invoke-Expression as it is run (piped to, or with an argument) near anything remote, or
# just named (an alias, & "iex") near a download with its address. Talk about it with a link is neither.
_PS_EXEC_NAME_RE = re.compile(r"\b(?:iex|Invoke-Expression)\b", re.I)
_PS_DOWNLOAD_RE = re.compile(
    rf"\b(?:irm|iwr|curl|wget|Invoke-RestMethod|Invoke-WebRequest)\s+(?:-\w+\s+){{0,4}}[\"'(]?(?:https?:|\$|{_HOST})"
    r"|\b(?:DownloadString|DownloadFile|FromBase64String)\s*\(",
    re.I,
)
_PS_EXEC_RE = re.compile(
    r"\|\s*(?:[&.]\s*)?(?:iex|Invoke-Expression)\b"
    r"|\b(?:iex|Invoke-Expression)\b(?:\s*[$@{\[]|\s*\((?![\w-]{0,40}\))|\s+[\"'&]|\s+-c)",
    re.I,
)
_PS_CRADLE_RE = re.compile(
    r"https?://"
    r"|\b(?:irm|iwr|curl|wget|Invoke-RestMethod|Invoke-WebRequest|DownloadString|DownloadFile|FromBase64String)\b"
    r"|\bNet\.WebClient\b",
    re.I,
)
_PS_WINDOW = 160  # characters between the two when they are on different lines

# 2. powershell-encoded
_PS_BIN_RE = re.compile(r"\b(?:powershell(?:\.exe)?|pwsh(?:\.exe)?)\b", re.I)
_PS_ENCODED_ARG_RE = re.compile(
    r"\s-(?:(?:enc|encodedcommand|ec)\s+['\"]?[A-Za-z0-9+/=]{24,}"
    r"|e\s+['\"]?[A-Za-z0-9+/]{32,}={0,2}(?=\s|$|['\"`]))",
    re.I,
)

# 3. powershell-hidden-download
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

# 4. windows-lolbin-remote: the program, then what must follow it on the line, in order.
_LOLBIN_RULES = tuple(
    tuple(re.compile(p, re.I) for p in patterns)
    for patterns in (
        (r"\bmshta(?:\.exe)?(?=\s)", r"https?://|vbscript:|javascript:|about:"),
        (r"\bcertutil(?:\.exe)?\b", r"[-/]urlcache\b"),
        (r"\bbitsadmin(?:\.exe)?\b", r"/transfer\b", r"https?://"),
        (r"\bregsvr32(?:\.exe)?\b", r"/i:\s*https?://"),
        (r"\brundll32(?:\.exe)?\b", r"javascript:|mshtml,RunHTMLApplication"),
        (r"\b(?:cscript|wscript)(?:\.exe)?\b", r"https?://"),
        (r"\bmsiexec(?:\.exe)?\b", r"\s[-/](?:i|package|a|p|j[mu]?)\s*[\"']?https?://"),
    )
)
# mshta with a host and no scheme. "mshta page.hta" is a local file.
_MSHTA_HOST_RE = re.compile(
    rf"\bmshta(?:\.exe)?[ \t]+[\"']?(?:\\\\|//)?(?:{_HOST}(?=[:/\\])|{_LABELS}(?!(?:hta|html?|exe|js|vbs|dll)\b)[a-z]{{2,24}}(?![\w.-]))",
    re.I,
)

# 5. shell-pipe-exec
_SHELL_INTERP = r"(?:(?:ba|z|da|k|a)?sh|python3?|perl|ruby)"
_SUDO = r"(?:sudo(?:\s+(?:-[ugh]\s+\w[\w-]*|-[\w=-]+)){0,6}\s+)?"
_BASE64_DECODE = r"base64\s+(?:-d|-D|--decode)\s*\|\s*"
_CMD_SEP_RE = re.compile(r"&&|\|\||[\n|;]")
_FETCH_RE = re.compile(r"\b(?:curl|wget)(?:\.exe)?\b", re.I)
# "| python3 -m json.tool" only prints what it reads.
_PIPE_TO_SHELL_RE = re.compile(
    rf"\|&?\s*(?:{_BASE64_DECODE})?{_SUDO}(?:/(?:usr/)?(?:local/)?bin/)?(?:env\s+)?{_SHELL_INTERP}\b(?!\s+-m\s+json\.tool\b)",
    re.I,
)
# bash <(curl ...), bash -c "$(curl ...)", eval "$(curl ...)" and the same with backticks.
_SHELL_SUBST_RE = re.compile(
    rf"(?:\b{_SHELL_INTERP}\s+(?:-[\w-]+\s+){{0,4}}(?:<\(|-\w*c\s+[\"']?(?:\$\(|`))|\beval\s+[\"']?(?:\$\(|`))"
    r"\s*(?:sudo\s+)?(?:curl|wget)(?:\.exe)?\b",
    re.I,
)
_SUBST_END_RE = re.compile(r"[\n)`]")

# 6. base64-pipe-exec
_BASE64_PIPE_RE = re.compile(
    rf"\becho\s+(?:-[neE]+\s+)?['\"]?[A-Za-z0-9+/=]{{32,}}['\"]?"
    rf"\s*\|\s*{_BASE64_DECODE}{_SUDO}{_SHELL_INTERP}\b",
    re.I,
)

# The usual one-line forms of the safe installers: one URL, and only options that do not change where the text comes
# from (no --proxy, --config, --insecure...).
_SAFE_URL = (
    rf"['\"]?(?:https://)?(?:(?:{'|'.join(re.escape(u) for u in SAFE_INSTALLER_URLS if '/' in u)})"
    rf"|(?:{'|'.join(re.escape(u) for u in SAFE_INSTALLER_URLS if '/' not in u)})/?|{SAFE_REPO_RE})['\"]?"
)
_SAFE_OPTIONS = (
    r"(?:\s+(?:-[fsSLgq]{1,6}|-q?O\s?-|--(?:fail|silent|show-error|location|quiet|https-only|tlsv1\.[23]"
    r"|proto(?:-redir)?[ =]['\"]?=https['\"]?)(?![\w-]))){0,8}"
)
_SAFE_FETCH = rf"(?:curl|wget){_SAFE_OPTIONS}\s+{_SAFE_URL}{_SAFE_OPTIONS}"
_PS_IEX = r"(?i:iex|Invoke-Expression)"
_PS_USEB = r"(?:\s+-(?i:useb|UseBasicParsing))?"
_SAFE_IRM = rf"(?i:irm|iwr|Invoke-RestMethod|Invoke-WebRequest){_PS_USEB}(?:\s+-(?i:Uri))?\s+{_SAFE_URL}{_PS_USEB}"
_SAFE_WEBCLIENT = rf"\((?i:New-Object\s+(?:System\.)?Net\.WebClient)\)\.(?i:DownloadString)\(\s*{_SAFE_URL}\s*\)"
# Nothing that PowerShell would add to the command it runs.
_PS_ENDS = r"(?!\s*(?:,\s*)?[-+$(@{\[]|\s+[\"']|\.\w)"
_SAFE_INSTALLER_RES = tuple(
    re.compile(p)
    for p in (
        rf"(?P<before>){_SAFE_FETCH}(?P<after>\s*\|\s*(?:sudo\s+(?:-E\s+)?)?(?:/bin/)?(?:ba|z)?sh(?![\w./-]))",
        rf"(?P<before>\b(?:ba|z)?sh\s+(?:<\(|-c\s+\"?(?:\$\(|`))\s*){_SAFE_FETCH}(?P<after>\s*[)`])",
        rf"(?P<before>)(?:{_SAFE_IRM}|{_SAFE_WEBCLIENT})\s*\|\s*{_PS_IEX}\b(?P<after>){_PS_ENDS}",
        rf"(?P<before>)\b{_PS_IEX}\s*\(\s*(?:{_SAFE_IRM}|{_SAFE_WEBCLIENT})\s*\)(?P<after>){_PS_ENDS}",
        rf"(?P<before>)\b{_PS_IEX}\s+\"&\s*\{{\s*\$\(\s*{_SAFE_IRM}\s*\)\s*\}}(?:\s+-\w+){{0,4}}\"(?P<after>){_PS_ENDS}",
    )
)
_MORE_URL_RE = re.compile(r"[^\n;&|(),`]*://")


def normalize_unicode(text: str) -> str:
    """Strip zero-width/invisible/soft-hyphen characters and normalize fullwidth ASCII."""
    return _INVISIBLE_RE.sub("", text).translate(_FULLWIDTH_TABLE)


def strip_obfuscation(text: str) -> str:
    """Strip inline PowerShell backtick and CMD caret escapes while keeping newlines and fences."""
    return _INLINE_ESCAPE_RE.sub("", normalize_unicode(text))


def strip_html(text: str) -> str:
    """Strip HTML comments and tags, which split a word without showing on the page."""
    out, pos = [], 0
    while (start := text.find("<!--", pos)) >= 0 and (end := text.find("-->", start + 4)) >= 0:
        out.append(text[pos:start])
        pos = end + 3
    out.append(text[pos:])
    return _HTML_TAG_RE.sub("", "".join(out))


def _drop_safe_installers(text: str) -> str:
    """`text` without the official installers in their usual one-line form, so that the rules judge what is left.
    With another URL in the same command, or a proxy set for it, the command stays."""
    if "_proxy" in text.lower():
        return text
    for pattern in _SAFE_INSTALLER_RES:

        def drop(match: re.Match, text: str = text) -> str:
            before = match.start() - 1
            while before >= 0 and text[before] in " \t":
                before -= 1
            if (before >= 0 and text[before] == "|") or _MORE_URL_RE.match(text, match.end()):
                return match.group(0)
            return f"{match['before']} {match['after']}"

        text = pattern.sub(drop, text)
    return text


def _near(text: str, one: re.Pattern, other: re.Pattern) -> bool:
    """Whether `one` and `other` are on the same line or within _PS_WINDOW characters, in either order."""
    others = [m.span() for m in other.finditer(text)]
    if not others:
        return False
    i = 0
    for match in one.finditer(text):
        # The nearest one on each side is enough.
        while i < len(others) and others[i][0] < match.start():
            i += 1
        gaps = []
        if i > 0:
            gaps.append((others[i - 1][1], match.start()))
        if i < len(others):
            gaps.append((match.end(), others[i][0]))
        for start, end in gaps:
            if end - start <= _PS_WINDOW or text.find("\n", start, end) < 0:
                return True
    return False


def _line_tails(text: str, program: re.Pattern):
    """For each line with `program`, where the text after its first mention starts and ends."""
    pos = 0
    while match := program.search(text, pos):
        end = text.find("\n", match.end())
        end = len(text) if end < 0 else end
        yield match.end(), end
        pos = end


def _in_order(text: str, patterns: tuple[re.Pattern, ...], start: int, end: int) -> bool:
    for pattern in patterns:
        match = pattern.search(text, start, end)
        if not match:
            return False
        start = match.end()
    return True


def _names_remote(text: str, start: int, end: int) -> bool:
    return bool(_SCHEME_RE.search(text, start, end) or _BARE_HOST_RE.search(text, start, end))


def _matches_shell_pipe_exec(text: str) -> bool:
    # curl URL | sh: the command before each pipe that goes to an interpreter.
    start = 0
    for sep in _CMD_SEP_RE.finditer(text):
        if sep.group() == "|" and _PIPE_TO_SHELL_RE.match(text, sep.start()):
            fetch = _FETCH_RE.search(text, start, sep.start())
            if fetch and _names_remote(text, fetch.end(), sep.start()):
                return True
        start = sep.end()
    # sh -c "$(curl URL)": up to where the substitution ends. One that starts inside another has nothing to add.
    done = 0
    for match in _SHELL_SUBST_RE.finditer(text):
        if match.start() < done:
            continue
        close = _SUBST_END_RE.search(text, match.end())
        done = close.start() if close else len(text)
        if _names_remote(text, match.end(), done):
            return True
    return False


def _scan_variant(text: str) -> set[str]:
    text = _drop_safe_installers(text)
    matched: set[str] = set()
    if _near(text, _PS_EXEC_RE, _PS_CRADLE_RE) or _near(text, _PS_EXEC_NAME_RE, _PS_DOWNLOAD_RE):
        matched.add("powershell-iex-cradle")
    for start, end in _line_tails(text, _PS_BIN_RE):
        if _PS_ENCODED_ARG_RE.search(text, start, end):
            matched.add("powershell-encoded")
        if _PS_HIDDEN_OR_BYPASS_RE.search(text, start, end) and _PS_REMOTE_RE.search(text, start, end):
            matched.add("powershell-hidden-download")
    if _MSHTA_HOST_RE.search(text) or any(
        _in_order(text, needed, *tail) for program, *needed in _LOLBIN_RULES for tail in _line_tails(text, program)
    ):
        matched.add("windows-lolbin-remote")
    if _matches_shell_pipe_exec(text):
        matched.add("shell-pipe-exec")
    if _BASE64_PIPE_RE.search(text):
        matched.add("base64-pipe-exec")
    return matched


def scan_text(text: str) -> list[str]:
    """Return sorted unique rule IDs matched in `text`, as written (without invisible characters) and with the
    escapes and the HTML that split a word taken out."""
    if not text:
        return []
    cleaned = normalize_unicode(text)
    shown = strip_html(cleaned)
    variants = {cleaned, strip_obfuscation(cleaned), shown, strip_obfuscation(shown)}
    return sorted(set().union(*(_scan_variant(v) for v in variants)))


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


def defang(text: str) -> str:
    """`text` as nothing one can click or paste: hxxp, and [.] for the dots inside words (hosts, file names)."""
    text = re.sub(r"http(?=s?:)", "hxxp", _INVISIBLE_RE.sub("", text), flags=re.I)
    return re.sub(r"(?<=\w)\.(?=\w)", "[.]", text)


def fenced(text: str) -> str:
    """`text` in a code block that it cannot close: the fence is longer than any run of backticks in it."""
    fence = "`" * max(3, 1 + max((len(run) for run in re.findall(r"`+", text)), default=0))
    return f"{fence}text\n{text}\n{fence}"


def _append_step_summary(lines: list[str]) -> None:
    summary_path = os.environ.get("GITHUB_STEP_SUMMARY", "").strip()
    if not summary_path:
        return
    with open(summary_path, "a", encoding="utf-8") as handle:
        handle.write("\n".join(lines) + "\n")


def write_removal_summary(
    *,
    number: int,
    login: str,
    rules: list[str],
    text: str,
    comment_id: int | None = None,
    is_pr: bool = False,
) -> None:
    """What is about to be removed, with a defanged copy: written before anything is deleted, so that a wrong
    removal can be put right by hand."""
    target = f"PR #{number}" if is_pr else f"Issue #{number}"
    if comment_id is not None:
        target = f"{target} (comment `{comment_id}`)"
    rule_list = ", ".join(f"`{r}`" for r in rules)
    report_url = f"https://github.com/contact/report-abuse?report={quote(login, safe='')}"
    cut = f", its first {COPY_LIMIT} characters of {len(text)}" if len(text) > COPY_LIMIT else ""
    _append_step_summary(
        [
            "### Automated moderation action",
            "",
            f"- **Target**: {target}",
            f"- **Author**: `{login}`",
            f"- **Matched rules**: {rule_list}",
            f"- **Report abuse**: {report_url}",
            f"- **Block user**: `gh api -X PUT user/blocks/{login}`",
            f"- **Removed text** (defanged: `hxxp` is http, `[.]` is a dot{cut}):",
            "",
            fenced(defang(text[:COPY_LIMIT])),
            "",
        ]
    )


def write_action_summary(action: str) -> None:
    """What was done, once it is."""
    _append_step_summary([f"**Action**: {action}", ""])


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
        text = str(comment.get("body") or "")
        rules = scan_text(text)
        if not rules:
            print(f"#{number} comment {comment_id}: clean")
            return {"action": "clean", "rules": []}
        if not apply:
            print(
                f"#{number} comment {comment_id} by {login}: "
                f"matched {', '.join(rules)} (dry-run: would delete)"
            )
            return {"action": "dry_run_delete_comment", "rules": rules}
        write_removal_summary(number=number, login=login, rules=rules, text=text, comment_id=comment_id, is_pr=is_pr)
        deleted = _gh_ignore_gone("api", "-X", "DELETE", f"repos/{repo}/issues/comments/{comment_id}")
        status = "deleted" if deleted else "already deleted (404)"
        print(f"#{number} comment {comment_id} by {login}: matched {', '.join(rules)} ({status})")
        write_action_summary("Deleted comment" if deleted else "Comment already deleted (404)")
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
    write_removal_summary(number=number, login=login, rules=rules, text=text, is_pr=is_pr)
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
    write_action_summary(
        "Replaced title/body, closed as `not_planned`, and locked as `spam`"
        if patched
        else "Issue already removed (404/410)"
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
