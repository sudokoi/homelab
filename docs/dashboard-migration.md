# Dashboard migration record

Branch: `feat/svelte-dashboard` from `main` at `b7ed612`.
Decision: [ADR 0011](decisions/0011-svelte-dashboard.md).

## Goal

Open Homelab and see whether the selected Pi needs attention. Keep data
current without a page reload. Preserve user input, explicit approvals,
one-use credentials, local-only saves, and the single executable.

## Baseline

The empty mobile page placed Add Pi profile 2,568 px below the top.
The simulated single-Pi page was 5,969 px tall at 390 px wide.
Opening and cancelling the profile editor disabled automatic inspection.
An inspection error stopped future attempts. The old dashboard shares one
busy flag across unrelated work. See `crates/ui/src/` at `b7ed612`.

## Delivery order

1. Bundle Svelte alongside management. Implement first run, profile selection,
   live overview, services, health and activity. Verify desktop and mobile.
2. Move profile editing, recipes and advanced configuration. Test conflict
   handling, overrides, and local saves with no implicit SSH.
3. Move adoption, change plans, upgrades, verification and operation controls.
   Keep a reviewed snapshot fixed. Revalidate before applying. Test expiry,
   failure, cancellation, and recovery.
4. Complete diagnostics, historical charts, notifications and release checks.
   Evaluate authenticated controller events for immediate invalidation and
   shared inspection across tabs. Retain reconciliation for external CLI edits.
5. Verify parity against `docs/usage.md`, including a real Pi. Remove the
   WebAssembly build, legacy assets and related CSP exception. Measure the
   packaged executable and run release smoke tests.

## Handoff

2026-12-12: Milestone 1 made `dashboard/` the default Svelte entry point.
During migration, the build included the previous page under `/manage/`.

`dashboard/src/dashboard.svelte.ts` reconciles profiles, operations and
history every five seconds while visible. It requests inspection and health
history about every 15 seconds. It retries transient failures, ignores late
results after selection changes and handles SSH prompts inline. See
milestone 4 for events and shared automatic observations.

Checks: `pnpm dashboard:check`, four Vitest synchronization tests, production
asset build, Rust formatting, Clippy, 63 workspace tests and macOS ARM64
release packaging. Browser checks used isolated controller state at 390 and
1440 px. Verified first run, local save without inspection, explicit connect,
retry after connection refusal with a simulated observation, navigation,
management and recipe import entry. No real Pi was used.

2026-12-12: Milestone 2 implemented. Profiles now opens Svelte editors for
SSH, monitoring, Tailscale, Caddy, recipes, and TOML. `Editor.svelte` pins
the loaded configuration revision. `profiles.ts` isolates reviewed values
and checks whether a draft can survive an unrelated concurrent change.
Keep SSH inspection suspended while editing. Cancel resumes the previous
policy. Saving refreshes local data and waits for an explicit connection.
Manage still includes the original forms while it remains bundled.

Checks: Svelte type check, production build, nine Vitest tests, 63 Rust
tests. Isolated browser checks covered mobile import with a static Caddy
route, export preview, concurrent CLI import, stale-save rejection, draft
recovery and resubmission, and desktop TOML replacement. Confirmed that
the controller retained both CLI and dashboard edits. No real Pi was used.

2026-12-12: Milestone 3 implemented. `changes.svelte.ts` retains the
reviewed snapshot independently of live readings. Changes supports adoption,
configuration, recovery acknowledgement, and exact-version upgrade plans.
`AccessForm.svelte` clears inputs on submission. Services runs verification.
Activity shows steps and logs. Stop requests use the active operation ID.
Do not retry uncertain writes automatically. Inspect and review again.

Checks: 14 Vitest tests, Svelte type check, production asset build, native
debug build, and 63 workspace tests. Browser checks used a local controller
and simulated inspection, fingerprint, plan, apply, stop, and verification
responses. Confirmed that a newer observation did not change the submitted
plan and that inspection resumed after stopping. No real Pi was changed.

2026-12-12: Added authenticated SSE invalidations for local writes, monitoring
samples, and operation progress. Periodic reconciliation still detects CLI
changes. Automatic observations now share fresh successful results across
tabs. Explicit credential requests bypass reuse. See `docs/architecture.md`.

2026-12-12: Milestone 4 implemented. Health includes 24-hour, 7-day and
30-day charts, sample values, diagnostics, alert history, optional tab
notifications and target history deletion. Services includes observed
configuration and admin links. Releases supports previews and source errors.

Checks: 17 Vitest tests, Svelte type check, production asset build, Clippy,
65 Rust tests and macOS ARM64 packaging. Verified live local profile updates
in Chrome. Tested desktop and 390 px mobile with simulated health, service,
diagnostic and release data. The controller tests check SSE authentication,
shutdown and reuse of recent observations but do not measure real SSH traffic.
The release executable uses about 18 MiB on disk with both frontends.

2026-12-12: Milestone 5 removed `crates/ui`, Trunk, the WebAssembly target
and the CSP evaluation exception. Vite now builds the only dashboard.
CI and local release smoke tests check the embedded JavaScript and CSS.
The macOS ARM64 executable went from 18,851,648 to 11,834,032 bytes (37% smaller).
All 17 frontend and 65 Rust tests passed, along with type checks, formatting,
Clippy, version checks and macOS ARM64 packaging.

Verified automatic recovery after connection refusal, live readings, services,
diagnostics and a blocked plan review on a Raspberry Pi 4 running Debian 13.
The reviewed timestamp stayed fixed across live updates. Checked the final
release at 390 px. Used an isolated profile and an OpenSSH loopback tunnel
with the existing host key. Applied no changes to the Pi.

Open checks: Direct Homelab SSH on this Mac returned OS error 65 for both
mDNS and IPv4, although OpenSSH connected. Verify local network access for
the controller. Native browser notification delivery remains unverified.

## Layout audit and redesign

2026-12-12: At 390 px, the original Svelte navigation needed 493 px and
pushed the main content down 176 px. Desktop service rows separated each
service from its status across the full content width.

Group Monitor and Manage in a desktop sidebar and a mobile navigation dialog.
Keep the Pi selector visible. Put device identity and current readings first.
Pair service status with CPU and memory trends on desktop. Show services first
on narrow screens. Plot distinct observations from this tab for up to five
minutes. Leave gaps after 45 seconds and reset the plot on profile changes.
Use Health for stored history.

References: [Grafana dashboard practices](https://grafana.com/docs/grafana/latest/dashboards/build-dashboards/best-practices/),
[adaptive navigation](https://developer.android.com/develop/ui/compose/layouts/adaptive/build-adaptive-navigation)
and [WCAG target size](https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html).

Checked light and dark themes with live Pi data over the isolated tunnel.
At 390 × 844 the header now takes 66 px. All four readings and three
service states fit without scrolling. Verified navigation, profile editor
cancellation, and live chart updates. All 18 frontend tests passed.

2026-12-12: Refined Changes and Activity after reviewing populated screenshots.
Separate no-change verification from plan application. Keep guidance open
for proposed changes. Show operation names, status, time and duration in
both activity views. Expand steps and event logs separately. Checked with
simulated plans and history at 1400 px and 390 px. No Pi changes were applied.
