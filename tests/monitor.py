"""Exercise the Pi installer in a temporary filesystem with fake system services."""
import hashlib
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

source = Path(__file__).resolve().parents[1] / "crates/core/src/provision"


class MonitorInstaller(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.binary = self.root / "usr/local/bin/homelab-monitor"
        self.unit = self.root / "etc/systemd/system/homelab-monitor.service"
        for directory in [self.binary.parent, self.unit.parent]:
            directory.mkdir(parents=True)
        script = (source / "monitor.sh").read_text()
        self.script = script.replace("/etc/systemd", f"{self.root}/etc/systemd").replace(
            "/usr/local/bin", str(self.binary.parent)
        )
        for name, body in {
            "systemctl": """
                case "$*" in
                  *LoadState*) echo not-found ;;
                  *FragmentPath*) echo "$UNIT" ;;
                esac
            """,
            "ss": 'echo "$LISTENERS"',
            "curl": 'exit "$HEALTH"',
        }.items():
            path = self.root / name
            path.write_text("#!/bin/sh\n" + body)
            path.chmod(0o755)

    def change(self, action, data=b"original", **options):
        env = dict(PATH=f"{self.root}:{os.environ['PATH']}", action=action,
                   service=(source / "monitor.service").read_text(), UNIT=str(self.unit),
                   digest=hashlib.sha256(data).hexdigest(), HEALTH="0", LISTENERS="")
        env.update(options)
        return subprocess.run(["sh", "-ec", self.script], input=data, env=env,
                              capture_output=True).returncode

    def test_conflicts_and_corruption_leave_no_install(self):
        for opts in [{"LISTENERS": "taken"}, {"digest": "0"*64}, {"HEALTH": "1"}]:
            self.assertNotEqual(self.change("install", **opts), 0)
            self.assertFalse(self.binary.exists())
            self.assertFalse(self.unit.exists())
        self.unit.write_text("unmanaged")
        for action in ["install", "upgrade", "uninstall"]:
            self.assertNotEqual(self.change(action), 0)
            self.assertEqual(self.unit.read_text(), "unmanaged")

    def test_restore_after_failed_upgrade(self):
        self.assertEqual(self.change("install"), 0)
        self.assertNotEqual(self.change("upgrade", b"broken", HEALTH="1"), 0)
        self.assertEqual(self.binary.read_bytes(), b"original")
        self.assertEqual(self.change("upgrade", b"new"), 0)
        self.assertEqual(self.binary.read_bytes(), b"new")
        self.assertEqual(self.change("uninstall"), 0)
        self.assertFalse(self.unit.exists())
        self.assertFalse(self.binary.exists())


if __name__ == "__main__":
    unittest.main()
