---
status: accepted
date: 2026-11-28
---

# Manage private web services with Caddy

Users need custom HTTPS names for applications on their home network.
Add optional Caddy management to V1.
Run Caddy on the Pi with Tailscale-only listeners and Cloudflare DNS validation.

## Scope changes

This decision extends the original Tailscale-only scope in [ADR 0001](0001-local-pi-management.md).
It also extends the credential rules in [ADR 0004](0004-access-and-authentication.md).
Caddy needs a certificate credential on the Pi after the controller disconnects.

The controller remains a local executable.
Caddy runs as a separate service on the Pi.
This decision does not expose the Homelab dashboard through Caddy.

## Domains and routes

Caddy is optional per profile.
V1 supports Cloudflare as its DNS provider.
Each profile can configure one service domain.
Examples use `home.example.com`, not a user's real domain.

Request a wildcard certificate for the service domain.
Permit explicit, single-level service names, such as `media.home.example.com`.
V1 does not serve the bare service domain or deeper names.
Return HTTP `404` for unconfigured service names.

Each service route maps one hostname to an HTTP or HTTPS upstream application.
The application can run on the Pi or another reachable home device.
Support normal WebSocket proxying.
Check upstream HTTPS certificates.

V1 does not provide:

- Arbitrary Caddyfile editing.
- Path-based routing.
- Non-HTTP proxying.
- Additional proxy passwords or single sign-on.

Tailscale access rules control network access.
Each upstream application retains its own authentication.
Caddy provides HTTPS and request routing.

## Tailscale dependency

Require an authenticated Tailscale connection before first activation.
Derive listener addresses from observed Tailscale state.
Do not copy an old Pi's listener address into a replacement setup.

Bind web listeners only to the Pi's Tailscale address.
Apply this restriction to HTTP, HTTPS, and any HTTP/3 listener.
Never fall back to listeners on all interfaces.
Keep Caddy's administration endpoint local to the Pi.

Start Caddy after Tailscale at boot.
Retry failed startup when the Tailscale address is not ready.
Report a persistent startup failure.

Caddy access does not require exit-node use.
Direct access to Caddy's Tailscale address does not require subnet routing.
Applications on other home devices must remain reachable from the Pi.

## DNS and certificates

Display the required DNS records.
Guide the user to create DNS-only records at Cloudflare.
Check resolution against the intended Tailscale address.

Homelab does not create or change permanent Cloudflare DNS records in V1.
Caddy manages temporary challenge records for certificate issuance and renewal.
DNS validation does not require public web listeners or router port forwarding.

Guide the user to create a token with these permissions:

- DNS Edit for the selected Cloudflare zone.
- Zone Read for the selected Cloudflare zone.

Accept the token through a masked prompt or an environment variable.
Transfer it through SSH into a root-only credentials file on the Pi.
Supply the token to the Caddy service for unattended renewal.

Exclude the token from TOML, setup recipes, local history, and logs.
Do not print the service environment during startup.
Report whether the credentials file contains a token without displaying its value.

Caddy manages certificate issuance and automatic renewal.
Display certificate validity and expiry independently of service state.

## Installation and adoption

Use the official Debian package for Caddy's service files.
Use a custom Caddy build that contains the Cloudflare DNS module.
Select and record tested versions.
Preserve the custom binary during package updates.
Ordinary `apply` does not implicitly upgrade an existing installation.

Inspect existing Caddy installations before changes.
Offer adoption only when the V1 model can represent the configuration.
Preserve unsupported configurations and explain the conflict.

Use the shared change-plan workflow.
Check proposed configuration for validity before activation.
Retain the previous configuration for recovery.

## Lifecycle and status

Disabling Caddy stops its service and disables startup.
Retain its configuration, certificate credential, and certificate state.
Report the retained state so the user understands what disabling means.
Defer full uninstall and credential removal to a separate cleanup feature.

Report these checks separately:

- Configuration validity.
- Service state.
- Listener addresses.
- DNS resolution.
- Certificate validity and expiry.
- HTTPS reachability from the controller.
- Upstream reachability from the Pi.

Certificate issuance can remain pending while Caddy completes validation.
An active process does not prove that HTTPS works.
A failed upstream check identifies the affected service route.
That failure must not prevent unrelated routes from working.

## Setup reproduction

Include Caddy settings and service routes in setup recipes.
Exclude certificate credentials, certificate private keys, and certificate state.
Require review of the service domain and upstream addresses during import.

A replacement Pi requires a certificate credential and fresh certificate issuance.
Check permanent DNS records against the replacement Pi's Tailscale address.

## Alternatives and consequences

Tailscale Serve provides HTTPS names under a Tailscale domain.
Caddy supports the user's own service domain and explicit upstream applications.

Cloudflare-first support limits the initial credential and certificate workflows.
Additional DNS providers require later support.

Tailscale-only listeners avoid a public application endpoint.
The controller must connect to Tailscale to access those services.

The DNS token persists on the Pi because certificate renewal must continue without Homelab.
Users must supply credentials again after reproducing a setup from a recipe.
