"""Run destructive service tests only in a disposable, network-isolated container."""

import pathlib
import subprocess
import time
import uuid


def docker(*args, **kwargs):
    return subprocess.run(
        ["docker", *args], text=True, capture_output=True, timeout=30, **kwargs
    )


def main():
    name = f"homelab-systemd-{uuid.uuid4().hex[:12]}"
    artifacts = pathlib.Path("artifacts/systemd")
    artifacts.mkdir(parents=True, exist_ok=True)
    try:
        started = docker(
            "run", "--detach", "--name", name,
            "--privileged", "--cgroupns=private", "--network=none",
            "--tmpfs", "/run", "--tmpfs", "/run/lock", "--tmpfs", "/tmp",
            "homelab-systemd",
        )
        if started.returncode:
            raise RuntimeError(started.stderr)
        deadline = time.monotonic() + 60
        while time.monotonic() < deadline:
            ready = docker("exec", name, "systemctl", "is-active", "basic.target")
            if ready.returncode == 0:
                break
            time.sleep(1)
        else:
            raise RuntimeError("Container systemd did not reach basic.target")
        result = subprocess.run(
            ["docker", "exec", name, "python3", "-u", "/test/check-systemd.py"],
            text=True, capture_output=True, timeout=300,
        )
        (artifacts / "checks.log").write_text(result.stdout + result.stderr)
        print(result.stdout, end="")
        print(result.stderr, end="")
        result.check_returncode()
    finally:
        for filename, args in [
            ("container.log", ["logs", name]),
            ("journal.log", ["exec", name, "journalctl", "-b", "--no-pager"]),
            ("services.log", ["exec", name, "systemctl", "status", "caddy", "tailscaled"]),
            ("activation.log", ["exec", name, "sh", "-c", "cat /test/activation-*.log"]),
        ]:
            result = docker(*args)
            (artifacts / filename).write_text(result.stdout + result.stderr)
        docker("rm", "--force", name)


if __name__ == "__main__":
    main()
