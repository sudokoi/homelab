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
busy flag across unrelated work. See `crates/ui/src/main.rs` and `setup.rs`.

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

2026-12-12: Milestone 1 implemented. `dashboard/` is the default Svelte
entry point. `pnpm dashboard:build` builds both pages before Cargo embeds
`dist/`. Manage opens `/manage/index.html` with the selected profile.
Do not run Trunk alone with its default output path: it replaces `dist/`.

`dashboard/src/dashboard.svelte.ts` reconciles profiles, operations and
history every five seconds while visible. It requests inspection and health
history about every 15 seconds. It retries transient failures, ignores late
results after selection changes and defers SSH prompts to Manage. This uses
polling, not server events. Tabs do not share inspection requests yet.
Manage still has the original refresh limitations.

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

Next: milestone 3. Keep the ID from `/api/inspect` alongside the report.
Separate live observations from the snapshot under review. Support
one-use access prompts without persisting secrets. Test that profile
changes and expiry cannot apply an old plan. Update this record after
each milestone.
