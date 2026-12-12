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
        self.account = self.root / "account"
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
            "getent": """
                test "$1" = passwd && test "$2" = homelab-metrics || exit 2
                test -f "$ACCOUNT" || exit 2
                cat "$ACCOUNT"
            """,
            "id": 'if [ "$1" = -gn ]; then echo homelab-metrics; else echo 995; fi',
            "runuser": 'test "$2" = homelab-metrics && exit "$BUS"',
            "systemd-sysusers": """
                test "$1" = --inline || exit 1
                echo 'homelab-metrics:x:995:995:Homelab Pi monitor:/nonexistent:/usr/sbin/nologin' > "$ACCOUNT"
            """,
        }.items():
            path = self.root / name
            path.write_text("#!/bin/sh\n" + body)
            path.chmod(0o755)

    def change(self, action, data=b"original", **options):
        env = dict(PATH=f"{self.root}:{os.environ['PATH']}", action=action,
                   service=(source / "monitor.service").read_text(), UNIT=str(self.unit), ACCOUNT=str(self.account),
                   digest=hashlib.sha256(data).hexdigest(), HEALTH="0", LISTENERS="", BUS="0")
        env.update(options)
        return subprocess.run(["sh", "-ec", self.script], input=data, env=env,
                              capture_output=True).returncode

    def test_conflicts_and_corruption_leave_no_install(self):
        for opts in [{"LISTENERS": "taken"}, {"digest": "0"*64}, {"HEALTH": "1"}, {"BUS": "1"}]:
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

    def test_upgrade_uses_a_named_account_and_keeps_the_state_directory(self):
        self.assertEqual(self.change("install"), 0)
        self.unit.write_text("# Managed by Homelab Monitor\n[Service]\nDynamicUser=yes\nStateDirectory=homelab-monitor\n")
        self.account.unlink(missing_ok=True)
        self.assertEqual(self.change("upgrade"), 0)
        self.assertTrue(self.account.exists())
        self.assertIn("User=homelab-metrics\n", self.unit.read_text())
        self.assertIn("StateDirectory=homelab-monitor\n", self.unit.read_text())
        self.assertNotIn("DynamicUser=yes", self.unit.read_text())

    def test_reject_unrelated_account(self):
        self.account.write_text("homelab-metrics:x:1000:1000:User:/home/user:/bin/sh\n")
        self.assertNotEqual(self.change("install"), 0)
        self.assertFalse(self.unit.exists())


if __name__ == "__main__":
    unittest.main()
