---
status: accepted
date: 2026-11-28
---

# Release portable executables and check recovery

Homelab is an open-source application for users with different Pi configurations.
Use the MIT license and publish platform-specific executables.
Check both repeatable changes and recovery before a release.

## Supported platforms

Release controller executables for:

- macOS on ARM64.
- macOS on x86-64.
- Linux on ARM64.
- Linux on x86-64.

V1 provisions Raspberry Pi devices with 64-bit Raspberry Pi OS Lite based on Debian 13.
Report incompatible systems and stop provisioning on unsupported systems.
Determine minimum controller OS versions during release verification.

Keep the core application portable.
Windows support requires later platform testing and release work.

## Distribution

Publish archives through GitHub Releases.
Each archive contains:

- The platform executable.
- The MIT license.
- An example configuration with placeholders.

Publish checksums with each release.
Document manual installation and source builds.
Defer package-manager integration and application self-updates.
[ADR 0013](0013-controller-upgrades.md) adds explicit controller upgrades.

## Verification

Automate checks for:

- Configuration parsing and precedence.
- Change-plan generation.
- Repeatable application.
- Failure recovery.
- Recipe export and import.
- Caddy configuration generation, adoption, and validation.
- Exclusion of certificate credentials from logs and recipes.
- Tailscale-only listener configuration.
- Pending certificates and individual upstream failures.
- Caddy disable and re-enable behavior.

Test SSH and package operations in disposable Linux environments.
Check hardware-specific behavior on a real Pi.
A disposable Linux environment does not replace Pi hardware verification.

Use an existing working Pi initially for read-only inspection and no-change adoption.
Fresh provisioning tests require a spare microSD or a separately prepared Pi.
Obtain explicit permission before tests change a real device.

[ADR 0009](0009-caddy-private-web-services.md) adds Caddy verification to release acceptance.
Check HTTPS through Tailscale and rejected connections to the Pi's LAN address.
Check startup recovery when Tailscale becomes ready after Caddy's first attempt.
Check configuration recovery after a failed activation.
Exercise certificate workflows with test credentials and an ACME staging service where available.

## Alternatives and consequences

Rust supports these controller architectures, but portable source code does not prove platform compatibility.
Each release target requires verification.

Permissive licensing lets users change and redistribute the application, including commercially, subject to the MIT license.
It does not require distributed modifications to remain open-source.
