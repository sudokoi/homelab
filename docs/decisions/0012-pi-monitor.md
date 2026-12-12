---
status: accepted
date: 2026-12-12
---

# Run an optional read-only monitor on the Pi

[ADR 0001](0001-local-pi-management.md) keeps management on the controller.
[ADR 0010](0010-updates-diagnostics-and-monitoring.md) keeps the controller
collector tied to `homelab serve`. This avoids a required agent and leaves
the Pi unchanged when the user only inspects it.

Users also need readings when the controller is off. Permit a separate,
optional systemd service on the Pi. It reads local metrics. It cannot apply
plans or receive SSH credentials. Keep the controller collector independent.

Build two Svelte entry points with shared components. Embed each in its own
Rust executable. Bind the monitor to `127.0.0.1:9100`. Use an explicit
[Caddy route](0009-caddy-private-web-services.md) on the existing Tailscale
listener. Reuse the Pi hostname when it is covered by the wildcard certificate.
Never replace an unrelated route. SSH stays on its configured port.

Limit history to 30 days. Aggregate in memory and batch SQLite writes.
Keep min, max and average. Use a dedicated journal namespace for monitor
logs. Do not change global journal retention or copy system logs into SQLite.
Do not expose process arguments, environments or arbitrary journal queries.
