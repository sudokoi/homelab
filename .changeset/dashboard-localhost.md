---
"homelab": patch
---

`homelab serve` now opens `http://homelab.localhost:8080` and chooses a free port if 8080 is busy. If your browser cannot resolve `homelab.localhost`, run `homelab serve --use-ip` to open the dashboard at `127.0.0.1` instead.
