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

Update this section after each usable milestone. Record checks, remaining
limits and the next task here rather than relying on chat history.
