## Homelab

Homelab is a local Raspberry Pi manager. It runs on your computer and connects
through SSH to Raspberry Pi OS Lite (Debian 13, ARM64).

### Included

- One executable with a bundled, authenticated local dashboard and CLI.
- Hardware health, Tailscale, Caddy, and Raspberry Pi Connect inspection.
- Guided profiles and credential-free setup recipe import/export.
- Explicit inspect → adopt → plan → apply workflow with drift checks.
- Tailscale subnet and exit-node advertising configuration.
- Optional private Caddy routes with Cloudflare wildcard certificates.
- Operation history, timestamped progress, and stop-after-current-step controls.
- Optional read-only Pi monitor with live metrics, service status, alerts, and
  up to 30 days of history while the controller is offline.
- Published-release checks and reviewed exact-version Tailscale/Caddy upgrades.
- Upgrade preflight for disk space, package locks, required tools, and SSH connection type.
- Guided diagnostics with specific troubleshooting actions.
- Local 30-day health history, alert resolution/recurrence, and optional browser notifications.
- Opt-in monitoring while the controller runs, including with the dashboard closed.
- Stable/preview installer channels and explicit version selection.

Configuration saves and adoption remain local-only. Service upgrades require a reviewed plan.
Use a direct LAN connection for Tailscale upgrades.
See the [maintenance guide](https://github.com/sudokoi/homelab/blob/main/docs/maintenance.md).

### Verification limits

Fresh-Pi provisioning, real reboot/interruption recovery, external subnet and
exit-node connectivity, and production certificate issuance/renewal still need
dedicated acceptance evidence. Caddy disable/re-enable is tested in containers;
hardware acceptance remains pending. This release is not a production-readiness claim.

Existing Caddy configurations outside the supported subset are preserved and
cannot be adopted. Setup recipes exclude device identity, credentials, certificates,
and application data. Raspberry Pi Connect is observed, not managed.

See the [verification record](https://github.com/sudokoi/homelab/blob/main/docs/verification.md)
for completed checks and remaining hardware evidence.

### Installation

For the optional [Pi monitor](https://github.com/sudokoi/homelab/blob/main/docs/pi-monitor.md), the controller downloads and verifies
the matching ARM64 Linux executable when you review installation or an upgrade.

Controller targets: macOS 15 or later on Apple Silicon and Linux with glibc 2.39
or later on ARM64 or x86-64. The browser dashboard is bundled in the executable.
Each archive includes the executable, MIT license, and example profile.

Check the archive against `SHA256SUMS`, extract it, then run `homelab --help`.
Alternatively, install the latest stable release:

```sh
curl -fsSL https://raw.githubusercontent.com/sudokoi/homelab/main/scripts/install-homelab.sh | sh
```

Run `homelab serve` to add a Pi profile in the dashboard.
The executable is not code-signed or notarized.
