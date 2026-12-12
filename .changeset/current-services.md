---
"homelab": patch
---

`homelab upgrade` with a Pi profile now exits successfully when all selected services are current or newer than stable, even with `--apply`. The CLI and dashboard still check for configuration drift before upgrading a service.
