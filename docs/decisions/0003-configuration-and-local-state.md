---
status: accepted
date: 2026-11-28
---

# Separate configuration from local state

Users need editable settings and temporary environment overrides.
Use TOML for durable configuration and SQLite for operation history.
This separation keeps operational records out of the desired configuration.

## Configuration

TOML is the source of truth for saved profiles and desired settings.
The dashboard edits the same configuration that the CLI reads.

Environment variables override saved values for the current process.
The dashboard marks each overridden field.
The dashboard treats those fields as read-only.
It does not copy environment overrides into saved configuration automatically.

Keep credentials outside TOML.
Public examples use placeholders instead of personal device details.

Caddy service domains and service routes belong in profile configuration.
[ADR 0009](0009-caddy-private-web-services.md) defines storage for the certificate credential on the Pi.

## Storage locations

Use XDG locations on both macOS and Linux.
Use the fallback when the corresponding environment variable is absent or empty.

| Purpose | XDG location | Fallback |
| --- | --- | --- |
| Configuration | `$XDG_CONFIG_HOME/homelab` | `~/.config/homelab` |
| Operation state | `$XDG_STATE_HOME/homelab` | `~/.local/state/homelab` |
| Cache | `$XDG_CACHE_HOME/homelab` | `~/.cache/homelab` |

Follow the XDG requirements for valid directory paths.
Use `$XDG_RUNTIME_DIR` for applicable runtime files when it is available.
Otherwise, use a private temporary directory.
Do not treat cache or temporary files as durable state.

## Operation history

Store redacted operation records in SQLite.
Keep records for 30 days.
Provide an explicit action to clear history.

Do not store passwords, private keys, Tailscale credentials, or DNS provider tokens in operation history.
Record completed, failed, and pending steps so the user can understand an interrupted operation.

## Alternatives and consequences

Environment variables alone cannot provide a convenient editable configuration.
Database-only configuration makes manual review and version control less convenient.

XDG paths give macOS and Linux the same documented layout.
Windows path conventions require a later platform decision.
