#!/usr/bin/env python3
"""Release chores, run by hand or by the release workflows.

  release.py lint                  CHANGELOG.md uses the sections below, and the AppStream metadata has the current version (CI runs this)
  release.py metainfo              adds the missing <release> entries (newer versions of CHANGELOG.md) to the AppStream metadata
  release.py bump VERSION [DATE]   new version everywhere; "## Unreleased" becomes "## VERSION — DATE"
  release.py notes VERSION         the release notes on GitHub, from that version's CHANGELOG section
  release.py check DIR VERSION [--write-sums | --verify-sums]
                                   signatures, latest.json and SHA256SUMS.txt of the files in DIR
  release.py checksums DIR         write SHA256SUMS.txt for the release files in DIR
  release.py verify-sums DIR       verify SHA256SUMS.txt against the release files in DIR
  release.py aur VERSION DEB DIR   PKGBUILD and .SRCINFO in DIR (a checkout of the aur branch) for that version, from its .deb

A version's section in CHANGELOG.md starts with a summary paragraph, then has some of these
sections, in this order. The release notes show each with its title.
"""

import base64
import hashlib
import json
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from datetime import date
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOLS_DIR = str(Path(__file__).resolve().parent)
if TOOLS_DIR not in sys.path:
    sys.path.insert(0, TOOLS_DIR)
import sign_updater  # noqa: E402

REPO = "hex-dump/perihub"
CHANGELOG = ROOT / "CHANGELOG.md"
METAINFO = ROOT / "packaging/linux/io.github.hex_dump.perihub.metainfo.xml"

# CHANGELOG section → title in the release notes.
SECTIONS = {
    "New devices": "🖱️ New devices",
    "Added": "✨ New features",
    "Performance": "⚡ Performance",
    "Changed": "🔧 Changes",
    "Fixed": "🐛 Bug fixes",
    "Security": "🔒 Security",
    "Removed": "🗑️ Removed",
    "Known limitations": "⚠️ Known limitations",
}
# Versions written before the sections above were fixed: lint leaves them alone.
LEGACY = (0, 8, 4)

HEADING = re.compile(r"^## (Unreleased|(\d+\.\d+\.\d+) — (\d{4}-\d{2}-\d{2}))$")


def fail(message: str) -> None:
    sys.exit(f"release.py: {message}")


def version_tuple(v: str) -> tuple:
    return tuple(int(n) for n in v.split("."))


def check_version(v: str) -> str:
    if not re.fullmatch(r"\d+\.\d+\.\d+", v):
        fail(f"{v!r} is not a version like 0.8.5")
    return v


class Release:
    """One version's section of CHANGELOG.md."""

    def __init__(self, name: str, day: str | None, lines: list[str]):
        self.name, self.date = name, day
        self.summary: list[str] = []
        self.sections: list[tuple[str, list[str]]] = []
        for line in lines:
            if line.startswith("### "):
                self.sections.append((line[4:].strip(), []))
            elif self.sections:
                items = self.sections[-1][1]
                if line.startswith("- "):
                    items.append(line[2:].strip())
                elif line.strip() and items:
                    items[-1] += " " + line.strip()
            elif line.strip():
                self.summary.append(line.strip())

    @property
    def summary_text(self) -> str:
        return " ".join(self.summary)


def releases() -> list[Release]:
    found, current = [], None
    for line in CHANGELOG.read_text(encoding="utf-8").splitlines():
        m = HEADING.match(line)
        if m:
            current = (m.group(2) or "Unreleased", m.group(3), [])
            found.append(current)
        elif line.startswith("## "):
            fail(f"CHANGELOG.md: heading {line!r} is neither '## Unreleased' nor '## X.Y.Z — YYYY-MM-DD'")
        elif current:
            current[2].append(line)
    return [Release(*r) for r in found]


def find(version: str) -> Release:
    for r in releases():
        if r.name == version:
            return r
    fail(f"CHANGELOG.md has no section for {version}")


def lint() -> None:
    problems = []
    found = releases()
    # An empty or cut file has nothing to be wrong about: every other check would pass.
    if all(r.name == "Unreleased" for r in found):
        problems.append("no version heading ('## X.Y.Z — YYYY-MM-DD'): the file is empty or cut")
    for r in found:
        if r.name != "Unreleased" and version_tuple(r.name) <= LEGACY:
            continue
        names = [name for name, _ in r.sections]
        for name in names:
            if name not in SECTIONS:
                problems.append(f"{r.name}: section {name!r} is not one of {', '.join(SECTIONS)}")
        known = [n for n in names if n in SECTIONS]
        if known != sorted(known, key=list(SECTIONS).index):
            problems.append(f"{r.name}: sections out of order, expected {', '.join(n for n in SECTIONS if n in known)}")
        if len(set(names)) != len(names):
            problems.append(f"{r.name}: a section appears twice")
        if r.name != "Unreleased" and not r.summary:
            problems.append(f"{r.name}: no summary paragraph before the first section")
    if problems:
        fail("CHANGELOG.md:\n  " + "\n  ".join(problems))
    print("CHANGELOG.md: ok")
    check_metainfo()


METAINFO_RELEASE = re.compile(r'<release version="([^"]+)" date="([^"]+)"')


def metainfo_problems(text: str, current: str, dated: dict[str, str]) -> list[str]:
    """What is wrong with the AppStream metadata `text`: it must be well-formed, list `current` first among
    versions that go down, and give each version the date CHANGELOG.md has (`dated`: version → date)."""
    name = METAINFO.name
    try:
        ET.fromstring(text)
    except ET.ParseError as e:
        return [f"{name}: not well-formed XML ({e})"]
    found = METAINFO_RELEASE.findall(text)
    problems = []
    versions = [v for v, _ in found]
    if current not in versions:
        problems.append(f"{name}: no <release> for {current}, the version being built (python3 tools/release.py metainfo adds it)")
    elif versions[0] != current:
        problems.append(f"{name}: the first <release> is {versions[0]}, not {current}")
    if versions != sorted(versions, key=version_tuple, reverse=True) or len(set(versions)) != len(versions):
        problems.append(f"{name}: the <release> entries are not one per version, newest first")
    for version, day in found:
        if version in dated and dated[version] != day:
            problems.append(f"{name}: {version} is dated {day}, CHANGELOG.md says {dated[version]}")
    return problems


def cargo_version() -> str:
    # No tomllib: the CI's Ubuntu 22.04 runner has Python 3.10.
    text = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    section = re.search(r"^\[workspace\.package\]\n(.*?)(?=^\[|\Z)", text, re.M | re.S)
    found = section and re.search(r'^version\s*=\s*"([^"]+)"', section.group(1), re.M)
    if not found:
        fail("no version in [workspace.package] of Cargo.toml")
    return found.group(1)


def check_metainfo() -> None:
    dated = {r.name: r.date for r in releases() if r.date}
    problems = metainfo_problems(METAINFO.read_text(encoding="utf-8"), cargo_version(), dated)
    if problems:
        fail("\n  ".join(problems))
    print(f"{METAINFO.name}: ok")


def plain(markdown: str) -> str:
    """Markdown without bold, code and links, for the AppStream metadata."""
    text = re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", markdown)
    text = text.replace("**", "").replace("`", "")
    return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def metainfo_entry(version: str, day: str, summary: str) -> str:
    return (
        f'    <release version="{version}" date="{day}">\n'
        f"      <description>\n        <p>{plain(summary)}</p>\n      </description>\n    </release>\n"
    )


def metainfo_add(text: str, entries: str) -> str:
    """`text` with `entries` (newest first) at the top of its <releases>."""
    return replace_once(text, METAINFO.name, r"(  <releases>\n)", lambda m: m.group(1) + entries)


def metainfo_sync(text: str) -> str:
    """`text` with an entry for every version of CHANGELOG.md that is newer than the newest it lists."""
    listed = [version_tuple(v) for v, _ in METAINFO_RELEASE.findall(text)]
    newest = max(listed, default=())
    missing = [r for r in releases() if r.name != "Unreleased" and version_tuple(r.name) > newest]
    for r in missing:
        if not r.summary:
            fail(f"CHANGELOG.md: {r.name} has no summary paragraph, which is its AppStream release text")
    # releases() runs from the newest down, as <releases> does.
    return metainfo_add(text, "".join(metainfo_entry(r.name, r.date, r.summary_text) for r in missing)) if missing else text


def metainfo() -> None:
    text = METAINFO.read_text(encoding="utf-8")
    new = metainfo_sync(text)
    if new == text:
        print(f"{METAINFO.name}: nothing to add")
        return
    METAINFO.write_text(new, encoding="utf-8")
    print(f"{METAINFO.name}: added " + ", ".join(sorted(set(METAINFO_RELEASE.findall(new)) - set(METAINFO_RELEASE.findall(text)))))


def replace_once(text: str, name: str, pattern: str, new, flags=0) -> str:
    result, n = re.subn(pattern, new, text, count=1, flags=flags)
    if n != 1:
        fail(f"{name}: {pattern!r} not found")
    return result


def bump(version: str, day: str) -> None:
    check_version(version)
    previous = next(r for r in releases() if r.name != "Unreleased").name
    if version_tuple(version) <= version_tuple(previous):
        fail(f"{version} is not after {previous}")
    unreleased = next((r for r in releases() if r.name == "Unreleased"), None)
    if not unreleased or not unreleased.sections:
        fail("CHANGELOG.md: nothing under '## Unreleased'")
    if not unreleased.summary:
        fail("CHANGELOG.md: write the summary paragraph under '## Unreleased' first (it is also the AppStream release text)")
    lint()

    # Every file is changed in memory first: nothing is written if one of them does not look as expected.
    files = {name: (ROOT / name).read_text(encoding="utf-8") for name in (
        "Cargo.toml", "Cargo.lock", "app/package.json", "app/src-tauri/tauri.conf.json", "CHANGELOG.md", "README.md", str(METAINFO.relative_to(ROOT)),
    )}
    # The udev rule in the README is fetched from the release tag, so it matches the version installed.
    files["README.md"] = replace_once(
        files["README.md"], "README.md", r"(perihub/)v\d+\.\d+\.\d+(/packaging/linux/70-perihub\.rules)", rf"\g<1>v{version}\g<2>"
    )
    files["README.md"] = replace_once(files["README.md"], "README.md", r"rule of release \d+\.\d+\.\d+", f"rule of release {version}")
    # The download links at the top of the README name the files of the release.
    files["README.md"], n = re.subn(
        r"releases/download/v\d+\.\d+\.\d+/PeriHub([_-])\d+\.\d+\.\d+", rf"releases/download/v{version}/PeriHub\g<1>{version}", files["README.md"]
    )
    if n == 0:
        fail("README.md: no download link to a release file")
    files["Cargo.toml"] = replace_once(files["Cargo.toml"], "Cargo.toml", r'(\[workspace\.package\]\nversion = )"[^"]+"', rf'\g<1>"{version}"')
    for crate in ("perihub-app", "perihub-core", "perihub-cli", "xtask"):
        files["Cargo.lock"] = replace_once(files["Cargo.lock"], "Cargo.lock", rf'(name = "{crate}"\nversion = )"[^"]+"', rf'\g<1>"{version}"')
    for name in ("app/package.json", "app/src-tauri/tauri.conf.json"):
        files[name] = replace_once(files[name], name, r'("version": )"[^"]+"', rf'\g<1>"{version}"')
    lock = json.loads((ROOT / "app/package-lock.json").read_text(encoding="utf-8"))
    lock["version"] = lock["packages"][""]["version"] = version
    files["app/package-lock.json"] = json.dumps(lock, indent=2, ensure_ascii=False) + "\n"
    files["CHANGELOG.md"] = replace_once(files["CHANGELOG.md"], "CHANGELOG.md", r"^## Unreleased$", f"## {version} — {day}", re.M)
    meta = str(METAINFO.relative_to(ROOT))
    files[meta] = metainfo_add(files[meta], metainfo_entry(version, day, unreleased.summary_text))
    for name, text in files.items():
        (ROOT / name).write_text(text, encoding="utf-8")
    print(f"Version {version} ({day}): Cargo.toml, Cargo.lock, package.json, package-lock.json, tauri.conf.json, CHANGELOG.md, README.md, metainfo")


def entry(text: str) -> str:
    """One CHANGELOG item: its bold title, with the rest folded away when it is long."""
    m = re.match(r"\*\*(.+?)\*\*\s*((?:\(\[[^\]]+\]\([^)]+\)(?:, \[[^\]]+\]\([^)]+\))*\))?)[\s,:;]*(.*)", text)
    if not m or len(text) < 160:
        return f"- {text}"
    title, links, rest = m.groups()
    head = f"- **{title}**" + (f" {links}" if links else "")
    rest = rest[:1].upper() + rest[1:]
    return f"{head}\n  <details><summary>Details</summary>\n\n  {rest}\n\n  </details>"


def anchor(heading: str) -> str:
    """GitHub's anchor for a markdown heading."""
    return re.sub(r"[^\w\- ]", "", heading.lower()).replace(" ", "-")


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=False).stdout.strip()


def notes(version: str) -> str:
    check_version(version)
    r = find(version)
    ordered = sorted(r.sections, key=lambda s: list(SECTIONS).index(s[0]) if s[0] in SECTIONS else len(SECTIONS))
    previous = next((p.name for p in releases() if p.name not in ("Unreleased", version) and version_tuple(p.name) < version_tuple(version)), None)
    out = [r.summary_text, ""]
    for name, items in ordered:
        out += [f"## {SECTIONS.get(name, name)}", ""] + [entry(i) for i in items] + [""]

    rules_changed = previous and git("tag", "--list", f"v{previous}") and git(
        "diff", "--name-only", f"v{previous}", f"v{version}" if git("tag", "--list", f"v{version}") else "HEAD", "--", "packaging/linux/*.rules"
    )
    v = version
    out += [
        "## 📥 Which file to download",
        "",
        "| System | File |",
        "|---|---|",
        f"| Windows 10/11 | `PeriHub_{v}_x64-setup.exe` (recommended) or `PeriHub_{v}_x64_en-US.msi` |",
        f"| Debian/Ubuntu | `PeriHub_{v}_amd64.deb` |",
        f"| Fedora/openSUSE | `PeriHub-{v}-1.x86_64.rpm` |",
        f"| Linux, any distribution with Flatpak | `PeriHub_{v}_x86_64.flatpak` |",
        f"| Linux, any distribution (including Arch/CachyOS) | `PeriHub_{v}_amd64.AppImage` |",
        "",
        "`SHA256SUMS.txt` has the checksum of every file. The Windows installer is unsigned. "
        "Download it from the official release page and verify its checksum before running it. Quit the maker's app (G HUB, GG, iCUE, Synapse…) before using PeriHub "
        "with its devices: two programs talking to the same device get in each other's way.",
        "",
        "## 🔄 Updating",
        "",
        "- **Windows**: PeriHub offers the update in the tray menu and in **Settings → Updates**.",
        "- **Linux**: install the new file as before."
        + (
            " **The udev rules have changed**: the .deb and .rpm install them; with the AppImage or the Flatpak, "
            "install them again as the [README](https://github.com/hex-dump/perihub#linux) says."
            if rules_changed
            else " The udev rules have not changed."
        ),
        "",
        "## 🧪 Help test your device",
        "",
        "Open **Test my device**, select your device and review the report. The optional save test can temporarily change "
        "a setting. Skip it if you only want to collect readings. Save a copy locally or sign in with GitHub to share it "
        "publicly. PeriHub checks for an existing issue before posting.",
        "",
        "---",
        "",
    ]
    heading = f"{version} — {r.date}"
    full = f"**Full changelog**: [CHANGELOG.md](https://github.com/{REPO}/blob/v{v}/CHANGELOG.md#{anchor(heading)})"
    if previous:
        full += f" · [all changes since {previous}](https://github.com/{REPO}/compare/v{previous}...v{v})"
    out.append(full)
    # Links relative to the repository, as CHANGELOG.md has them, point into it at the tag.
    text = re.sub(r"\]\((?!https?://|#)([^)]+)\)", rf"](https://github.com/{REPO}/blob/v{v}/\1)", "\n".join(out))
    return text + "\n"


def minisign_verify(public_key_b64: str, data: bytes, signature_b64: str) -> None:
    """Checks a Tauri updater signature: a minisign signature, base64-encoded, with its trusted comment."""
    key = base64.b64decode(base64.b64decode(public_key_b64).decode().splitlines()[1])
    lines = base64.b64decode(signature_b64).decode().splitlines()
    sig = base64.b64decode(lines[1])
    comment = lines[2].removeprefix("trusted comment: ").encode()
    global_sig = base64.b64decode(lines[3])
    if key[:2] != b"Ed" or sig[2:10] != key[2:10]:
        raise ValueError("signed with another key")
    message = hashlib.blake2b(data).digest() if sig[:2] == b"ED" else data
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        der = bytes.fromhex("302a300506032b6570032100") + key[10:]
        (tmp / "key.der").write_bytes(der)
        for name, msg, s in (("file", message, sig[10:]), ("comment", sig[10:] + comment, global_sig)):
            (tmp / "msg").write_bytes(msg)
            (tmp / "sig").write_bytes(s)
            result = subprocess.run(
                ["openssl", "pkeyutl", "-verify", "-pubin", "-keyform", "DER", "-inkey", str(tmp / "key.der"),
                 "-rawin", "-in", str(tmp / "msg"), "-sigfile", str(tmp / "sig")],
                capture_output=True, text=True,
            )
            if result.returncode != 0:
                raise ValueError(f"the {name} signature does not match")


def release_files(folder: Path) -> list[Path]:
    return sorted(p for p in folder.iterdir() if p.is_file() and p.name not in ("SHA256SUMS.txt", "SHA256SUMS"))


def _write_sums(folder: Path) -> None:
    files = release_files(folder)
    sums = "".join(f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.name}\n" for p in files)
    (folder / "SHA256SUMS.txt").write_text(sums, encoding="utf-8")
    print(f"SHA256SUMS.txt: {len(files)} files")


def _verify_sums(folder: Path) -> None:
    sums_path = folder / "SHA256SUMS.txt"
    if not sums_path.is_file():
        fail("SHA256SUMS.txt: missing")
    entries: dict[str, str] = {}
    for lineno, line in enumerate(sums_path.read_text(encoding="utf-8").splitlines(), 1):
        m = re.fullmatch(r"([0-9a-f]{64})  (.+)", line)
        if not m:
            fail(f"SHA256SUMS.txt: line {lineno}: invalid entry")
        digest, name = m.groups()
        if name in entries:
            fail(f"SHA256SUMS.txt: duplicate entry for {name}")
        entries[name] = digest
    files = release_files(folder)
    actual_names = {p.name for p in files}
    listed_names = set(entries)
    missing = sorted(actual_names - listed_names)
    extra = sorted(listed_names - actual_names)
    if missing or extra:
        parts = []
        if missing:
            parts.append(f"missing {', '.join(missing)}")
        if extra:
            parts.append(f"unexpected {', '.join(extra)}")
        fail(f"SHA256SUMS.txt: file list mismatch ({'; '.join(parts)})")
    for p in files:
        actual = hashlib.sha256(p.read_bytes()).hexdigest()
        if actual != entries[p.name]:
            fail(f"SHA256SUMS.txt: {p.name}: sha256 mismatch")
    print(f"SHA256SUMS.txt ok: {len(files)} files")


def write_sums(directory: str) -> None:
    _write_sums(Path(directory))


def verify_sums(directory: str) -> None:
    _verify_sums(Path(directory))


def check(directory: str, version: str, *, write_sums: bool | None = None, verify_sums: bool = False) -> None:
    if write_sums and verify_sums:
        fail("cannot combine --write-sums and --verify-sums")
    check_version(version)
    folder = Path(directory)
    files = release_files(folder)
    names = [p.name for p in files]
    expected_platforms = {
        platform: pattern.format(v=version)
        for pattern, keys in sign_updater.UPDATER_FILES
        for platform in keys
    }
    updater_names = [pattern.format(v=version) for pattern, _ in sign_updater.UPDATER_FILES]
    expected = [*updater_names, f"PeriHub_{version}_x86_64.flatpak", "latest.json"]
    missing = [n for n in expected if n not in names]
    if missing:
        fail(f"missing: {', '.join(missing)}")

    missing_sigs = [n + ".sig" for n in updater_names if not (folder / (n + ".sig")).is_file()]
    if missing_sigs:
        fail(f"missing signatures: {', '.join(missing_sigs)}")

    public_key = json.loads((ROOT / "app/src-tauri/tauri.conf.json").read_text(encoding="utf-8"))["plugins"]["updater"]["pubkey"]
    signed = [p for p in files if (folder / (p.name + ".sig")).exists()]
    if len(signed) < len(updater_names):
        fail(f"only {len(signed)} signed files")
    for p in signed:
        try:
            minisign_verify(public_key, p.read_bytes(), (folder / (p.name + ".sig")).read_text(encoding="utf-8").strip())
        except (ValueError, IndexError) as e:
            fail(f"{p.name}: {e}")
        print(f"signature ok: {p.name}")

    try:
        latest = json.loads((folder / "latest.json").read_text(encoding="utf-8"))
    except json.JSONDecodeError as e:
        fail(f"latest.json: {e}")
    if not isinstance(latest, dict):
        fail("latest.json: root must be an object")
    if latest.get("version") != version:
        fail(f"latest.json says {latest.get('version')}, not {version}")
    platforms = latest.get("platforms")
    if not isinstance(platforms, dict):
        fail("latest.json: 'platforms' must be an object")
    actual_keys = set(platforms)
    expected_keys = set(expected_platforms)
    missing_platforms = sorted(expected_keys - actual_keys)
    extra_platforms = sorted(actual_keys - expected_keys)
    if missing_platforms or extra_platforms:
        parts = []
        if missing_platforms:
            parts.append(f"missing {', '.join(missing_platforms)}")
        if extra_platforms:
            parts.append(f"unexpected {', '.join(extra_platforms)}")
        fail(f"latest.json: platforms mismatch ({'; '.join(parts)})")
    for platform, expected_name in sorted(expected_platforms.items()):
        entry_ = platforms[platform]
        if not isinstance(entry_, dict):
            fail(f"latest.json: {platform} entry must be an object")
        expected_url = f"https://github.com/{REPO}/releases/download/v{version}/{expected_name}"
        url = entry_.get("url")
        if url != expected_url:
            fail(f"latest.json: {platform} points to {url!r}, expected {expected_url!r}")
        sig = entry_.get("signature")
        expected_sig = (folder / (expected_name + ".sig")).read_text(encoding="utf-8").strip()
        if not isinstance(sig, str) or sig.strip() != expected_sig:
            fail(f"latest.json: {platform} has another signature than {expected_name}.sig")
    print(f"latest.json ok: {version}, {len(platforms)} platforms")

    if verify_sums or write_sums is False:
        _verify_sums(folder)
    elif write_sums:
        _write_sums(folder)
    elif (folder / "SHA256SUMS.txt").exists():
        _verify_sums(folder)
    else:
        _write_sums(folder)


def aur(version: str, deb: str, folder: str) -> None:
    check_version(version)
    folder = Path(folder)
    deb_sum = hashlib.sha256(Path(deb).read_bytes()).hexdigest()
    # The LICENSE the PKGBUILD downloads is the one at the tag, the same as in the repository.
    if git("tag", "--list", f"v{version}"):
        license_bytes = subprocess.run(["git", "show", f"v{version}:LICENSE"], cwd=ROOT, capture_output=True, check=True).stdout
    else:
        license_bytes = (ROOT / "LICENSE").read_bytes()
    license_sum = hashlib.sha256(license_bytes).hexdigest()
    pkgbuild = folder / "PKGBUILD"
    text = pkgbuild.read_text()
    text = re.sub(r"^pkgver=.*$", f"pkgver={version}", text, flags=re.M)
    text = re.sub(r"^pkgrel=.*$", "pkgrel=1", text, flags=re.M)
    text = re.sub(r"sha256sums=\('[0-9a-f]{64}'\n(\s+)'[0-9a-f]{64}'\)", rf"sha256sums=('{deb_sum}'\n\1'{license_sum}')", text)
    pkgbuild.write_text(text)
    srcinfo = folder / ".SRCINFO"
    s = srcinfo.read_text()
    s = re.sub(r"(pkgver = ).*", rf"\g<1>{version}", s)
    s = re.sub(r"(pkgrel = ).*", r"\g<1>1", s)
    s = re.sub(r"(download/v)[\d.]+(/PeriHub_)[\d.]+(_amd64\.deb)", rf"\g<1>{version}\g<2>{version}\g<3>", s)
    s = re.sub(r"LICENSE-[\d.]+::(.*/v)[\d.]+(/LICENSE)", rf"LICENSE-{version}::\g<1>{version}\g<2>", s)
    sums = re.findall(r"\tsha256sums = [0-9a-f]{64}\n", s)
    if len(sums) != 2:
        fail(".SRCINFO: expected two sha256sums")
    s = s.replace(sums[0], f"\tsha256sums = {deb_sum}\n", 1).replace(sums[1], f"\tsha256sums = {license_sum}\n", 1)
    srcinfo.write_text(s)
    print(f"perihub-bin {version}: .deb {deb_sum[:12]}…, LICENSE {license_sum[:12]}…")


def main() -> None:
    args = sys.argv[1:]
    if args == ["lint"]:
        lint()
    elif args == ["metainfo"]:
        metainfo()
    elif len(args) in (2, 3) and args[0] == "bump":
        bump(args[1], args[2] if len(args) == 3 else date.today().isoformat())
    elif len(args) == 2 and args[0] == "notes":
        sys.stdout.write(notes(args[1]))
    elif len(args) == 3 and args[0] == "check":
        check(args[1], args[2])
    elif len(args) == 4 and args[0] == "check" and args[3] == "--write-sums":
        check(args[1], args[2], write_sums=True)
    elif len(args) == 4 and args[0] == "check" and args[3] == "--verify-sums":
        check(args[1], args[2], verify_sums=True)
    elif len(args) == 2 and args[0] == "checksums":
        write_sums(args[1])
    elif len(args) == 2 and args[0] == "verify-sums":
        verify_sums(args[1])
    elif len(args) == 4 and args[0] == "aur":
        aur(args[1], args[2], args[3])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
