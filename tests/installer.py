"""Exercise the real POSIX installer with disposable release and platform fixtures."""

import hashlib
import io
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest


INSTALLER = Path(__file__).resolve().parents[1] / "scripts/install-homelab.sh"


class InstallerTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.bin = self.root / "commands"
        self.bin.mkdir()
        self.home = self.root / "home"
        self.home.mkdir()
        self.destination = self.root / "install with spaces"
        self.destination.mkdir()
        self.current = self.destination / "homelab"
        self.current.write_text("existing executable")
        self.config = self.home / ".config/homelab/config.toml"
        self.config.parent.mkdir(parents=True)
        self.config.write_text("existing settings")
        self.env = {
            **os.environ,
            "PATH": f"{self.bin}:{os.environ['PATH']}",
            "HOME": str(self.home),
            "TMPDIR": str(self.root),
            "HOMELAB_VERSION": "0.1.0",
            "HOMELAB_CHANNEL": "stable",
            "HOMELAB_INSTALL_DIR": str(self.destination),
            "FIXTURE": str(self.root),
            "TEST_OS": "Linux",
            "TEST_ARCH": "aarch64",
            "TEST_OS_VERSION": "15.0",
            "TEST_LIBC": "glibc 2.39",
        }
        self.command("uname", 'case "$1" in -s) echo "$TEST_OS";; -m) echo "$TEST_ARCH";; esac')
        self.command("sw_vers", 'echo "$TEST_OS_VERSION"')
        self.command("getconf", 'echo "$TEST_LIBC"')
        self.command("curl", """
output=
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output) output=$2; shift ;;
        https://*) url=$1 ;;
    esac
    shift
done
printf '%s\\n' "$url" >> "$FIXTURE/downloads"
[ "${TEST_DOWNLOAD_FAIL:-no}" != yes ] || exit 22
case "$url" in
    https://github.com/sudokoi/homelab/releases/download/v0.1.0/*) ;;
    https://raw.githubusercontent.com/sudokoi/homelab/release-channels/*.txt) ;;
    *) exit 22 ;;
esac
cp "$FIXTURE/${url##*/}" "$output"
""")

    def command(self, name, body):
        path = self.bin / name
        path.write_text(f"#!/bin/sh\nset -eu\n{body}\n")
        path.chmod(0o755)

    def release(self, target, version_output="homelab 0.1.0", entry="homelab"):
        name = f"homelab-0.1.0-{target}"
        archive = self.root / f"{name}.tar.gz"
        data = f"#!/bin/sh\nprintf '%s\\n' '{version_output}'\n".encode()
        with tarfile.open(archive, "w:gz") as output:
            info = tarfile.TarInfo(f"{name}/{entry}")
            info.mode = 0o755
            info.size = len(data)
            output.addfile(info, io.BytesIO(data))
        digest = hashlib.sha256(archive.read_bytes()).hexdigest()
        (self.root / "SHA256SUMS").write_text(f"{digest}  {archive.name}\n")
        return archive

    def install(self):
        result = subprocess.run(
            ["sh", str(INSTALLER)], env=self.env, capture_output=True, text=True, timeout=20
        )
        self.assertEqual(self.config.read_text(), "existing settings")
        self.assertEqual(list(self.root.glob("homelab-install.*")), [])
        self.assertEqual(list(self.destination.glob(".homelab.*")), [])
        return result

    def test_all_platforms_and_repeated_install(self):
        for system, arch, target in [
            ("Darwin", "arm64", "aarch64-apple-darwin"),
            ("Darwin", "x86_64", "x86_64-apple-darwin"),
            ("Linux", "aarch64", "aarch64-unknown-linux-gnu"),
            ("Linux", "x86_64", "x86_64-unknown-linux-gnu"),
        ]:
            with self.subTest(target=target):
                self.env.update(TEST_OS=system, TEST_ARCH=arch)
                self.release(target)
                for _ in range(2):
                    result = self.install()
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertEqual(
                        subprocess.check_output([str(self.current), "--version"], text=True).strip(),
                        "homelab 0.1.0",
                    )
                    self.assertIn(f"for {target}", result.stdout)

    def test_checksum_failure_preserves_existing_install(self):
        archive = self.release("aarch64-unknown-linux-gnu")
        archive.write_bytes(archive.read_bytes() + b"corruption")
        result = self.install()
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("Checksum mismatch", result.stderr)
        self.assertEqual(self.current.read_text(), "existing executable")

    def test_download_failure_preserves_existing_install(self):
        self.env["TEST_DOWNLOAD_FAIL"] = "yes"
        self.assertNotEqual(self.install().returncode, 0)
        self.assertEqual(self.current.read_text(), "existing executable")

    def test_invalid_or_missing_checksum_preserves_existing_install(self):
        archive = self.release("aarch64-unknown-linux-gnu")
        valid = (self.root / "SHA256SUMS").read_text()
        for contents in ["", valid + valid, f"{'g' * 64}  {archive.name}\n"]:
            with self.subTest(contents=contents):
                (self.root / "SHA256SUMS").write_text(contents)
                self.assertNotEqual(self.install().returncode, 0)
                self.assertEqual(self.current.read_text(), "existing executable")

    def test_wrong_executable_or_missing_archive_member_preserves_install(self):
        for entry, version in [("homelab", "homelab 0.9.0"), ("other", "homelab 0.1.0")]:
            with self.subTest(entry=entry):
                self.release("aarch64-unknown-linux-gnu", version, entry)
                self.assertNotEqual(self.install().returncode, 0)
                self.assertEqual(self.current.read_text(), "existing executable")

    def test_unsupported_platforms_fail_before_download(self):
        for overrides in [
            {"TEST_OS": "FreeBSD"},
            {"TEST_ARCH": "armv7l"},
            {"TEST_OS": "Darwin", "TEST_OS_VERSION": "14.7"},
            {"TEST_LIBC": "glibc 2.38"},
            {"TEST_LIBC": "musl 1.2"},
            {"HOMELAB_VERSION": "../../other"},
            {"HOMELAB_INSTALL_DIR": "relative"},
        ]:
            with self.subTest(overrides=overrides):
                original = self.env.copy()
                self.env.update(overrides)
                self.assertNotEqual(self.install().returncode, 0)
                self.assertFalse((self.root / "downloads").exists())
                self.assertEqual(self.current.read_text(), "existing executable")
                self.env = original

    def test_default_install_directory_and_v_prefix(self):
        del self.env["HOMELAB_INSTALL_DIR"]
        self.env["HOMELAB_VERSION"] = "v0.1.0"
        self.release("aarch64-unknown-linux-gnu")
        result = self.install()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((self.home / ".local/bin/homelab").is_file())
        self.assertEqual(self.current.read_text(), "existing executable")

    def test_channels_and_explicit_version_override(self):
        self.release("aarch64-unknown-linux-gnu")
        for channel in ["stable", "preview"]:
            with self.subTest(channel=channel):
                self.env.pop("HOMELAB_VERSION", None)
                self.env["HOMELAB_CHANNEL"] = channel
                (self.root / f"{channel}.txt").write_text("0.1.0\n")
                self.assertEqual(self.install().returncode, 0)
                self.assertIn(f"/{channel}.txt", (self.root / "downloads").read_text())
        (self.root / "downloads").unlink()
        self.env["HOMELAB_VERSION"] = "v0.1.0"
        (self.root / "preview.txt").write_text("unavailable\n")
        self.assertEqual(self.install().returncode, 0)
        self.assertNotIn("release-channels", (self.root / "downloads").read_text())

    def test_invalid_or_unavailable_channel_preserves_install(self):
        self.env.pop("HOMELAB_VERSION")
        for value in ["unavailable\n", "../../other", "0.1.0\n0.2.0\n", "0.2.0-rc.1", ""]:
            with self.subTest(value=value):
                (self.root / "stable.txt").write_text(value)
                result = self.install()
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(self.current.read_text(), "existing executable")
        self.env["HOMELAB_CHANNEL"] = "nightly"
        self.assertNotEqual(self.install().returncode, 0)


if __name__ == "__main__":
    unittest.main()
