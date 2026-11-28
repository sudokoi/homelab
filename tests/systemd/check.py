"""Real systemd/Caddy tests. This file runs only inside the disposable container."""

import hashlib
import http.server
import os
from pathlib import Path
import signal
import subprocess
import threading
import time


ADDRESS = "100.64.0.10"
CONFIG = Path("/etc/caddy/Caddyfile")
UNIT = Path("/etc/systemd/system/caddy.service")
PRODUCTION_UNIT = Path("/test/provision/caddy.service").read_text()
STATE = Path("/var/lib/caddy")
CA = STATE / ".local/share/caddy/pki/authorities/local/root.crt"
MARKER = STATE / "homelab-activation-entered"


def run(*args, check=True, **kwargs):
    result = subprocess.run(
        args, text=True, capture_output=True, timeout=45, **kwargs
    )
    if check and result.returncode:
        raise RuntimeError(f"{args}: exit {result.returncode}\n{result.stdout}{result.stderr}")
    return result


def wait_for(description, predicate, seconds=40):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        if predicate():
            return
        time.sleep(0.25)
    raise AssertionError(f"Timed out: {description}")


def active():
    return run("systemctl", "is-active", "--quiet", "caddy", check=False).returncode == 0


def payload(config, unit=PRODUCTION_UNIT):
    return f"{len(config.splitlines())}\n{config}{unit}"


def activate(config, unit=PRODUCTION_UNIT, check=True):
    return run(
        "sh", "-eu", "/test/provision/activate-caddy.sh",
        input=payload(config, unit), check=check,
    )


def request(host="media.home.example.com", scheme="https"):
    port = 443 if scheme == "https" else 80
    return run(
        "curl", "--silent", "--show-error", "--noproxy", "*",
        "--connect-timeout", "1", "--max-time", "3",
        "--resolve", f"{host}:{port}:{ADDRESS}",
        "--cacert", str(CA), "--write-out", "\n%{http_code}",
        f"{scheme}://{host}/", check=False,
    )


def healthy():
    response = request()
    return response.returncode == 0 and response.stdout == "healthy upstream\n200"


def retained_state():
    files = [CONFIG, UNIT, Path("/etc/caddy/cloudflare.env")]
    certificates = sorted(
        path for path in STATE.rglob("*")
        if path.is_file() and path.suffix in {".crt", ".key"}
    )
    assert CA in certificates and any("/certificates/" in str(p) for p in certificates)
    files += certificates
    return {str(path): hashlib.sha256(path.read_bytes()).hexdigest() for path in files}


def restored(config):
    assert CONFIG.read_text() == config
    assert UNIT.read_text() == PRODUCTION_UNIT
    assert run("systemctl", "is-enabled", "caddy").stdout.strip() == "enabled"
    wait_for("healthy restored Caddy", healthy)


class Upstream(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"healthy upstream")

    def log_message(self, *args):
        pass


def interrupt_activation(config, signum):
    MARKER.unlink(missing_ok=True)
    candidate = config.replace("No service configured.", "Interrupted candidate.")
    unit = PRODUCTION_UNIT.replace(
        "ExecStart=",
        f"ExecStartPre=/usr/bin/touch {MARKER}\n"
        "ExecStartPre=/usr/bin/sleep 300\nExecStart=", 1,
    )
    path = Path("/test/interrupted-payload")
    path.write_text(payload(candidate, unit))
    with path.open() as stdin, Path(f"/test/activation-{signum}.log").open("w") as output:
        process = subprocess.Popen(
            ["sh", "-eu", "/test/provision/activate-caddy.sh"],
            stdin=stdin, stdout=output, stderr=output, start_new_session=True,
        )
        try:
            wait_for("candidate service reached ExecStartPre", MARKER.exists)
            assert CONFIG.read_text() == candidate
            assert UNIT.read_text() == unit
            assert Path("/etc/caddy/Caddyfile.homelab-previous").read_text() == config
            assert Path("/etc/caddy/caddy.service.homelab-previous").read_text() == PRODUCTION_UNIT
            os.killpg(process.pid, signum)
            assert process.wait(timeout=45) != 0
            if signum == signal.SIGKILL:
                # SIGKILL cannot run the rollback trap. Inspect retained copies, cancel
                # the outstanding systemd job, then explicitly activate a fresh candidate.
                run("systemctl", "stop", "caddy")
                assert CONFIG.read_text() == candidate
                assert Path("/etc/caddy/Caddyfile.homelab-previous").read_text() == config
                activate(config)
            restored(config)
        finally:
            if process.poll() is None:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait(timeout=5)


def upgrade_recovery():
    commands = Path("/test/upgrade-bin")
    commands.mkdir(exist_ok=True)
    original = Path("/usr/local/bin/caddy").read_bytes()
    Path("/test/upgrade-original").write_bytes(original)
    Path("/test/upgrade-original").chmod(0o755)
    (commands / "apt-get").write_text("#!/bin/sh\nexit 0\n")
    (commands / "go").write_text(
        '#!/bin/sh\nset -eu\nwhile [ "$#" -gt 0 ]; do\n'
        'if [ "$1" = --output ]; then cp /test/upgrade-candidate "$2"; exit 0; fi\n'
        'shift\ndone\nexit 1\n'
    )
    for command in commands.iterdir():
        command.chmod(0o755)
    environment = {**os.environ, "PATH": f"{commands}:{os.environ['PATH']}", "HOMELAB_UPGRADE_VERSION": "2.11.9"}
    candidate = Path("/test/upgrade-candidate")
    candidate.write_bytes(original)
    candidate.chmod(0o755)
    run("sh", "-eu", "/test/provision/upgrade-caddy.sh", env=environment)
    wait_for("Caddy after binary replacement", healthy)
    assert Path("/usr/local/bin/caddy.homelab-previous").read_bytes() == original
    # This candidate passes version/module/config validation, then fails real service startup.
    candidate.write_text(
        '#!/bin/sh\ncase "$1" in\n'
        'version|list-modules|validate) exec /test/upgrade-original "$@" ;;\n'
        '*) exit 1 ;;\nesac\n'
    )
    result = run("sh", "-eu", "/test/provision/upgrade-caddy.sh", env=environment, check=False)
    assert result.returncode != 0
    assert Path("/usr/local/bin/caddy").read_bytes() == original
    wait_for("Caddy after failed binary upgrade rollback", healthy)
    print("PASS: real binary replacement and service-start failure restore the previous executable")


def main():
    assert os.environ.get("container") == "docker" and Path("/.dockerenv").exists()
    assert Path("/proc/1/comm").read_text().strip() == "systemd"
    assert run("systemctl", "--version").stdout.startswith("systemd ")
    # The dependency is real systemd, but this is not a Tailscale daemon or identity.
    Path("/etc/systemd/system/tailscaled.service").write_text(
        "[Service]\nType=oneshot\nExecStart=/usr/bin/true\nRemainAfterExit=yes\n"
    )
    run("ip", "link", "add", "tailscale-test", "type", "dummy")
    run("ip", "link", "set", "tailscale-test", "up")
    run("ip", "address", "add", f"{ADDRESS}/32", "dev", "tailscale-test")
    # No public DNS, ACME endpoint, or production token is used.
    config = Path("/test/Caddyfile").read_text().replace(
        "tls {\n        dns cloudflare {env.CF_API_TOKEN}\n"
        "        resolvers 1.1.1.1 1.0.0.1\n    }",
        "tls internal",
    ).replace("https://files.local:8443", "http://127.0.0.1:8097")
    assert "dns cloudflare" not in config and "tls internal" in config
    run(
        "sh", "-eu", "/test/provision/caddy-credential.sh",
        input="0123456789012345678901234567890123456789\n",
    )
    upstream = http.server.ThreadingHTTPServer(("127.0.0.1", 8096), Upstream)
    threading.Thread(target=upstream.serve_forever, daemon=True).start()
    try:
        activate(config)
        wait_for("local-CA HTTPS through the real Caddy service", healthy)
        assert request("unknown.home.example.com").stdout.endswith("\n404")
        assert request("files.home.example.com").stdout.endswith("\n502")
        assert healthy(), "Unavailable upstream affected the healthy route"
        assert request(scheme="http").stdout.endswith("\n301")
        static = config.replace(
            "reverse_proxy http://127.0.0.1:8097",
            'respond `Ready #1\nsecond line\\n literal "quote"` 201',
        )
        activate(static)
        assert request("files.home.example.com").stdout == 'Ready #1\nsecond line\\n literal "quote"\n201'
        assert healthy()
        activate(config)
        wait_for("proxy route after static-response check", healthy)
        print("PASS: static response preserves literal newlines, backslashes, quotes, and status")
        before = retained_state()
        credential = Path("/etc/caddy/cloudflare.env").stat()
        assert (credential.st_uid, credential.st_gid, credential.st_mode & 0o777) == (0, 0, 0o600)
        print("PASS: real systemd activation, trusted local TLS, redirects, and route isolation")
        upgrade_recovery()
        assert retained_state() == before

        run("systemctl", "disable", "--now", "caddy")
        assert not active()
        assert run("systemctl", "is-enabled", "caddy", check=False).stdout.strip() == "disabled"
        assert request().returncode != 0
        assert retained_state() == before
        # Re-enable through the actual activation script, not just systemctl start.
        activate(config)
        wait_for("Caddy after re-enable", healthy)
        assert retained_state() == before
        print("PASS: disable/re-enable retains configuration, credentials, and certificate keys")

        run("systemctl", "stop", "caddy")
        run("ip", "address", "del", f"{ADDRESS}/32", "dev", "tailscale-test")
        run("systemctl", "start", "--no-block", "caddy")
        wait_for(
            "failed bind triggered automatic restart",
            lambda: int(run("systemctl", "show", "caddy", "-p", "NRestarts", "--value").stdout) > 0,
        )
        assert not active()
        assert run("systemctl", "is-active", "tailscaled").stdout.strip() == "active"
        run("ip", "address", "add", f"{ADDRESS}/32", "dev", "tailscale-test")
        wait_for("automatic recovery after address appears", healthy)
        assert retained_state() == before
        print("PASS: automatic recovery when the private address becomes available late")

        failing_unit = PRODUCTION_UNIT.replace("ExecStart=", "ExecStartPre=/usr/bin/false\nExecStart=", 1)
        result = activate(config, failing_unit, check=False)
        assert result.returncode != 0
        restored(config)
        assert retained_state() == before
        print("PASS: real service-start failure restores files and service state")

        for signum in [signal.SIGTERM, signal.SIGKILL]:
            interrupt_activation(config, signum)
            assert retained_state() == before
            print(f"PASS: {signum.name} during activation and recovery")
    finally:
        upstream.shutdown()
        upstream.server_close()


if __name__ == "__main__":
    main()
