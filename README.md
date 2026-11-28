# Homelab

A local Raspberry Pi manager built in Rust.
The controller connects through SSH over a LAN or Tailscale.
Read the [accepted decisions](docs/decisions/README.md) for the V1 scope.

## Implementation status

The application foundation is implemented:

- Named TOML profiles, XDG paths, and environment overrides.
- SSH keys, encrypted keys, SSH agents, and password authentication.
- OpenSSH host verification and explicit trust for unknown hosts.
- Read-only compatibility and hardware health inspection.
- Credential-free setup recipe export and import.

The dashboard, service inspection, adoption, provisioning, and operation history are next.
The full V1 acceptance criteria are not yet complete.

## Development

Use Rust 1.100 or newer:

```sh
cargo build --locked
```

The workspace separates portable models, application logic, and the executable:

| Crate | Responsibility |
| --- | --- |
| `homelab-model` | Configuration, setup recipes, and inspection results. |
| `homelab-core` | Configuration storage, SSH, and read-only inspection. |
| `homelab` | CLI commands and interactive prompts. |

The accepted dashboard design uses Axum and Leptos.
Its build will require Trunk and the `wasm32-unknown-unknown` target.

## Configuration

Copy `examples/homelab.toml` to `$XDG_CONFIG_HOME/homelab/config.toml`.
The fallback is `~/.config/homelab/config.toml`, including on macOS.
Edit the host, user, and SSH key path for your Pi.

An explicit path is also supported:

```sh
cargo run -- --config examples/homelab.toml check
```

Supported environment overrides:

| Variable | Setting |
| --- | --- |
| `HOMELAB_PI_HOST` | Selected profile's SSH hostname. |
| `HOMELAB_PI_USER` | SSH username. |
| `HOMELAB_SSH_KEY_PATH` | Private key path. |
| `HOMELAB_SUBNET_ROUTES` | Comma-separated IPv4 networks. |
| `HOMELAB_EXIT_NODE` | `true` or `false`. |

Overrides apply to the current process.
They do not change saved configuration.
Do not put credentials in TOML.

## Inspect a Pi

```sh
cargo run --locked -- status pi
cargo run --locked -- status pi --json --non-interactive
```

`status` reports compatibility, uptime, load, available memory, root disk space,
temperature, and throttling flags. Missing metrics have `null` values in JSON.
Each result includes its observation timestamp.
Unsupported devices return a nonzero exit status after displaying the observation.
The probe identifies Raspberry Pi OS Lite through its pi-gen `stage2` image record.
Custom images without that record report incompatibility.

### SSH access

Set the actual `host`, `user`, `port`, and `identity_file` in the profile.
Homelab does not parse `~/.ssh/config`.
Omit `identity_file` to use keys from `SSH_AUTH_SOCK`.
Use `status pi --password` to request password authentication directly.
Passwords and key passphrases stay in memory for that operation.

Homelab reads `~/.ssh/known_hosts`, or the profile's `known_hosts_file`.
It supports plain hostnames, hashed entries, wildcard patterns, and revoked keys.
Unknown hosts require fingerprint verification and explicit approval before authentication.
A changed or revoked key stops the connection.
Host certificates and certificate-authority entries are not yet supported.

After deliberately replacing or reflashing a Pi:

1. Verify its new SSH host fingerprint through a trusted connection or local console.
2. Back up the selected `known_hosts` file.
3. Remove the old entry with `ssh-keygen -R hostname -f path/to/known_hosts`.
   For a nonstandard port, use `"[hostname]:port"`.
4. Run `status` again and compare the displayed fingerprint before approval.

`--non-interactive` fails when host approval or a credential prompt is required.
It never accepts an unknown or changed key automatically.

## Setup recipes

```sh
cargo run --locked -- export pi setup.toml
cargo run --locked -- import setup.toml replacement \
  --host raspberrypi.local --user your-user \
  --identity-file '~/.ssh/id_ed25519_raspberrypi'
```

Export uses saved configuration, not process-specific environment overrides.
It refuses to overwrite an existing file.
Import requires a new profile name and displays the network and service settings for review.
`--yes` confirms that review in a noninteractive invocation.
Import only saves local configuration; it does not connect to the target.
Configuration and recipe files use owner-only permissions on macOS and Linux.
Recipes exclude SSH connection details, credentials, and device identity.

## Checks

```sh
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Tests use temporary files and in-process SSH servers.
They do not require a Pi or change a real device.
The CLI has also completed read-only verification on an ARM64 Pi running
Raspberry Pi OS Lite based on Debian 13 from a macOS ARM64 controller.

## License

[MIT](LICENSE).
