# Disposable systemd acceptance tests

Run these tests in a disposable Linux VM with Docker, such as the GitHub runner.
The runner creates and removes a privileged container with its own network and
cgroup namespaces. It publishes no ports and mounts no host directories.
The test container has no external network access.

```sh
docker build -f tests/linux/Dockerfile -t homelab-provisioning .
docker build -f tests/systemd/Dockerfile -t homelab-systemd .
python3 tests/systemd/run.py
```

The image reuses the pinned Caddy installation from the package-test image.
It replaces the systemd test doubles with Debian's real systemd.
The suite runs the production Caddy unit and activation/credential scripts.
It checks:

- Local-CA TLS, HTTP redirects, unknown-host `404`, and upstream failure isolation.
- Disable/re-enable with unchanged configuration, credentials, and certificate keys.
- Automatic startup retry when a private address appears after the service starts.
- Rollback after an actual systemd service-start failure.
- `SIGTERM` during activation, including automatic restoration.
- `SIGKILL` during activation, retained recovery copies, and explicit fresh activation.

An `ExecStartPre` barrier makes interruption timing deterministic.
The suite waits until candidate files are installed and the real service-start job
is running before signalling the activation process group.
`SIGKILL` cannot execute a rollback trap. That case inspects the retained state,
cancels the outstanding service job, and explicitly activates a fresh candidate.

The Tailscale dependency is a fixture unit. A dummy interface provides its address.
The wildcard certificate comes from Caddy's local CA, and curl checks it against
that CA. The certificate credential is fake.
These tests do not authenticate a Tailscale device, call Cloudflare, use public
ACME servers, or exercise Raspberry Pi boot firmware.

The runner saves results and journals in `artifacts/systemd/`, including on failure.
The `Disposable systemd tests` workflow uploads those diagnostics for seven days.
