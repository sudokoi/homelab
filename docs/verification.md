# Verification record

## 0.2.0 preview publication — 2026-11-28

- Published [v0.2.0](https://github.com/sudokoi/homelab/releases/tag/v0.2.0)
  with macOS and Linux ARM64/x86-64 archives and `SHA256SUMS`.
- Release run [46160557441](https://github.com/sudokoi/homelab/actions/runs/46160557441)
  passed dashboard compilation, all four native test/build/smoke checks, and Debian provisioning.
- Downloaded all four published archives and verified their SHA-256 checksums.
  An isolated macOS ARM64 installation reported `homelab 0.2.0`.
- The automatic channel refresh did not start after publication. Manual run
  [46161184571](https://github.com/sudokoi/homelab/actions/runs/46161184571)
  passed channel-selection tests and published `preview=0.2.0`, `stable=unavailable`.
  The live installer then selected `0.2.0` through the preview channel and passed
  an isolated installation/version check.
- Upgrade checks cover disk space, required tools, package locks, and the observed SSH address.
  The Debian suite verified root-owned locks from an unprivileged probe.
  Successful empty lock listings are idle; failed probes remain unknown.
- Real-systemd run [46158187050](https://github.com/sudokoi/homelab/actions/runs/46158187050)
  passed the disposable service and recovery suite with the Caddy build-cache changes.
- Installer tests passed on macOS and Linux in run
  [46157551721](https://github.com/sudokoi/homelab/actions/runs/46157551721).
- Read-only Pi preflight found sufficient space and an actual Tailscale SSH destination.
  Boot ID, service PIDs/start times, and Caddyfile checksum matched the saved baseline.

Fresh-Pi installation, reboot recovery, external-network routing, production certificate
renewal, and actual OS notification delivery remain unverified. This release is a preview.

## Maintenance features — 2026-11-28

Version `0.2.0` implements ADR 0010.

- Core tests cover static and proxy route round-trips, Caddy string semantics,
  unsupported directives, exact upgrade versions, semantic release ordering, and failed version verification.
- Health tests cover thresholds, unknown metrics, certificate expiry, alert deduplication,
  resolution, recurrence, retention, stale-sample rejection, and target partitioning.
- Server tests cover monitoring opt-in, interval scheduling, operation locks, shutdown,
  and authentication on the new endpoints.
- Connected-browser checks exercised release metadata, blocked upgrade plans, static-route
  editing, monitoring settings, health charts, diagnosis, and alert resolution.
  A temporary low temperature threshold generated an alert without changing the Pi.
  A browser notification test double received one notification and no duplicate on refresh.
  Actual OS notification delivery requires browser permission and was not asserted.
- Read-only checks adopted the working Pi's static response into a disposable local profile.
  Diagnostics verified that response and reported no health alerts at the default thresholds.
  Caddy's actual adapter confirmed literal newline, backslash, and quote semantics.
  Before/after checks found unchanged boot ID, service PIDs, start timestamps, and Caddyfile hash.
  Custom systemd drop-ins still block activation and upgrades on that Pi.

Disposable Linux suites include upgrade and static-response cases.
The real-systemd suite passed in run
[46154108486](https://github.com/sudokoi/homelab/actions/runs/46154108486).
It exercised real binary replacement, failed-start rollback, static text, and the existing interruption scenarios.
Four-platform CI passed in run
[46154108543](https://github.com/sudokoi/homelab/actions/runs/46154108543).
All macOS and Linux ARM64/x86-64 targets passed tests, Clippy, release builds, and archive smoke checks.
The Debian package suite also passed exact Tailscale selection through isolated signed APT metadata.

## V1 requirements review — 2026-11-28

The review compared the implementation with accepted ADRs 0001–0009.
The implementation and automated evidence cover the areas below.
End-to-end hardware acceptance remains incomplete.

| Requirement | Implementation and evidence |
| --- | --- |
| Local Pi controller and shared CLI/dashboard | `crates/app`, `crates/core`; native archive and bundled-dashboard smoke checks. |
| Saved profiles, XDG paths, and environment precedence | `core/config.rs`, `ui/setup.rs`; revision, override, and baseline tests; browser profile editing. |
| Loopback sessions and SSH authentication | `app/web.rs`, `core/ssh`; token, origin, host-key, password, key, and passphrase tests. |
| Inspect, adopt, review, apply, and recover | `core/controller.rs`, `plan.rs`, `provision.rs`, `history.rs`; drift rejection, no-change reapply, interruption, and stop tests. |
| Tailscale routing and Connect observation | `core/inspect`, Tailscale provisioning scripts; read-only Pi inspection and disposable SSH tests. External routing acceptance is pending. |
| Credential-free setup reproduction | `core/recipe.rs`, `ui/setup.rs`; import isolation and credential rejection tests; browser recipe download/upload. Fresh-Pi reproduction is pending. |
| Private Caddy services | `core/caddy.rs`, provisioning scripts, `verify.rs`; Debian installation/validation and rollback tests; existing-Pi read-only listener checks. Boot and certificate lifecycle acceptance is pending. |
| Four-platform distribution | `.github/workflows`; CI run [46144479172](https://github.com/sudokoi/homelab/actions/runs/46144479172) passed all four native targets, web, and Debian provisioning jobs. |

The review found and corrected two behavior gaps:

- Disabling an already stopped Tailscale daemon failed because `tailscale down`
  required that daemon. The step now stops and disables the systemd service
  without changing saved Tailscale preferences.
- Caddy verification required a running service even when the profile disabled it.
  It now checks the requested service and boot state. Disabled routes are not probed.

Regression tests execute the Tailscale step in a disposable shell and exercise
Caddy verification through the in-process SSH server.
Version `0.1.0` remains unchanged. Preview publication was subsequently approved,
conditional on passing CI and the disposable real-systemd suite.

## Local checks

- Rust tests cover configuration, recipes, SSH authentication, host verification,
  adoption, drift rejection, plan generation, operation history, and failure states.
- In-process SSH tests exercise first apply and no-change second apply.
- Dashboard boundary tests cover sessions, token expiry and replay, origins, hosts,
  request size, and authentication on mutation routes.
- Caddy tests cover generated private configurations, conservative adoption,
  token exclusion, deferred activation, and disable planning.
- Profile-editor and recipe API tests cover new-profile protection, revision checks,
  baseline isolation, and credential rejection.
- Stop tests cover finishing the current step, skipping remaining steps, stopping
  during the last step, and starting a newly reviewed operation afterward.
- Dashboard API tests reject stop requests for a previous operation.

## Dashboard setup workflows

Connected-browser checks use disposable local profiles with non-resolving test hosts.
They cover guided profile creation, Caddy routes, invalidating reviews after input
changes, recipe download and upload, local import, and concurrent-edit rejection.
The stop control and timestamped log rendering are also checked with a simulated
frontend operation. Actual stop semantics are tested through the in-process SSH server.

## Existing Pi

The existing ARM64 Pi runs Raspberry Pi OS Lite based on Debian 13.
Read-only inspection and local adoption have been exercised from macOS.
The browser completed a no-change apply against a temporary local profile.
It also exercised local configuration saving and persistent operation history.
The service verifier observed private web listeners and refused LAN web connections.
The existing unsupported static-response Caddy route was preserved.
No provisioning changes were tested on that Pi.

### Read-only acceptance checks — 2026-11-28

The current executable was tested against the existing Pi using a disposable
controller profile and the dedicated SSH key. No remote apply was run.

- Compatibility and health inspection passed with no missing-metric warnings
  or reported throttling.
- Tailscale and Caddy were active with boot startup enabled.
- IPv4, IPv6, and persistent forwarding were enabled. Tailscale reported the
  advertised subnet as approved. This does not prove external route reachability.
- Tailscale-only adoption into the disposable profile produced a plan with no
  steps and no blockers.
- Export and import retained the adopted network settings. The recipe excluded
  SSH connection details and the baseline. Import used a non-resolving replacement
  hostname and did not connect to a replacement device.
- Caddy adoption rejected the unsupported static-response configuration without
  changing the disposable profile.
- Runtime verification passed the private-listener and LAN-port-refusal checks.
  Configuration representation remained unavailable, as expected for this Caddyfile.
- Separate controller requests confirmed DNS resolution to the Tailscale address,
  trusted wildcard TLS, HTTP-to-HTTPS redirection, and HTTP `404` for an unconfigured
  service name. The observed certificate expires on 2027-02-26.
- Before/after comparisons found unchanged Tailscale and Caddy process IDs,
  service start timestamps, boot ID, and Caddyfile checksum.

## Disposable Linux

CI installs the actual pinned Caddy build in Debian 13.
It validates Caddyfiles and tests credential-file permissions and recovery copies.
The container models systemd success and failure outcomes.
It does not claim to reproduce kernel networking or real boot ordering.

CI run [46145588106](https://github.com/sudokoi/homelab/actions/runs/46145588106)
passed the Docker provisioning suite and all four native targets after the V1
review fixes. The Docker suite covers actual package installation, Caddy validation,
credential permissions, invalid-configuration rejection, and file restoration
after simulated service activation failure.

The separate [real-systemd suite](../tests/systemd/README.md) runs the production
Caddy unit and activation scripts in a network-isolated Debian container.
It exercises local-CA TLS, route isolation, disable/re-enable with retained state,
delayed-address startup, actual service-start failure, and SIGTERM/SIGKILL recovery.
Its first run exposed a recovery-copy bug: a previous unit backup could be a mask
symlink, causing later copies to follow that symlink instead of replacing it.
Activation now replaces the backup destination before copying.
Run [46147475715](https://github.com/sudokoi/homelab/actions/runs/46147475715)
passed all six real-systemd scenarios after that fix, including both interruption cases.

The suite uses a fixture Tailscale unit, a dummy interface, and a local certificate
authority. It does not establish Raspberry Pi boot behavior, external subnet or
exit-node connectivity, or production certificate issuance and renewal.

## Native executables

CI builds and smoke-tests each archive on its native GitHub runner.
The smoke test launches the bundled dashboard outside the source directory,
loads its JavaScript and stylesheet, and exchanges a launch token for a session.
Release publication requires all three platform archives.

## Outstanding hardware evidence

Fresh test hardware is not available.
These acceptance checks remain blocked:

- Provisioning a freshly flashed Pi from a setup recipe.
- Sign-in with a new Tailscale device identity and remote route approval.
- End-to-end subnet and exit-node use from another network.
- Boot recovery when the Tailscale address becomes available late.
- First wildcard issuance and unattended certificate renewal.
- Interrupted package/configuration changes and recovery on a real Pi.
- Caddy disable and re-enable with retained certificate state on a real Pi.

Stable publication started with `v0.3.1`. The outstanding checks still require hardware evidence.
