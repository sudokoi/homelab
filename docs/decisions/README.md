# Architecture decisions

These records describe the accepted V1 plan for Homelab.
Acceptance records agreement on the design.
It does not indicate that an implementation exists.

The records use short sentences and explicit terms inspired by ASD-STE100.
They do not claim full compliance with the standard.
See the [glossary](../../CONTEXT.md) for project terms.

## Accepted decisions

| ADR | Decision |
| --- | --- |
| [0001](0001-local-pi-management.md) | Run a local application for Raspberry Pi management. |
| [0002](0002-rust-application-and-interfaces.md) | Share one Rust application layer between the dashboard and CLI. |
| [0003](0003-configuration-and-local-state.md) | Separate editable configuration, environment overrides, and operation history. |
| [0004](0004-access-and-authentication.md) | Check SSH host identity and authenticate local dashboard sessions. |
| [0005](0005-inspect-plan-and-apply.md) | Inspect and adopt settings before explicit changes. |
| [0006](0006-tailscale-and-connect-boundaries.md) | Manage Tailscale and report Raspberry Pi Connect status. |
| [0007](0007-portable-setup-recipes.md) | Export setup recipes instead of device backups. |
| [0008](0008-release-and-verification.md) | Release portable executables under MIT and check recovery behavior. |
| [0009](0009-caddy-private-web-services.md) | Manage optional Caddy services with private listeners and Cloudflare certificates. |
| [0010](0010-updates-diagnostics-and-monitoring.md) | Extend adoption, reviewed upgrades, diagnostics, and local health monitoring. |
| [0011](0011-svelte-dashboard.md) | Migrate the embedded dashboard to Svelte and TypeScript. |
| [0012](0012-pi-monitor.md) | Support a separate read-only monitor on the Pi. |
| [0013](0013-controller-upgrades.md) | Upgrade the controller on explicit CLI request. |

## Delivery sequence

### 1. Establish the application foundation

- Implement profiles and configuration precedence.
- Resolve XDG paths and their fallback paths.
- Implement SSH authentication and host verification.
- Inspect Pi hardware and OS compatibility.

**Completion condition:** The application connects to a supported Pi and reports compatibility without changing the Pi.

### 2. Implement inspection and adoption

- Implement `status` and the local dashboard.
- Display current health and service status.
- Report Raspberry Pi Connect status and user lingering.
- Let the user adopt existing settings.
- Inspect Caddy installations and identify configurations that the V1 model can represent.

**Completion condition:** The user can adopt existing Tailscale settings and compatible Caddy settings without changing remote settings.

### 3. Implement changes

- Implement `plan` and `apply`.
- Install Tailscale when absent.
- Configure forwarding, service startup, and route advertising.
- Guide Tailscale authentication and route approval.
- Record operation progress and support recovery after interruption.

**Completion condition:** Applying the same desired configuration twice produces no unnecessary changes on the second attempt.

### 4. Implement private web services

- Install the selected Caddy build and Cloudflare DNS module.
- Configure the service domain and explicit service routes.
- Guide DNS record creation and credential setup.
- Restrict listeners to the observed Tailscale address.
- Check configuration validity before activation.
- Configure service startup and certificate renewal.
- Report DNS, certificate, listener, and upstream checks separately.
- Support disabling Caddy while retaining its state.

**Completion condition:** Configured service names work through Tailscale with valid HTTPS.
The Pi's LAN address does not accept connections to Caddy's web ports.
An unavailable upstream does not prevent other routes from working.

### 5. Implement setup reproduction

- Implement recipe `export` and `import`.
- Review connection details and network settings during import.
- Guide authentication for the replacement device.
- Review Caddy domains, upstream addresses, and DNS records when the recipe enables Caddy.
- Request a certificate credential separately from the recipe.

**Completion condition:** A user can reproduce the desired setup on a freshly flashed, SSH-reachable Pi.
The replacement uses its own Tailscale identity.
It requests fresh certificates when the profile enables Caddy.

### 6. Prepare the release

- Complete automated checks and real-Pi verification.
- Document installation, authentication, recovery, and known limits.
- Produce platform archives and checksums.

**Completion condition:** Each supported release target passes its executable checks.
The release documentation states its system requirements.

## End-to-end acceptance

1. Start with a supported Pi that accepts SSH connections.
2. Import a setup recipe.
3. Review the target details and network settings.
4. Review the change plan.
5. Apply the change plan.
6. Complete Tailscale authentication.
7. Approve the required routes in the Tailscale admin console.
8. Check the reported settings and service state.
9. Test subnet access from another network.
10. Test internet access through the exit node when the recipe enables that feature.
11. Reapply the desired configuration.
12. Check that the second operation requires no unnecessary changes.

For a recipe with Caddy enabled:

1. Review the service domain and service routes.
2. Create the required DNS-only records.
3. Supply the certificate credential.
4. Review and apply the Caddy change plan.
5. Wait for certificate issuance or inspect a reported failure.
6. Check each configured HTTPS route from a controller connected to Tailscale.
7. Check that an unconfigured service name returns HTTP `404`.
8. Check that the Pi's LAN address rejects connections to Caddy's web ports.
9. Check that service startup recovers when Tailscale becomes available.
10. Check that an unavailable upstream affects only its service route.
11. Reapply the desired configuration.
12. Check that the second operation requires no unnecessary changes.
13. Disable Caddy.
14. Check that its service stops and will not start automatically.
15. Check that configuration, credentials, and certificate state remain available for re-enabling.

## Deferred work

- Windows releases.
- Hosted deployments.
- Jellyfin configuration.
- Full-system backups and disk images.
- Identity-preserving recovery archives.
- Raspberry Pi Connect installation and configuration.
- Fleet-wide operations.
- Automatic replacement of the running controller.
- Unattended provisioning.
- Package-manager distribution.
- DNS providers other than Cloudflare.
- Automatic changes to permanent DNS records.
- Public or direct LAN listeners for Caddy.
- Multiple service domains per profile, bare service domains, and deeper service names.
- Arbitrary Caddyfile editing, path-based routing, and non-HTTP proxying.
- Additional proxy authentication.
- Full Caddy uninstall and credential cleanup.

## Record changes

Add a new ADR when an accepted architectural decision changes.
Link the replacement ADR from the previous record.
Keep the reason for the previous decision.
