# Development

See the [architecture overview](architecture.md) for crate responsibilities.
Read the [project terms](../CONTEXT.md) before changing domain terminology.

## Build from source

Use the pinned Rust toolchain in `rust-toolchain.toml`.
Use Node.js 24 and pnpm 11.21.0. Install Trunk `0.22.2` for management:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --version 0.22.2 --locked
pnpm install --frozen-lockfile
pnpm dashboard:build
cargo build --locked
```

Build the dashboard before building the executable or running workspace tests.
Rebuild the dashboard after UI changes.
The executable embeds the generated assets from `dist/`.

Run the local build:

```sh
cargo run --locked -- serve
```

The [usage guide](usage.md) shows commands for an installed executable.
For a source build, replace `homelab` with `cargo run --locked --`.

## Local checks

```sh
cargo fmt --all --check
pnpm dashboard:check
pnpm dashboard:test
pnpm dashboard:build
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Rust tests use temporary files and in-process SSH servers.
They do not require a Pi or change a real device.

Check application versions:

```sh
node scripts/sync-version.mjs --check
node --test scripts/sync-version.test.mjs
```

Check the installer:

```sh
sh -n scripts/install-homelab.sh
python3 tests/installer.py
```

Installer tests use local archive fixtures and temporary installation directories.
They cover platform selection, repeated installation, checksum rejection, and preservation of existing installations after failure.
The installer workflow runs these checks on macOS and Linux.
Keep the installer in the repository so its public URL follows changes to `main`.

## Disposable Linux tests

The package suite installs the pinned Caddy build in Debian 13.
It uses systemd test doubles to check validation, credential permissions, and file recovery.
It also checks candidate-version rejection, binary recovery, and exact Tailscale package selection with isolated signed APT metadata.

```sh
docker build -f tests/linux/Dockerfile -t homelab-provisioning .
docker run --rm homelab-provisioning
```

The [real-systemd suite](../tests/systemd/README.md) checks service lifecycle and interrupted activation.
It also checks static-response text and rollback after a candidate binary fails to start.
It runs in an isolated container on a disposable Linux VM.
Its local CA and dummy interface require no production credentials or Tailscale identity.

CI builds and tests native executables for all four supported platforms.
Archive checks start the bundled dashboard outside the source directory.
See [releases](releases.md) for packaging and publication.
See [verification](verification.md) for results and hardware checks.
