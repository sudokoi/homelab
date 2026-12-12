---
status: accepted
date: 2026-11-28
---

# Extend the local controller with updates and health monitoring

The first preview supports inspection and reviewed configuration changes.
Users also need broader adoption, explicit upgrades, troubleshooting, and health history.
Keep these features in the existing local controller.

## Caddy routes

Add typed static responses beside HTTP and HTTPS proxy routes.
Accept equivalent ordering, named host matcher blocks, comments, and explicit HTTPS site labels.
Follow Caddy's line-break and string-escape rules.
Continue to reject directives that the model cannot preserve.
Do not evaluate imports or environment substitutions during adoption.
Preserve the configured unmatched-host response.

## Updates

Check published Homelab releases and offer an installation command for a selected version.
Do not replace the running controller automatically.
[ADR 0013](0013-controller-upgrades.md) permits upgrades requested from the CLI.
Offer separate, reviewed upgrade plans for Tailscale and Caddy.
Resolve exact versions before review and retain normal expiry, fingerprint, and lock checks.
Ordinary configuration apply must not upgrade packages implicitly.
Keep the Cloudflare module and build tool versions pinned for Caddy upgrades.
Validate a new Caddy binary and retain the previous binary for activation recovery.
Package upgrades can leave partial changes and require fresh inspection after failure.

## Diagnostics and monitoring

Return explicit troubleshooting actions with observed health problems.
Actions describe checks or recovery steps. Diagnostics do not execute them.

Monitoring is optional per profile and runs only while `homelab serve` runs.
Use saved SSH keys or the SSH agent. Do not retain prompted credentials.
Pause collection during controller operations.
Keep samples and alert transitions in local SQLite storage for 30 days.
Partition history by target so a changed connection does not inherit another Pi's health.

The user selected dashboard alerts and optional browser notifications.
Request browser notification permission only after the user selects that control.
Do not send external webhooks or install a background OS service.
See [ADR 0012](0012-pi-monitor.md) for the separate, opt-in Pi service.
The controller can continue collecting while the browser is closed.
Browser notification delivery requires an open dashboard.

## Earlier boundaries

ADR 0002 deferred historical metrics and notifications to keep the first preview small.
ADR 0006 deferred explicit upgrade management to preserve existing installations.
ADR 0009 limited routes to proxies to keep adoption conservative.
This decision extends those boundaries without removing review, identity protection, or private listeners.
