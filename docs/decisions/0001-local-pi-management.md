---
status: accepted
date: 2026-11-28
---

# Run Homelab on the user's computer

The user needs a reproducible Pi setup and a local dashboard.
Run Homelab as a local executable because this model avoids a hosted management service.

## Decision

The controller connects to the selected Pi through SSH.
The connection can use the local network or an existing Tailscale connection.

The executable serves its dashboard on the controller's loopback interface.
The browser communicates with the executable.
The executable performs remote operations.

The user must first prepare the Pi:

- Install the OS.
- Configure network access.
- Enable SSH.
- Provide an account that can authenticate through SSH.

V1 supports named profiles.
The dashboard selects one Pi at a time.
V1 does not provide fleet-wide operations.

V1 configures Tailscale and its prerequisites.
It also reports system health and exports setup recipes.
Other system settings remain outside the configuration scope.

## Alternatives and consequences

A hosted service requires separate network access to the Pi.
It also requires deployment, authentication, and persistent storage.
The local model removes those hosting requirements.

Remote management requires the controller to reach the Pi.
A remote controller can use its own Tailscale connection.
Fresh-device recovery can use a local network connection before Tailscale authentication.

The application does not install a permanent management agent or background service.
Required services, such as Tailscale, still run on the Pi.
