# Pi monitor

The monitor runs on the Pi without a controller connection. It has no SSH
client or configuration endpoints. Anyone with access to its private HTTPS
route can see metrics, mount names, interface names and process names.
Restrict access to TCP 443 in your Tailscale policy. Local users on the Pi
can also read the loopback endpoint.

## Build and review

Published controllers download the ARM64 Linux monitor from their exact GitHub
release when you review an install or upgrade. Homelab verifies `SHA256SUMS`
and keeps the verified binary in memory until the controller exits. Status
and removal work offline. The v0.3.0 downloads predate this feature.

### Local development

Run the controller from this checkout's `target` directory to use a local build.

```sh
pnpm install --frozen-lockfile
pnpm dashboard:build
cargo build --release --locked -p homelab
```

On ARM64 Linux, run `cargo build --release --locked -p homelab-monitor`.
To cross-compile from macOS instead, install Zig and the Rust target, then run:

```sh
rustup target add aarch64-unknown-linux-musl
CC_aarch64_unknown_linux_musl="zig cc" \
  CFLAGS_aarch64_unknown_linux_musl="--target=aarch64-linux-musl" \
  AR_aarch64_unknown_linux_musl="zig ar" \
  CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld \
  cargo build --release --locked -p homelab-monitor --target aarch64-unknown-linux-musl
```

Run `cargo run --locked -p homelab -- serve` or `target/release/homelab serve`.
The controller finds the cross-built release automatically. On ARM64 Linux
it also checks `target/release/homelab-monitor`. Rebuild the monitor after
changing its code or embedded assets.

### Install

1. Use an SSH host such as `pi.home.example.com` with the private Caddy
   service domain `home.example.com`. Keep SSH on port 22. Check that DNS
   points to the Pi's Tailscale address and that port 9100 is unused.
2. In **Services → Pi monitor**, select **Add monitor route**. Review the
   proposed proxy from `pi` to `http://127.0.0.1:9100` and select **Save profile**.
   If the hostname serves a static page, select **Review page replacement**
   instead. This changes the HTTPS route on port 443. SSH stays on its own port.
   Select **Review changes** and apply the configuration to the Pi. Resolve
   any conflicting route manually. The route can return 502 until the monitor starts.
3. Return to **Services**. Select **Install monitor**, then **Confirm install**. The Pi
   needs systemd with journal namespaces, `systemd-sysusers`, `runuser`, `ss`,
   `curl` and sudo access.
4. Open `https://pi.home.example.com` over Tailscale. Check the service
   again after reboot. Use **Services** to upgrade or uninstall.

The equivalent commands for a profile named `pi` are:

```sh
homelab monitor install pi
homelab monitor status pi
homelab monitor upgrade pi
homelab monitor uninstall pi
```

Install and upgrade create a dedicated `homelab-metrics` system account.
It has no login shell, sudo access or supplementary groups. Homelab checks
that this account can read systemd status before replacing the executable.
If an earlier monitor shows `unknown` for every service, use **Review upgrade**
in Services. Systemd migrates the existing state directory on restart.

Add `--sudo-password` to prompt for sudo credentials. Uninstall keeps
the account, database and journal. Remove the unused route in Profiles and apply
the change so a future listener on port 9100 cannot inherit the route.

## Storage

Live readings refresh every two seconds. SQLite batches writes once a minute
in `/var/lib/homelab-monitor/monitor.sqlite3`. The last partial minute can
be lost on restart. History keeps 10-second, minute, five-minute and
half-hour buckets for one hour, one day, seven days and 30 days respectively.
Each bucket records minimum, maximum and average. The 100 MiB database
budget includes alert samples. SQLite can use extra temporary journal space.
Writes pause below 256 MiB of available root disk space.

Read monitor logs on the Pi with
`sudo journalctl --namespace=homelab-monitor -u homelab-monitor`.
The dedicated namespace requests daily rotation, 30-day retention and a
50 MiB budget. Journald removes archived files, so these are not exact
byte or time limits. Other services keep their own journal policies.
