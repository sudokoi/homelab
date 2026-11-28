## Homelab 0.1.0 preview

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

### Preview limits

Fresh-Pi provisioning, real reboot/interruption recovery, external subnet and
exit-node connectivity, and production certificate issuance/renewal still need
dedicated acceptance evidence. Caddy disable/re-enable is tested in containers;
hardware acceptance remains pending. This release is not a production-readiness claim.

Existing Caddy configurations outside the supported subset are preserved and
cannot be adopted. Setup recipes exclude device identity, credentials, certificates,
and application data. Raspberry Pi Connect is observed, not managed.

See the [verification record](https://github.com/sudokoi/homelab/blob/v0.1.0/docs/verification.md)
for completed checks and remaining hardware evidence.

### Installation

Controller targets: macOS 15 or later and Linux with glibc 2.39 or later, on ARM64
or x86-64. The browser dashboard is bundled in the executable.
Each archive includes the executable, MIT license, and example profile.

Check the archive against `SHA256SUMS`, extract it, then run `homelab --help`.
Run `homelab serve` to add a Pi profile in the dashboard.
The executable is not code-signed or notarized.
