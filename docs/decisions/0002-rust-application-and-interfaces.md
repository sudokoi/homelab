---
status: accepted
date: 2026-11-28
---

# Share one Rust application layer

[ADR 0011](0011-svelte-dashboard.md) replaces the browser framework decision only.

The user wants one executable with a browser dashboard and CLI commands.
Use Rust for both interfaces and share the logic that inspects and configures a Pi.

## Decision

Use these components:

| Component | Responsibility |
| --- | --- |
| Axum | Local HTTP service and dashboard endpoints. |
| Leptos | Browser interface. |
| Tokio | Asynchronous operations. |
| russh | SSH connections. |
| Clap | CLI arguments and commands. |
| SQLite | Local operation history. |

Bundle browser assets into each release executable.
Users do not need a separate frontend installation.
Source builds require Rust and the frontend's WebAssembly build tools.

Provide these commands:

| Command | Purpose |
| --- | --- |
| `serve` | Start the local dashboard. |
| `status` | Inspect the selected Pi. |
| `plan` | Display proposed changes. |
| `apply` | Apply an approved change plan. |
| `export` | Write a setup recipe. |
| `import` | Create or update desired configuration from a recipe. |

Dashboard actions and CLI commands use the same application layer.
Neither interface owns a separate implementation of remote changes.
The exact command arguments belong to the implementation design.

## Dashboard behavior

Display current values for:

- CPU use and system load.
- Memory use.
- Temperature.
- Disk use.
- Uptime.
- Throttling indicators, where available.
- Tailscale and relevant service status.
- Raspberry Pi Connect status and user lingering.
- Caddy configuration, listeners, DNS, certificates, and upstream reachability when the profile enables Caddy.

Refresh observations while the dashboard is open.
Display observation timestamps.
Distinguish stale data from a current observation.
Distinguish an unavailable metric from a zero value.
Display live operation logs.

[ADR 0009](0009-caddy-private-web-services.md) defines the separate Caddy checks and pending certificate states.
The existing commands also inspect, plan, apply, export, and import Caddy settings.

## Alternatives and consequences

A separate JavaScript frontend introduces another application language.
Leptos keeps the application in Rust but adds a WebAssembly build requirement.

A terminal-only dashboard does not meet the agreed browser workflow.
The CLI still supports direct use from a terminal.

V1 retains operation history, not historical health metrics.
Monitoring alerts and historical charts require a later decision.
[ADR 0010](0010-updates-diagnostics-and-monitoring.md) adds optional local monitoring and alerts after the first preview.
