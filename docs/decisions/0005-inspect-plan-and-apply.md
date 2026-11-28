---
status: accepted
date: 2026-11-28
---

# Inspect and adopt settings before explicit changes

A Pi can contain an existing configuration and manual changes.
Inspect that state before an operation.
Require a reviewed change plan so users can understand the proposed effects.

## Decision

Use this sequence:

1. Inspect the Pi.
2. Check compatibility.
3. Offer adoption of existing settings.
4. Compare observed state with desired configuration.
5. Display the change plan.
6. Request approval for the changes.
7. Apply the approved changes.
8. Check the resulting state.

Adoption records the user's desired configuration.
Adoption does not itself change remote settings.

Detect conflicting manual changes before overwriting managed settings.
Recheck relevant state before applying changes.
Do not silently apply an obsolete change plan.

Repeated application must converge on the desired configuration.
An unchanged Pi must not receive unnecessary changes.

## Failure recovery

Record completed, failed, and pending steps.
Preserve a redacted operation record after failure.
Inspect actual state before a retry.

Create recovery copies of configuration files before editing them.
Restore those files when restoration is safe.
Do not promise complete rollback of package installations or network changes.

An SSH disconnection does not prove that the remote command stopped.
Report uncertain results as uncertain until another inspection resolves them.

## Process lifetime

Run at most one operation that changes a Pi at a time.
Closing the browser does not stop the executable or its operations.

Exiting the executable requests a graceful stop.
The next application run inspects actual state before offering to continue an interrupted operation.

## Alternatives and consequences

Blind command replay can repeat partial changes or overwrite manual settings.
Inspection and explicit plans require more remote reads but support adoption and recovery.

The application manages bounded settings.
V1 does not provide arbitrary remote command execution.
