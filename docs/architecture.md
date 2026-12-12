# Architecture

Homelab runs on the user's computer.
This computer is the **controller**.
The controller connects to one selected Pi through SSH over a LAN or Tailscale.
Homelab does not require a hosted management service.

## Components

```text
Browser dashboard (Svelte / TypeScript)
    │ authenticated loopback HTTP
Local server (Axum) ─┐
                    ├─ Shared application logic ── SSH ── Raspberry Pi
CLI (Clap) ─────────┘           │
                         TOML + SQLite
```

| Crate | Responsibility |
| --- | --- |
| `homelab-model` | Configuration, recipes, inspection results, and API types. |
| `homelab-core` | SSH, inspection, adoption, plans, provisioning, verification, and history. |
| `homelab` | CLI commands, credential prompts, local HTTP endpoints, and bundled assets. |
| `homelab-monitor` | Optional read-only Pi service with local sampling and bounded history. |

`dashboard/` contains both Svelte entry points. Vite builds their static assets
in `dist/controller/` and `dist/monitor/`. Each executable embeds only its own bundle.

Both interfaces use the same application logic.
Tokio runs asynchronous operations.
The `russh` library handles SSH connections.
The executable contains the browser assets.
Installed executables do not need a separate frontend or Rust toolchain.

## Live observations

The dashboard subscribes to `/api/events` after authentication.
Each server-sent event tells the browser to read current state. It contains
no profile data, credentials, or logs. The stream ends at session expiry
or controller shutdown. Periodic reads reconcile CLI changes and missed events.
The controller serializes automatic `/api/observe` requests. A tab can reuse
an observation less than 15 seconds old for the same effective profile.
Explicit `/api/inspect` requests bypass reuse. A review keeps its own snapshot.

## Configuration and state

TOML stores named profiles and desired settings.
Environment variables override selected values for the current process.
The dashboard marks these fields as read-only.
It does not automatically save override values.

SQLite stores redacted operation records for 30 days.
An additional SQLite store retains health samples and alert transitions for 30 days.
The server's optional collector uses saved SSH access and pauses during operations.
Monitoring preferences belong to the controller profile, not the portable recipe.
Homelab uses XDG paths on macOS and Linux.
See [configuration](usage.md#configuration) and the [storage decision](decisions/0003-configuration-and-local-state.md).

A setup recipe contains portable desired settings.
It excludes connection details, credentials, device identity, and certificate state.
See the [project terms](../CONTEXT.md) for these definitions.

## Changes and recovery

Inspection produces an observation of the Pi.
Adoption saves compatible observed settings into a local profile.
Planning compares desired settings with observed state.
Apply requires approval and rechecks the profile and remote state.

Controller locks and Pi-side locks prevent overlapping operations.
Each operation runs bounded steps and records their results.
An SSH disconnect leaves the result uncertain until another inspection.
Configuration recovery copies support restoration where possible.
Package and network changes do not have a complete rollback.
Upgrade plans freeze exact service versions before review.
They use the same expiry, fingerprint, locking, stop, and verification rules.
Release checks and diagnostic suggestions do not change the Pi.

## Access boundaries

The dashboard server binds to `127.0.0.1`.
A short-lived, single-use launch token creates an authenticated browser session.
The server checks request hosts, origins, and session authentication.
SSH host verification occurs before authentication.

Inspection uses the SSH user's existing permissions.
Provisioning uses sudo.
Credentials travel over SSH stdin, not command arguments.
Logs exclude remote stdout and stderr because these streams can contain credentials.

Caddy runs on the Pi and listens on its observed Tailscale address.
Cloudflare DNS validation permits wildcard certificate issuance without public listeners.
A root-owned credential file on the Pi supports certificate renewal.
Homelab does not create permanent DNS records or manage application data.

## Decisions

Read the [architecture decisions](decisions/README.md) for the accepted scope and its reasons.
The [verification record](verification.md) distinguishes implemented behavior from completed acceptance checks.
