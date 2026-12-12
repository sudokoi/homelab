# Maintenance

These features require Homelab `0.2.0` or later.
Use the [installer](releases.md#install-with-one-command) or a source build.

## Check releases

Select **Releases → Check releases** in the dashboard, or run:

```sh
homelab updates
homelab updates --previews
```

Homelab reads official release metadata over HTTPS from the controller.
It does not connect to a Pi for this check.
The result includes Homelab, stable Tailscale, and stable Caddy releases.
GitHub rate limits or network errors appear separately for each source.
An unavailable check does not mean that the installed version is current.

Preview releases are optional for Homelab.
The dashboard shows a version-specific installer command and a release-notes link.

## Upgrade the controller

Run `homelab upgrade` or its alias `homelab update` without a profile.
Versions through `0.3.1` need the [installer](releases.md#install-with-one-command)
once to get this command.

The command checks the stable installer channel. It skips the download if
your version is current or newer. It uses the bundled installer to verify
the archive checksum and run the new executable with `--version` before
replacing the executable you invoked. Its directory must be writable.
The command ignores installer environment overrides and does not connect
to a Pi. Restart any running `homelab serve` to load the new version.

Use `homelab updates` (plural) for a read-only release check.

## Review service upgrades

If all selected services are current or newer than stable, the dashboard
reports that no upgrades are needed. The CLI exits successfully without
asking for confirmation, even with `--apply`. You do not need to adopt
unrelated configuration changes to get this result.

If a service needs an upgrade, inspect and adopt the existing setup first.
Resolve desired-configuration changes before applying the upgrade.
Select **Tailscale**, **Caddy**, or both under **Changes → Upgrades**, then select **Review upgrade plan**.
The plan appears in the same panel.
Review the exact installed and proposed versions before confirmation.

CLI examples:

```sh
# Review only.
homelab upgrade pi --tailscale --caddy

# Review, confirm, apply, and verify.
homelab upgrade pi --tailscale --caddy --apply
```

Use `--yes` with `--apply` for an explicitly authorized noninteractive operation.
Use `--non-interactive` to fail instead of requesting host trust or credentials.
Normal `plan` and `apply` commands do not upgrade installed services.
Upgrade plans do not downgrade a newer installed version.

Plans expire after two minutes.
Upgrade preflight checks free space on each relevant filesystem, active APT/dpkg locks,
required commands, and the SSH server address reported by the session.
It requires 512 MiB free for APT lists, package archives, and temporary files.
Caddy builds also require 2 GiB free on the filesystem containing `/usr/local/bin`.
The build uses a disposable Go cache on that filesystem.
Missing Go is reported as a planned `golang-go` installation.
Missing required commands or unknown space/lock readings block the upgrade.
An existing lock file alone is not a blocker; an active lock is.
Wait for package operations to finish. Do not delete lock files.
Tailscale upgrades require a known SSH server address outside the Tailscale address ranges.
The address check cannot identify every tunnel or subnet-router dependency.
Confirm that the connection has an independent LAN path.
Apply checks the profile revision and remote fingerprint again.
It repeats preflight on the SSH session that executes the upgrade before changing packages.
These checks are a snapshot; disk space and package lock ownership can change afterward.
It uses the existing controller and remote operation locks.
After execution, it checks the actual installed versions and desired service state.
An exit status of zero alone does not establish upgrade success.

Tailscale upgrades use isolated APT metadata from its official signed Debian repository.
The plan selects an exact stable package version.
The operation restarts tailscaled and retains its identity and preferences.
Use LAN SSH because a Tailscale restart can interrupt the connection.
Package changes do not have a complete rollback.

Caddy upgrades require the managed unit, supported configuration, and Cloudflare module.
The build pins xcaddy `0.4.7` and Cloudflare module `0.2.4`.
It selects the Caddy version shown in the plan.
It validates the candidate against the existing Caddyfile before replacing the executable.
Configuration, credentials, and certificate files remain in place.
The previous binary remains at `/usr/local/bin/caddy.homelab-previous`.
If activation fails, the script restores the previous binary and attempts to restart it.
An uncatchable process termination can prevent that automatic recovery.
Inspect actual state and the retained binary before a new operation.

## Diagnose a Pi

Select **Health → Run diagnostics**, or run:

```sh
homelab diagnose pi
homelab diagnose pi --non-interactive
```

Diagnostics inspect the Pi and perform read-only service checks.
They report compatibility, temperature, free memory, free disk space, current throttling,
expected service state, forwarding, route approval evidence, and key expiry when available.
Caddy checks add DNS, private listeners, HTTPS, certificates, and route health.
Each problem includes specific checks or recovery actions.
Homelab does not execute those suggested actions.

Unavailable measurements remain unknown.
A failed connection does not resolve existing temperature or service alerts.
A failed extended check does not discard a successful hardware inspection.

## Enable local monitoring

Use **Profiles → Edit → Monitoring**.
Select the monitoring checkbox, choose thresholds, then review and save.
The equivalent TOML is:

```toml
[profiles.pi.monitoring]
enabled = true
interval_seconds = 300
temperature_c = 80
disk_free_percent = 10
memory_free_percent = 5
certificate_days = 14
```

Monitoring is off by default.
The interval must be between 60 seconds and 24 hours.
Temperature alerts start at or above the threshold.
Free-memory and free-disk alerts start below their thresholds.
Certificate alerts start when the observed certificate expires within the configured period.
Tailscale key-expiry alerts use a 14-day period.

Monitoring runs only while `homelab serve` runs.
It continues when you close the browser.
It uses a saved SSH key or the controller's SSH agent.
It cannot prompt for a password, key passphrase, or unknown-host approval.
Inspect manually to resolve those access requirements.
The collector pauses during controller operations.
No OS background service is installed.

## Read history and alerts

The dashboard shows CPU, temperature, free-memory, and free-disk history.
It provides 24-hour, 7-day, and 30-day views.
Points represent sampled measurements. Gaps do not imply a healthy state.
The timestamp and sample age show when the controller last observed the Pi.

```sh
homelab health pi --days 7
homelab health pi --clear
```

History resides in `$XDG_STATE_HOME/homelab/health.sqlite3`.
The fallback is `~/.local/state/homelab/health.sqlite3`.
Records use owner-only file permissions and a 30-day retention period.
The store keeps at most one sample per target per minute.
History queries select at most about 240 representative points for the requested period.
Alerts retain their first observation, latest observation, and resolution time.
Repeated observations update the same open alert.
A confirmed recovery resolves it. Recurrence creates a new alert.

History is partitioned by SSH host, port, and user.
A profile with a changed connection does not inherit the previous target's history.
Manual status, dashboard inspection, and diagnostics also record samples.
Clearing history does not disable monitoring.

Select **Enable browser notifications** to request browser permission.
Notifications are optional for the current dashboard tab.
They announce new alerts while that tab remains open.
The browser and OS notification settings can also restrict delivery.
Permission does not enable monitoring.
Homelab sends no external webhooks.
