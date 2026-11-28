---
status: accepted
date: 2026-11-28
---

# Authenticate local sessions and check SSH hosts

Homelab can change privileged settings on a Pi.
Use an authenticated local dashboard and SSH connections with host verification.
Keep SSH private keys and prompted passwords on the controller.
The original scope kept supplied credentials on the controller because each management operation ran there.
[ADR 0009](0009-caddy-private-web-services.md) adds a remote credential exception for automatic certificate renewal.

## Local dashboard

Bind the dashboard to `127.0.0.1`.
Do not expose a public listening address in V1.

Open the browser with a short-lived, single-use launch token.
Exchange that token for an authenticated session.
Check session authentication and request origins for actions that change state.

V1 does not require a permanent application account.
Loopback access does not replace session authentication.

## SSH authentication

Support existing SSH private keys, SSH agents, and password authentication.
Prompt for a password when necessary.
Keep prompted SSH and sudo passwords in memory only for the operation.
Redact credentials from logs.

Installing a new SSH key requires an explicit action during onboarding.
Do not silently create permanent access to a Pi.

## Host verification

Use existing OpenSSH `known_hosts` entries where available.
For an unknown host, display its fingerprint and request explicit trust.

Stop when a known host presents a different key.
Provide an explicit replacement-device flow for deliberate key changes after reflashing.
Do not silently accept a changed key.

## Elevated privileges

Use the target account's existing sudo access.
Prompt for a sudo password when necessary.
Do not install a privileged helper.
Do not change sudo policy.

Perform read-only checks without elevation where possible.
Report a check that requires unavailable privileges.

## Consequences

The browser does not connect to the Pi through SSH.
The executable owns the SSH connection and credentials.

Password-based operations can require new prompts.
V1 favors explicit interactive access over unattended execution.

## Certificate credential exception

Caddy requires its DNS provider token while the controller is absent.
Transfer that token through SSH into a root-only credentials file on the Pi.
Supply the token to the Caddy service for certificate issuance and renewal.

Do not store the token in TOML, setup recipes, local history, or logs.
Report whether the token exists without returning its value.
This exception does not change SSH or sudo password handling.
