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
- A bundled Leptos dashboard served by Axum on the controller's loopback interface.
- Tailscale, Caddy, and Raspberry Pi Connect inventory.
- Explicit adoption of compatible settings into a local profile.
- Credential-free setup recipe export and import.

Reviewed Tailscale and Caddy provisioning, independent service checks, and redacted
operation history are implemented.
Fresh-Pi provisioning and hardware recovery verification remain release blockers.

## Development

Use Rust 1.100 or newer and Trunk:

```sh
rustup target add wasm32-unknown-unknown
cargo install trunk --version 0.22.2 --locked
trunk build --config crates/ui/Trunk.toml --release
cargo build --locked
```

Build the dashboard before building the executable or running workspace tests.
Rebuild it after UI changes. The executable embeds the generated assets from `dist/`.
Running a built executable does not require Trunk, Rust, or a separate asset directory.

The workspace separates portable models, application logic, and the executable:

| Crate | Responsibility |
| --- | --- |
| `homelab-model` | Configuration, setup recipes, and inspection results. |
| `homelab-core` | Configuration, SSH, inspection, adoption, plans, provisioning, and history. |
| `homelab` | CLI commands, interactive prompts, and the Axum service. |
| `homelab-ui` | Leptos dashboard compiled to WebAssembly. |

The CLI and dashboard use the same controller and adoption logic.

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

`status` reports compatibility, CPU use, uptime, load, available memory, root disk space,
temperature, throttling flags, and service inventory.
Missing metrics have `null` values in JSON.
Each result includes its observation timestamp.
Unsupported devices return a nonzero exit status after displaying the observation.
The probe identifies Raspberry Pi OS Lite through its pi-gen `stage2` image record.
Custom images without that record report incompatibility.

Inspection reads Tailscale preferences and reported primary routes.
It reports forwarding, connected IPv4 subnets, service startup, and key expiry when available.
It reports Caddy's Cloudflare module, configuration compatibility, and web-port listeners.
It checks whether the credentials file is nonempty without reading its contents.
Connect status includes sign-in, remote shell, screen sharing, and user lingering.
Checks use the SSH user's existing permissions and do not invoke sudo.
Unavailable preferences or an unsupported configuration block adoption of that service.

## Browser dashboard

```sh
cargo run --locked -- serve
# Choose a port and print the launch link without opening a browser:
cargo run --locked -- serve --port 8787 --no-open
```

The server binds only to `127.0.0.1`.
Open the printed single-use launch link within two minutes.
The browser removes the token from its URL and exchanges it for an HttpOnly session cookie.
The session expires after eight hours or when the controller exits.
The server checks request hosts, origins, and session authentication.

Choose a profile to inspect it. Observations refresh every 15 seconds.
You can pause refresh. Observations older than 45 seconds, or with a failed refresh, show as stale.
Unknown SSH hosts require explicit fingerprint approval in the dashboard.
Passwords and key passphrases apply to one action; entering one pauses automatic refresh.
Closing the browser stops its refresh requests. Press Ctrl+C in the terminal to stop the controller.

The dashboard displays effective settings and identifies environment overrides as read-only.
Use **Add Pi profile** or **Edit selected profile** for guided SSH, Tailscale, and Caddy forms.
Review the proposed profile before saving. You can also use the TOML editor.
The editor rejects concurrent edits, protects environment-controlled fields, and
clears the old baseline when connection details identify another device.
Saving configuration and applying remote changes are separate actions.
The UI supports light and dark system themes and small screens.

## Adopt an existing setup

```sh
cargo run --locked -- adopt pi --tailscale
cargo run --locked -- adopt pi --tailscale --caddy
```

The command displays the proposed local profile before requesting confirmation.
The dashboard provides the same review and confirmation flow.
Select Tailscale and Caddy independently.
Adoption rechecks remote state, rejects observations older than two minutes, and records a baseline.
It rejects concurrent profile edits and requires environment overrides to be removed first.
It saves local desired settings without changing the Pi.

Caddy adoption currently recognizes a conservative Caddyfile subset:

- A global `default_bind` with the observed Tailscale IPv4 address.
- `auto_https disable_redirects` and an explicit wildcard HTTP redirect.
- One wildcard HTTPS site with Cloudflare DNS validation through `{env.CF_API_TOKEN}`.
- DNS resolvers `1.1.1.1` and `1.0.0.1`.
- Explicit host matchers with one HTTP or HTTPS `reverse_proxy` each.
- An unmatched-host `404` response.

Use [the fixture](crates/core/tests/fixtures/Caddyfile) as a syntax example.
The reader requires line-separated blocks in that order.
Custom directives, static response routes, imports, and embedded tokens block adoption.
Other representable Caddyfile layouts can require later parser support.
An unsupported Caddy configuration does not block Tailscale-only adoption.
Use `homelab verify pi` for independent runtime checks.

## Plan and apply changes

```sh
cargo run --locked -- plan pi
cargo run --locked -- apply pi
cargo run --locked -- history
```

`plan` is read-only. `apply` displays a new plan and asks for confirmation.
The dashboard has the same review and confirmation controls.
Plans expire after two minutes. Apply checks the saved profile and remote settings again.
Unknown or unsupported settings block changes.
Adopt existing settings before editing the desired profile.
Use `--reconcile` only after reviewing baseline drift or an interrupted operation.
This acknowledgement permits a new plan against current observations; it never replays old commands.

Tailscale installation uses its official signed Debian repository.
An existing installation is not upgraded.
Changes preserve unrelated Tailscale preferences and device identity.
Routing enables persistent IPv4 and IPv6 forwarding.
Forwarding changes retain a `.homelab-previous` recovery copy when a managed file already exists.
Sudo uses the account's existing permissions and prompts when a password is needed.
Credentials travel over SSH stdin and are excluded from command arguments and history.

When sign-in is pending, run `status` or refresh the dashboard for the Tailscale login link.
Complete sign-in and approve routes in the Tailscale admin console, then review a new plan.
Disabling Tailscale can interrupt SSH; use the Pi's LAN address for that operation.

Operations use a controller lock and a Pi-side lock.
Closing the browser does not stop a running operation.
Ctrl+C requests a stop after the current bounded step.
The dashboard's **Stop after current step** control requests the same graceful stop
for an operation started by that dashboard server. A stale stop request cannot stop
a later operation. Stopping does not shut down the dashboard or undo completed steps.
The running-operation panel returns after reloading the page.
Disconnected or interrupted steps remain uncertain until another inspection.
Package installations and network changes do not have a complete rollback.
History is stored in SQLite under the XDG state directory and retained for 30 days.
Use `history --clear` to remove it explicitly.
The dashboard refreshes the operation log while an operation runs.
Logs contain timestamped controller events, step outcomes, exit statuses, and
verification results. Remote stdout and stderr are excluded because they can
contain credentials or device identity material.

### Private web services

Add a `[profiles.pi.caddy]` section with `enabled = true`, a `service_domain`,
and explicit routes. See [the example](examples/homelab.toml).
Complete Tailscale authentication first, then review another plan for Caddy.
Create DNS-only wildcard records pointing to the observed Tailscale address.
The Cloudflare API token requires DNS Edit and Zone Read for the selected zone.
Apply accepts it through a masked prompt, the dashboard, or `HOMELAB_CF_API_TOKEN`.
It is written only to `/etc/caddy/cloudflare.env` with root ownership and mode `0600`.

New installations use the official Caddy Debian package for its support files.
The service is masked before package installation so the default public site cannot start.
The custom binary is built with xcaddy `0.4.7`, Caddy `2.11.9`, and Cloudflare module `0.2.4`.
Building on a Pi can take several minutes and installs the Go build toolchain.
The custom binary lives in `/usr/local/bin/caddy`, outside package ownership.
An existing compatible custom build is preserved instead of upgraded.

Homelab validates the candidate configuration before activation.
The service binds only to the observed Tailscale IPv4 address, starts after tailscaled,
and retries startup when that address is not yet available.
Configuration and service-file recovery copies remain under `/etc/caddy`.
Failed activation restores the previous files and startup state when possible.
Unsupported Caddyfiles and custom systemd drop-ins block activation.
Disabling Caddy stops its service and boot startup while retaining its state.

```sh
cargo run --locked -- verify pi
```

The dashboard provides the same service checks.
Results distinguish configuration representation, service state, listener inventory,
DNS, certificate trust and expiry, controller HTTPS, upstream access, and LAN-port refusal.
An unreachable LAN address is reported as unavailable, not as proof of isolation.
Certificate issuance may remain pending after successful service activation.
An upstream failure is reported for its own route.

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

In the dashboard, choose **Export setup**, review the recipe, and download it.
Choose **Import setup** to upload a TOML recipe (up to 8 KiB) or paste its contents.
Enter a new profile name and the replacement Pi's SSH connection details.
Review the imported subnets, exit-node setting, service domain, and upstreams,
then confirm the local save. Existing profiles are never overwritten.
Changing an input invalidates the review. Concurrent configuration edits require
a fresh review. Importing does not connect to or provision the Pi.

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
trunk build --config crates/ui/Trunk.toml --release
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Tests use temporary files and in-process SSH servers.
They do not require a Pi or change a real device.
The CLI and dashboard have also completed read-only verification on an ARM64 Pi running
Raspberry Pi OS Lite based on Debian 13 from a macOS ARM64 controller.
Browser adoption was checked using a temporary local profile.
GitHub CI also runs the actual Caddy installer and validation/recovery scripts in
a disposable Debian 13 container with modeled systemd outcomes.
These checks do not replace real-Pi boot, certificate-renewal, or fresh-install tests.

## Executables and releases

GitHub runners build native archives for macOS and Linux on ARM64 and x86-64.
Changesets controls application versions, version PRs publish tags, and tags select
the release build. See [the release workflow](docs/releases.md) for installation,
platform requirements, and the current preview-verification boundary.

## License

[MIT](LICENSE).
