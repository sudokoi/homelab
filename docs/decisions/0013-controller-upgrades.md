---
status: accepted
date: 2026-12-12
---

# Upgrade the controller on explicit CLI request

[ADR 0008](0008-release-and-verification.md) deferred self-updates.
[ADR 0010](0010-updates-diagnostics-and-monitoring.md) kept release checks
read-only. Users need a shorter way to upgrade without copying an installer command.

Use `homelab upgrade` without a profile to upgrade the controller.
Accept `homelab update` as an alias. Require a profile for service options.
Keep `homelab updates` and dashboard release checks read-only.

Use the stable channel and skip equal or older versions. Bundle the existing
installer to share its platform checks, checksum verification and version test.
Stage in the executable directory and rename only after validation.
Do not restart running dashboards or change the Pi.
