---
status: accepted
date: 2026-11-28
---

# Export setup recipes instead of device backups

The primary recovery goal is to reproduce a setup on another Pi.
Export desired settings as a versioned setup recipe.
This supports replacement devices without copying the original device's identity.

## Recipe contents

Include the desired settings that Homelab manages.
[ADR 0009](0009-caddy-private-web-services.md) adds Caddy settings and service routes to recipe contents.
Exclude:

- Passwords.
- SSH private keys.
- Tailscale identity and credentials.
- DNS provider tokens.
- Certificate private keys and certificate state.
- Full-system images.
- Unrelated application data.

Label the feature "Export setup."
Do not describe the recipe as a complete backup.

Recipes contain no credentials, but they can describe private network settings.
Users decide whether to publish those details in their own repositories.
The project's examples contain no personal device details.

## Import behavior

Import creates or updates desired configuration.
Import does not directly apply changes to a Pi.

Request the target host and user.
Require review of network-dependent settings.
For Caddy, also review the service domain, upstream addresses, and permanent DNS records.
Use the normal inspection and change-plan workflow before applying imported settings.

A replacement Pi authenticates as a new Tailscale device.
The user completes authentication and the necessary route approvals.
When the profile enables Caddy, the user supplies a certificate credential.
Caddy requests fresh certificates for the replacement setup.

## Alternatives and consequences

A disk image copies the OS and device state together.
It does not provide the same portability or explicit review of desired settings.

An identity-preserving archive can restore an original Tailscale device.
It requires separate handling for secrets and duplicate identities.
Defer that archive feature beyond V1.

Any future identity-preserving restore must replace the original instance.
It must not create another active device with the same identity.

A setup recipe reduces configuration work after reflashing.
It does not remove initial OS preparation or account authentication.
