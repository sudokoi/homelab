# Changesets

Run `pnpm changeset` for user-visible changes.
Describe the change and select a version increment for `homelab`.
Commit the generated Markdown file with the implementation.

The Changesets workflow opens a version PR on `main`.
It updates `package.json`, `CHANGELOG.md`, the Cargo workspace, and `Cargo.lock`.
Merging that PR publishes a version tag.
The release workflow builds and tests all four native executables.
No npm package is published.

See [release instructions](../docs/releases.md).
