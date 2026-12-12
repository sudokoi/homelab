---
status: accepted
date: 2026-12-12
---

# Build the embedded dashboard with Svelte

This replaces the Leptos choice in [ADR 0002](0002-rust-application-and-interfaces.md).
Leptos let both interfaces use Rust and share model types.
It also required WebAssembly builds and bindings for browser libraries.
We accept a second application language for direct access to browser tools,
accessible controls, and chart libraries.

Use Svelte 5, TypeScript, and Vite. Embed static output in the executable.
Do not require Node.js or a network asset service at runtime.
Keep authentication, SSH, validation, monitoring, and operations in Rust.
Use the authenticated Axum API. Test the browser contract when model types change.

Migrate by workflow. Retain the existing management interface until the
replacement supports all reviewed actions. Then remove Leptos and Trunk.
See the [migration record](../dashboard-migration.md).
