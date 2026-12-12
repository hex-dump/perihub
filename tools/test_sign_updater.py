#!/usr/bin/env python3
"""Tests of tools/sign_updater.py: python3 -I -m unittest discover -s tools -p "test_*.py"

The key, its public key and the signature below were made by `tauri signer generate` and `tauri signer
sign` (Tauri CLI 2.x) for these tests only: nothing signed with them is ever released.
"""

import base64
import json
import hashlib
import os
import struct
import sys
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))
import release  # noqa: E402
import sign_updater  # noqa: E402

KEY = "dW50cnVzdGVkIGNvbW1lbnQ6IHJzaWduIGVuY3J5cHRlZCBzZWNyZXQga2V5ClJXUlRZMEl5bzRVYk5WTWZmaXJPL2I1MTlqNk9QYjJBZFpSVWcvOHdpRWQ1UGdxYWFPOEFBQkFBQUFBQUFBQUFBQUlBQUFBQS93Mm1DMSs3VTExclh0Nm5pNkN2NFZJN2VzRFR0Z0pINGNoenF5ZnBIejRLMXpZQXhhWndqSHNqQ3VreVRDWmVtUDNhaU91Wlo0aWxGYlJYODdoaGRncDMyOG9lNklMcFh4NU5KQnlFOWJPbGtxWUhZaFBuNnNiUklzV0Rlclg2K1M2VEVZZlIrUjQ9Cg=="
PASSWORD = "pa ss"
PUBLIC_KEY = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEM4MzZEMDI0M0EzOEI2MEQKUldRTnRqZzZKTkEyeUdyMTBDKzlKSTdOY2hlOE9VeER0WnpCT0c3UG5TQnloZnREWWFCcW9ETmEK"
DATA = b"PeriHub updater test data\n"
# `tauri signer sign --app-version 0.0.1 fixture.bin` of DATA.
TAURI_SIGNATURE = "dW50cnVzdGVkIGNvbW1lbnQ6IHNpZ25hdHVyZSBmcm9tIHRhdXJpIHNlY3JldCBrZXkKUlVRTnRqZzZKTkEyeUxwRzk3Zks2cUYyMHNEMERZeDlkZDd1TGhSNUgrZHZJNnFtenpkM0NKNHVFUkhCbEUyZVdscjNHVU1JZjRFRFd2Q3U1Zm9sMlRMdzFNOHBOc3NLUmdBPQp0cnVzdGVkIGNvbW1lbnQ6IHRpbWVzdGFtcDoxNzk3MDY5MDU0CWZpbGU6Zml4dHVyZS5iaW4JdmVyc2lvbjowLjAuMQpvK0h5bmdDV1JiTWtJdllmNUtUbDN4OTZZZ0JteXB6Vjg4ZlpsckNXRm9ZYTJ3QWpjQXNQeWRTR1RodzBvbXMxTU5hb0UvcHBqdFRxOGZGb082dEtEQT09Cg=="
VERSION = "9.8.7"


def decoded(signature: str) -> list[str]:
    return base64.b64decode(signature).decode().splitlines()


class Key(unittest.TestCase):
    def test_the_key_tauri_made_opens_with_its_password_only(self):
        sign_updater.SecretKey(KEY, PASSWORD)
        with self.assertRaisesRegex(ValueError, "password"):
            sign_updater.SecretKey(KEY, "pass")
        with self.assertRaises(ValueError):
            sign_updater.SecretKey("not a key", PASSWORD)

    def test_scrypt_parameters_are_those_of_the_keys_tauri_writes(self):
        # What the key above holds: 1048576 operations, 32 MiB.
        self.assertEqual(sign_updater.scrypt_params(1048576, 33554432), (15, 1))
        # libsodium's "interactive" limits.
        self.assertEqual(sign_updater.scrypt_params(524288, 16777216), (14, 1))

    def test_a_key_with_minisign_default_limits_opens_too(self):
        # minisign's own keys use 1 GiB of memory (N = 2^20), which Python's maxmem must allow for.
        seed, key_id, salt = bytes(range(32)), bytes(range(8)), bytes(range(32, 64))
        ops, mem = 33554432, 1073741824
        n_log2, p = sign_updater.scrypt_params(ops, mem)
        self.assertEqual((n_log2, p), (20, 1))
        secret = seed + bytes(32)
        plain = key_id + secret + hashlib.blake2b(b"Ed" + key_id + secret, digest_size=32).digest()
        stream = hashlib.scrypt(b"pw", salt=salt, n=1 << n_log2, r=8, p=p, maxmem=(1 << 31) - 1, dklen=104)
        raw = b"EdScB2" + salt + struct.pack("<QQ", ops, mem) + bytes(a ^ b for a, b in zip(plain, stream))
        text = "untrusted comment: minisign encrypted secret key\n" + base64.b64encode(raw).decode() + "\n"
        key = sign_updater.SecretKey(base64.b64encode(text.encode()).decode(), "pw")
        self.assertEqual((key.key_id, key.seed), (key_id, seed))

    def test_the_signature_tauri_made_is_one_release_py_accepts(self):
        # The checker is what the installed copies' format means for the release workflow.
        release.minisign_verify(PUBLIC_KEY, DATA, TAURI_SIGNATURE)
        with self.assertRaises(ValueError):
            release.minisign_verify(PUBLIC_KEY, DATA + b"x", TAURI_SIGNATURE)


class Signature(unittest.TestCase):
    def setUp(self):
        self.key = sign_updater.SecretKey(KEY, PASSWORD)

    def test_a_file_is_signed_so_that_the_checker_accepts_it(self):
        signature = sign_updater.sign_file(self.key, DATA, "PeriHub_0.0.1_amd64.deb", "0.0.1", now=1797069054)
        release.minisign_verify(PUBLIC_KEY, DATA, signature)
        with self.assertRaises(ValueError):
            release.minisign_verify(PUBLIC_KEY, DATA + b"x", signature)

    def test_the_text_has_the_shape_tauri_writes(self):
        ours = decoded(sign_updater.sign_file(self.key, DATA, "fixture.bin", "0.0.1", now=1797069054))
        theirs = decoded(TAURI_SIGNATURE)
        self.assertEqual(ours[0], theirs[0])
        self.assertEqual(ours[2], "trusted comment: timestamp:1797069054\tfile:fixture.bin\tversion:0.0.1")
        self.assertEqual(theirs[2].split("\t")[1:], ["file:fixture.bin", "version:0.0.1"])
        # Same algorithm ("ED": the file's BLAKE2b hash is signed), same key id, same lengths.
        self.assertEqual(base64.b64decode(ours[1])[:10], base64.b64decode(theirs[1])[:10])
        self.assertEqual(len(ours[1]), len(theirs[1]))
        self.assertEqual(len(ours[3]), len(theirs[3]))

    def test_the_trusted_comment_cannot_be_changed(self):
        signature = sign_updater.sign_file(self.key, DATA, "a.deb", "1.0.0", now=1)
        lines = decoded(signature)
        lines[2] = lines[2].replace("a.deb", "b.deb")
        forged = base64.b64encode(("\n".join(lines) + "\n").encode()).decode()
        with self.assertRaisesRegex(ValueError, "comment"):
            release.minisign_verify(PUBLIC_KEY, DATA, forged)


class LatestJson(unittest.TestCase):
    def test_it_is_what_tauri_action_wrote_for_0_12_0(self):
        sigs = {pattern.format(v=VERSION): f"sig-of-{pattern}" for pattern, _ in sign_updater.UPDATER_FILES}
        latest = sign_updater.latest_json(VERSION, sigs, datetime(2026, 12, 10, 21, 33, 48, 621000, tzinfo=timezone.utc))
        self.assertEqual(latest["version"], VERSION)
        self.assertEqual(latest["notes"], "See CHANGELOG.md.")
        self.assertEqual(latest["pub_date"], "2026-12-10T21:33:48.621Z")
        self.assertEqual(
            sorted(latest["platforms"]),
            ["linux-x86_64", "linux-x86_64-appimage", "linux-x86_64-deb", "linux-x86_64-rpm",
             "windows-x86_64", "windows-x86_64-msi", "windows-x86_64-nsis"],
        )
        base = f"https://github.com/hex-dump/perihub/releases/download/v{VERSION}/"
        self.assertEqual(latest["platforms"]["windows-x86_64"]["url"], base + f"PeriHub_{VERSION}_x64-setup.exe")
        self.assertEqual(latest["platforms"]["windows-x86_64-nsis"], latest["platforms"]["windows-x86_64"])
        self.assertEqual(latest["platforms"]["linux-x86_64"]["url"], base + f"PeriHub_{VERSION}_amd64.AppImage")
        self.assertEqual(latest["platforms"]["linux-x86_64-rpm"]["url"], base + f"PeriHub-{VERSION}-1.x86_64.rpm")
        self.assertEqual(latest["platforms"]["windows-x86_64-msi"]["signature"], f"sig-of-PeriHub_{{v}}_x64_en-US.msi")


class Sign(unittest.TestCase):
    """The whole job: installers in, signatures and latest.json out, and `release.py check` accepts them."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.bundles, self.out = self.root / "bundles", self.root / "updater"
        self.bundles.mkdir()
        for pattern, _ in sign_updater.UPDATER_FILES:
            (self.bundles / pattern.format(v=VERSION)).write_bytes(pattern.encode() * 50)
        self.env = mock.patch.dict(os.environ, {"TAURI_SIGNING_PRIVATE_KEY": KEY, "TAURI_SIGNING_PRIVATE_KEY_PASSWORD": PASSWORD})
        self.env.start()
        self.addCleanup(self.env.stop)

    def test_release_py_check_accepts_what_the_signer_made(self):
        sign_updater.sign(str(self.bundles), VERSION, str(self.out), PUBLIC_KEY)
        release_dir = self.root / "release"
        release_dir.mkdir()
        for folder in (self.bundles, self.out):
            for p in folder.iterdir():
                (release_dir / p.name).write_bytes(p.read_bytes())
        (release_dir / f"PeriHub_{VERSION}_x86_64.flatpak").write_bytes(b"flatpak")
        conf = self.root / "app/src-tauri/tauri.conf.json"
        conf.parent.mkdir(parents=True)
        conf.write_text(json.dumps({"plugins": {"updater": {"pubkey": PUBLIC_KEY}}}))
        with mock.patch.object(release, "ROOT", self.root):
            release.check(str(release_dir), VERSION)
        latest = json.loads((release_dir / "latest.json").read_text())
        self.assertEqual(latest["version"], VERSION)
        self.assertTrue((release_dir / "SHA256SUMS.txt").read_text().count("\n") >= 12)

    def test_a_file_missing_from_the_build_stops_the_job(self):
        (self.bundles / f"PeriHub_{VERSION}_amd64.deb").unlink()
        with self.assertRaisesRegex(SystemExit, "missing"):
            sign_updater.sign(str(self.bundles), VERSION, str(self.out), PUBLIC_KEY)
        self.assertFalse(self.out.exists())

    def test_a_key_that_is_not_the_one_in_tauri_conf_stops_the_job(self):
        # A public key of another key: one byte of the key id is changed.
        text = base64.b64decode(PUBLIC_KEY).decode().splitlines()
        body = bytearray(base64.b64decode(text[1]))
        body[5] ^= 0xFF
        text[1] = base64.b64encode(bytes(body)).decode()
        other = base64.b64encode(("\n".join(text) + "\n").encode()).decode()
        with self.assertRaisesRegex(SystemExit, "does not match"):
            sign_updater.sign(str(self.bundles), VERSION, str(self.out), other)

    def test_without_the_key_the_job_stops(self):
        with mock.patch.dict(os.environ, {"TAURI_SIGNING_PRIVATE_KEY": ""}):
            with self.assertRaisesRegex(SystemExit, "not available"):
                sign_updater.sign(str(self.bundles), VERSION, str(self.out), PUBLIC_KEY)

    def test_a_wrong_password_stops_the_job(self):
        with mock.patch.dict(os.environ, {"TAURI_SIGNING_PRIVATE_KEY_PASSWORD": "wrong"}):
            with self.assertRaisesRegex(SystemExit, "password"):
                sign_updater.sign(str(self.bundles), VERSION, str(self.out), PUBLIC_KEY)


if __name__ == "__main__":
    unittest.main()
