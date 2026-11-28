"""Check the read-only probe against real kernel locks in the disposable container."""
import fcntl
import json
from pathlib import Path
import subprocess


script = 'section() { printf "\\n@@%s\\n" "$1"; }\n' + Path("/test/preflight.sh").read_text()


def probe():
    # Run as an unprivileged SSH-like account while root owns the lock.
    result = subprocess.run(
        ["runuser", "-u", "nobody", "--", "sh"],
        input=script, text=True, capture_output=True, check=True,
        env={"PATH": "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
             "SSH_CONNECTION": "192.0.2.1 40000 192.0.2.2 22"},
    )
    sections = dict(part.split("\n", 1) for part in result.stdout.split("\n@@")[1:])
    locks = json.loads(sections["upgrade_locks"])["locks"]
    identities = {f'{lock["maj:min"]} {lock["inode"]}' for lock in locks}
    files = set(sections["upgrade_lock_files"].splitlines())
    assert len(sections["upgrade_lock_files"].splitlines()) == 4
    assert "unknown" not in files
    assert sections["upgrade_ssh"].strip() == "192.0.2.1 40000 192.0.2.2 22"
    return identities & files


assert not probe()
for path in ["/var/lib/dpkg/lock", "/var/lib/dpkg/lock-frontend",
             "/var/lib/apt/lists/lock", "/var/cache/apt/archives/lock"]:
    with open(path, "a") as lock:
        fcntl.lockf(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        assert probe(), f"Root-owned lock was not visible: {path}"
    assert not probe(), f"Released lock still reported busy: {path}"
print("Read-only preflight detects root-owned package locks and released locks.")
