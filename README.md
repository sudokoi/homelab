# <img src="dashboard/public/favicon.svg" width="24" height="24" alt=""> Homelab

Homelab helps you inspect, configure, and reproduce a Raspberry Pi setup.
It runs on your computer and connects to the Pi through SSH.
One executable includes a browser dashboard and a command-line interface.

![Homelab overview showing live Raspberry Pi resource usage, uptime, and service status](docs/screenshots/overview.png)

## What it does

- Shows hardware health and service status.
- Manages named Pi profiles through guided forms or TOML.
- Adopts compatible settings from an existing Pi.
- Configures Tailscale subnet routing and exit-node advertising.
- Manages optional Caddy services with private HTTPS and Cloudflare certificates.
- Exports setup recipes without credentials or device identity.
- Records operation progress and supports recovery after interruption.
- Checks releases and reviews exact Tailscale and Caddy upgrades.
- Explains health problems and records local health history and alerts.

The dashboard opens at `http://homelab.localhost:8080` on your computer only.
It uses a free port if 8080 is busy.
The optional [Pi monitor](docs/pi-monitor.md) shows live readings and history
over private HTTPS when your computer is off.
Managed web services use Tailscale-only listeners.
Homelab observes Raspberry Pi Connect but does not configure it.

## How it works

**Inspect → Adopt → Plan → Apply**

Inspection reads the Pi's current state.
Adoption saves selected settings into a local profile.
A change plan shows the proposed remote changes.
Homelab applies those changes only after your approval.

<details>
<summary>See a completed Caddy installation in Activity</summary>

![Activity showing a completed Caddy installation with three steps, their outcomes, and the total duration](docs/screenshots/activity.png)

</details>

Setup recipes describe desired settings for another Pi.
They do not contain OS images, application data, or device credentials.

## Requirements

| System | Requirement |
| --- | --- |
| Your computer | macOS 15 or later on Apple Silicon, or Linux with glibc 2.39 or later on ARM64 or x86-64. |
| Managed Pi | Raspberry Pi OS Lite based on Debian 13, ARM64. |
| Access | SSH access to the Pi. Provisioning also requires sudo. |

## Start

Install the latest stable release:

```sh
curl -fsSL https://raw.githubusercontent.com/sudokoi/homelab/main/scripts/install-homelab.sh | sh
```

The installer checks the release checksum and installs the executable to `~/.local/bin`.
Start the dashboard:

```sh
~/.local/bin/homelab serve
```

If your browser cannot resolve `homelab.localhost`, restart with
`~/.local/bin/homelab serve --use-ip` and open the new
[dashboard launch link](docs/usage.md#browser-dashboard).

Run `homelab upgrade` (alias `homelab update`) to install the latest stable
controller. Restart `homelab serve` after upgrading. For versions through
`0.3.1`, rerun the installer above to get the new command.

See the [installation guide](docs/releases.md#install-an-executable) for manual downloads and installer options.
Add a Pi profile in the dashboard.
Inspect the Pi before you adopt or change its settings.
See the [usage guide](docs/usage.md) for configuration and CLI commands.

Read the [release notes](docs/release-notes.md) and [verification record](docs/verification.md) for tested behavior and remaining hardware checks.

## Documentation

| Document | Contents |
| --- | --- |
| [Usage](docs/usage.md) | Profiles, SSH access, adoption, provisioning, recipes, and recovery. |
| [Maintenance](docs/maintenance.md) | Release checks, service upgrades, diagnostics, history, and alerts. |
| [Architecture](docs/architecture.md) | Components, storage, interfaces, and access boundaries. |
| [Architecture decisions](docs/decisions/README.md) | Accepted decisions, reasons, scope, and deferred features. |
| [Project terms](CONTEXT.md) | Definitions used in the code and documentation. |
| [Development](docs/development.md) | Source builds, local checks, and disposable test environments. |
| [Releases](docs/releases.md) | Installation, supported platforms, versioning, and publication. |
| [Verification](docs/verification.md) | Test evidence and remaining acceptance checks. |

## License

[MIT](LICENSE).
