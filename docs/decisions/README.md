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

**Completion condition:** The user can adopt an existing Tailscale setup without changing its remote settings.

### 3. Implement changes

- Implement `plan` and `apply`.
- Install Tailscale when absent.
- Configure forwarding, service startup, and route advertising.
- Guide Tailscale authentication and route approval.
- Record operation progress and support recovery after interruption.

**Completion condition:** Applying the same desired configuration twice produces no unnecessary changes on the second attempt.

### 4. Implement setup reproduction

- Implement recipe `export` and `import`.
- Review connection details and network settings during import.
- Guide authentication for the replacement device.

**Completion condition:** A user can reproduce the desired setup on a freshly flashed, SSH-reachable Pi.
The replacement uses its own Tailscale identity.

### 5. Prepare the release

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

## Deferred work

- Windows releases.
- Hosted deployments.
- Jellyfin configuration.
- Full-system backups and disk images.
- Identity-preserving recovery archives.
- Raspberry Pi Connect installation and configuration.
- Historical metrics and notifications.
- Fleet-wide operations.
- Package upgrade management and application self-updates.
- Unattended provisioning.
- Package-manager distribution.

## Record changes

Add a new ADR when an accepted architectural decision changes.
Link the replacement ADR from the previous record.
Keep the reason for the previous decision.
