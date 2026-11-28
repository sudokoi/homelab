---
status: accepted
date: 2026-11-28
---

# Manage Tailscale and observe Raspberry Pi Connect

V1 must reproduce a Pi's Tailscale configuration.
Manage Tailscale and its required system settings.
Report Raspberry Pi Connect status as a separate access option.
[ADR 0009](0009-caddy-private-web-services.md) adds optional Caddy management without expanding Raspberry Pi Connect management.

## Tailscale installation

Install the current stable Tailscale package from its official repository when Tailscale is absent.
Configure the service to start at boot.
Configure persistent IP forwarding when routing requires it.

Ordinary `apply` does not implicitly upgrade an existing Tailscale installation.
Preserve existing automatic-update settings.
Explicit upgrade management requires a later feature.
[ADR 0010](0010-updates-diagnostics-and-monitoring.md) adds separate reviewed upgrade plans after the first preview.

## Routing

Expose subnet routing and exit-node advertising as independent settings.
Default both settings to off in new profiles.
Preserve observed settings during adoption.

Suggest directly connected IPv4 subnets.
Require the user to select advertised subnets.
Do not hard-code a user's network range.

Changing exit-node advertising changes what the Pi offers.
It does not select the Pi as the controller's exit node.
Users select an exit node in their own Tailscale clients.

## Authentication and approval

Display the Tailscale authentication URL when authentication is necessary.
Detect completion of authentication.

Guide the user to the Tailscale admin console for:

- Approval of subnet routes.
- Approval of exit-node use.
- Disabling device key expiry when appropriate for an unattended server.

Check the resulting state and report pending actions.
Do not require Tailscale admin API credentials.
Reported route approval does not prove remote connectivity.
End-to-end verification also requires a client connection test.

## Raspberry Pi Connect

Detect an existing Raspberry Pi Connect installation.
Report its available status and the target user's lingering setting.
Include these observations in the system inventory.
Provide a link to the Connect portal.

User lingering permits user services to run without an active login session.
Connect can require lingering for access after reboot on a headless Pi.
Tailscale runs as a system service and does not depend on user lingering.

V1 does not install Connect, link its account, or change its settings.
The SSH connection remains the application's management connection.

## Alternatives and consequences

Automating admin-console changes requires additional account credentials and access rules.
Guided approval keeps those credentials outside Homelab.

The original Tailscale scope excluded Connect management to limit the initial configuration work.
The Caddy extension retains that boundary for Connect.
Connect status still helps users identify another route for manual recovery.
