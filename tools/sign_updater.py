#!/usr/bin/env python3
"""Signs PeriHub's updater files and writes latest.json, with nothing but Python's standard library
and the openssl command line, so the job that holds the signing key runs no npm or cargo code.

  sign_updater.py sign BUNDLES VERSION OUT   BUNDLES holds the installers the build made; OUT gets one
                                             NAME.sig for each updater file and latest.json

The key comes from the environment, as for `tauri signer sign`: TAURI_SIGNING_PRIVATE_KEY (the key
itself, or the path of its file) and TAURI_SIGNING_PRIVATE_KEY_PASSWORD (empty if the key has none).

The format is the one Tauri's updater checks (a minisign signature, base64-encoded, whose trusted
comment names the file and the version): `python3 tools/release.py check` verifies every file against
the public key in tauri.conf.json, and test_sign_updater.py signs with a throwaway key and compares the
result with the one `tauri signer sign` made.
"""

import base64
import hashlib
import json
import os
import struct
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
REPO = "hex-dump/perihub"
NOTES = "See CHANGELOG.md."

# The files the updater can install, with the keys of latest.json that point at each (tauri-action's
# names, which the installed copies and `release.py check` read). Windows: the NSIS installer is the
# default one; Linux: the AppImage.
UPDATER_FILES = (
    ("PeriHub_{v}_amd64.AppImage", ("linux-x86_64", "linux-x86_64-appimage")),
    ("PeriHub_{v}_amd64.deb", ("linux-x86_64-deb",)),
    ("PeriHub-{v}-1.x86_64.rpm", ("linux-x86_64-rpm",)),
    ("PeriHub_{v}_x64-setup.exe", ("windows-x86_64", "windows-x86_64-nsis")),
    ("PeriHub_{v}_x64_en-US.msi", ("windows-x86_64-msi",)),
)

# DER prefix of an Ed25519 private key (PKCS #8) followed by its 32-byte seed.
PKCS8_ED25519 = bytes.fromhex("302e020100300506032b657004220420")


def fail(message: str) -> None:
    sys.exit(f"sign_updater.py: {message}")


class SecretKey:
    """A minisign secret key, as Tauri writes it: a base64 text file whose key is encrypted with scrypt."""

    def __init__(self, key_text: str, password: str):
        try:
            lines = base64.b64decode(key_text.strip()).decode().splitlines()
            raw = base64.b64decode(lines[1])
            sig_alg, kdf_alg, cksum_alg = raw[0:2], raw[2:4], raw[4:6]
            salt = raw[6:38]
            opslimit, memlimit = struct.unpack("<QQ", raw[38:54])
            encrypted = raw[54:158]
            if len(raw) != 158 or sig_alg != b"Ed" or kdf_alg != b"Sc" or cksum_alg != b"B2":
                raise ValueError("not a minisign secret key")
        except (ValueError, IndexError, struct.error) as e:
            raise ValueError(f"the signing key cannot be read ({e})") from None
        n_log2, p = scrypt_params(opslimit, memlimit)
        stream = hashlib.scrypt(
            password.encode(), salt=salt, n=1 << n_log2, r=8, p=p, maxmem=128 * 8 * (p + (1 << n_log2) + 2) + (1 << 20), dklen=104
        )
        plain = bytes(a ^ b for a, b in zip(encrypted, stream))
        self.key_id, secret, checksum = plain[:8], plain[8:72], plain[72:]
        if hashlib.blake2b(sig_alg + self.key_id + secret, digest_size=32).digest() != checksum:
            raise ValueError("the signing key's password is wrong, or the key is damaged")
        self.seed, self.public = secret[:32], secret[32:]

    def sign_raw(self, message: bytes) -> bytes:
        """Ed25519 signature of `message` (the algorithm hashes it itself), made by openssl."""
        # openssl reads the key and the message from files: both go in a private folder that is gone at once.
        der = PKCS8_ED25519 + self.seed
        with tempfile.TemporaryDirectory(prefix="sign-") as tmp:
            key_path, msg_path = Path(tmp, "key.der"), Path(tmp, "msg")
            key_path.touch(mode=0o600)
            key_path.write_bytes(der)
            msg_path.write_bytes(message)
            result = subprocess.run(
                ["openssl", "pkeyutl", "-sign", "-keyform", "DER", "-inkey", str(key_path), "-rawin", "-in", str(msg_path)],
                capture_output=True, check=False,
            )
            key_path.write_bytes(b"\0" * len(der))
        if result.returncode != 0 or len(result.stdout) != 64:
            raise RuntimeError("openssl could not sign: " + result.stderr.decode(errors="replace").strip())
        return result.stdout


def scrypt_params(opslimit: int, memlimit: int) -> tuple[int, int]:
    """(log2 of N, p) that libsodium's scrypt picks for these limits, which minisign's keys use (r is 8)."""
    r = 8
    opslimit = max(opslimit, 32768)
    if opslimit < memlimit // 32:
        p, maxn = 1, opslimit // (r * 4)
        return next(i for i in range(1, 63) if (1 << i) > maxn // 2), p
    maxn = memlimit // (r * 128)
    n_log2 = next(i for i in range(1, 63) if (1 << i) > maxn // 2)
    maxrp = min((opslimit // 4) // (1 << n_log2), 0x3FFFFFFF)
    return n_log2, maxrp // r


def sign_file(key: SecretKey, data: bytes, name: str, version: str, now: int | None = None) -> str:
    """The text of NAME.sig: Tauri's base64 of a minisign signature of the file (prehashed with BLAKE2b)."""
    signature = b"ED" + key.key_id + key.sign_raw(hashlib.blake2b(data).digest())
    comment = f"timestamp:{int(time.time()) if now is None else now}\tfile:{name}\tversion:{version}"
    global_sig = key.sign_raw(signature[10:] + comment.encode())
    text = (
        "untrusted comment: signature from tauri secret key\n"
        + base64.b64encode(signature).decode() + "\n"
        + f"trusted comment: {comment}\n"
        + base64.b64encode(global_sig).decode() + "\n"
    )
    return base64.b64encode(text.encode()).decode()


def latest_json(version: str, signatures: dict[str, str], day: datetime | None = None) -> dict:
    """latest.json as tauri-action wrote it: the version, the notes, the date and each platform's file and signature."""
    day = day or datetime.now(timezone.utc)
    platforms = {}
    for pattern, keys in UPDATER_FILES:
        name = pattern.format(v=version)
        for key in keys:
            platforms[key] = {
                "signature": signatures[name],
                "url": f"https://github.com/{REPO}/releases/download/v{version}/{name}",
            }
    return {
        "version": version,
        "notes": NOTES,
        "pub_date": day.strftime("%Y-%m-%dT%H:%M:%S.") + f"{day.microsecond // 1000:03d}Z",
        "platforms": dict(sorted(platforms.items())),
    }


def is_path(value: str) -> bool:
    """The key given as the path of its file. A key given as text is not a name the system accepts (Python 3.10
    raises instead of answering False for a name that long)."""
    try:
        return Path(value).is_file()
    except OSError:
        return False


def load_key() -> SecretKey:
    value = os.environ.get("TAURI_SIGNING_PRIVATE_KEY", "").strip()
    if not value:
        fail("TAURI_SIGNING_PRIVATE_KEY is empty: the signing key is not available to this job")
    if "\n" not in value and len(value) < 4096 and is_path(value):
        value = Path(value).read_text()
    try:
        return SecretKey(value, os.environ.get("TAURI_SIGNING_PRIVATE_KEY_PASSWORD", ""))
    except ValueError as e:
        fail(str(e))


def sign(bundles: str, version: str, out: str, public_key: str | None = None) -> None:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from release import check_version, minisign_verify

    check_version(version)
    folder, target = Path(bundles), Path(out)
    names = [pattern.format(v=version) for pattern, _ in UPDATER_FILES]
    missing = [n for n in names if not (folder / n).is_file()]
    if missing:
        fail(f"missing in {folder}: {', '.join(missing)}")
    public_key = public_key or json.loads((ROOT / "app/src-tauri/tauri.conf.json").read_text(encoding="utf-8"))["plugins"]["updater"]["pubkey"]
    key = load_key()
    target.mkdir(parents=True, exist_ok=True)
    signatures = {}
    for name in names:
        data = (folder / name).read_bytes()
        signatures[name] = sign_file(key, data, name, version)
        # A signature the installed copies would refuse (another key, a wrong password that still decrypted) stops here.
        try:
            minisign_verify(public_key, data, signatures[name])
        except (ValueError, IndexError) as e:
            fail(f"{name}: the signature does not match the public key in tauri.conf.json ({e})")
        (target / f"{name}.sig").write_text(signatures[name] + "\n", encoding="utf-8")
        print(f"signed: {name}")
    (target / "latest.json").write_text(json.dumps(latest_json(version, signatures), indent=2) + "\n", encoding="utf-8")
    print(f"latest.json: {version}")


def main() -> None:
    args = sys.argv[1:]
    if len(args) == 4 and args[0] == "sign":
        sign(args[1], args[2], args[3])
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
