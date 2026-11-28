# Verification record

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
Version `0.1.0` and the publication pause remain in effect.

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

## Disposable Linux

CI installs the actual pinned Caddy build in Debian 13.
It validates Caddyfiles and tests credential-file permissions and recovery copies.
The container models systemd success and failure outcomes.
It does not claim to reproduce kernel networking or real boot ordering.

## Native executables

CI builds and smoke-tests each archive on its native GitHub runner.
The smoke test launches the bundled dashboard outside the source directory,
loads its WebAssembly asset, and exchanges a launch token for a session.
Release publication requires all four platform archives.

## Outstanding hardware evidence

Fresh test hardware is not available.
These acceptance checks remain blocked:

- Provisioning a freshly flashed Pi from a setup recipe.
- Sign-in with a new Tailscale device identity and remote route approval.
- End-to-end subnet and exit-node use from another network.
- Boot recovery when the Tailscale address becomes available late.
- First wildcard issuance and unattended certificate renewal.
- Interrupted package/configuration changes and recovery on a real Pi.
- Caddy disable and re-enable with retained certificate state.

Releases remain previews until this evidence is recorded.
