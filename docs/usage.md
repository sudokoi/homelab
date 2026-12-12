# Usage

Homelab runs on your computer and connects to a Pi through SSH.
Install an executable with the [installation guide](releases.md#install-an-executable).
See [development](development.md) to build from source.

## Configuration

Use **Add Pi profile** in the dashboard, or copy [the example](../examples/homelab.toml).
The configuration path is `$XDG_CONFIG_HOME/homelab/config.toml`.
The fallback is `~/.config/homelab/config.toml` on macOS and Linux.
Set the Pi's host, SSH user, port, and key path.
Do not put credentials in TOML.

Use an explicit path when necessary:

```sh
homelab --config path/to/config.toml check
```

| Environment variable | Override |
| --- | --- |
| `HOMELAB_PI_HOST` | SSH hostname. |
| `HOMELAB_PI_USER` | SSH username. |
| `HOMELAB_SSH_KEY_PATH` | Private-key path. |
| `HOMELAB_SUBNET_ROUTES` | Comma-separated IPv4 networks. |
| `HOMELAB_EXIT_NODE` | `true` or `false`. |

Overrides apply to the current process.
They do not change saved configuration.
The dashboard treats overridden fields as read-only.
Configuration and recipe files use owner-only permissions.

## SSH access

Homelab does not parse `~/.ssh/config`.
Set connection details in the profile.
Omit `identity_file` to use keys from `SSH_AUTH_SOCK`.
Use `status pi --password` to request password authentication.
Passwords and key passphrases stay in memory for that operation.

Homelab reads `~/.ssh/known_hosts`, or the profile's `known_hosts_file`.
It supports plain hostnames, hashed entries, wildcard patterns, and revoked keys.
Unknown hosts require fingerprint verification and explicit approval before authentication.
A changed or revoked key stops the connection.
Homelab does not support host certificates or certificate-authority entries.

After you replace or reflash a Pi:

1. Check its new SSH fingerprint through a trusted connection or local console.
2. Make a backup of the selected `known_hosts` file.
3. Remove the old entry with `ssh-keygen -R hostname -f path/to/known_hosts`.
4. Run `status` again.
5. Compare the displayed fingerprint before approval.

For a nonstandard port, replace `hostname` with `"[hostname]:port"`.
`--non-interactive` fails when host approval or a credential prompt is necessary.
It never accepts an unknown or changed key automatically.

## Browser dashboard

Run `homelab serve` to open the dashboard on this computer. No DNS setup is required.

| Command | Behavior |
| --- | --- |
| `homelab serve` | Opens `http://homelab.localhost:8080`. |
| `homelab serve --use-ip` | Opens `http://127.0.0.1:8080` if your browser cannot resolve `homelab.localhost`. |
| `homelab serve --port 8787 --no-open` | Prints a launch link for port 8787 without opening a browser. |
| `homelab serve --port 0` | Lets the operating system choose a free port. |

Both address formats use the same loopback listener and authentication.
If the default port 8080 is busy, Homelab chooses a free port.
An explicit nonzero `--port` must be available.

Use the single-use launch link printed by `homelab serve` within two minutes.
If you switch to `--use-ip`, restart the server and use the new link rather
than editing the address in your browser.
The browser removes the token from its URL and receives an HttpOnly session cookie.
The session expires after eight hours or when the controller exits.

Choose a profile to inspect it. On first use, choose **Add Pi profile** or
**Import setup**. After saving a new profile, select **Connect to Pi**.
On small screens, open the menu beside Homelab to switch pages or add a Pi.
The Overview chart shows up to five minutes of CPU and memory readings from
this tab. Switching profiles resets the chart. Open **Health** for saved history.
The overview requests observations about every 15 seconds while visible.
Use **Pause** to pause inspection. The controller still reports activity and health history.
The overview retries connection failures. Compare an unknown host fingerprint
through a trusted connection before approval. Enter credentials when prompted.
Observations older than 45 seconds show as stale.
A failed refresh also marks the observation as stale.
Entering a password or key passphrase pauses automatic refresh.

On macOS, if SSH works in Terminal but Homelab reports “No route to host”,
check **System Settings → Privacy & Security → Local Network** for Homelab
or the app that launched it.

Open **Profiles** to edit SSH, monitoring, Tailscale, or Caddy settings.
Choose **Export setup** beside a profile or **Import setup** to create another one.
Open **Changes** to adopt settings, review configuration, or upgrade services.
Use **Services** for web checks and **Activity** for operation steps and logs.
Open **Health** for diagnostics, history, and alerts. Use **Releases** to check controller updates.
Review the proposed profile before saving.
Use **Profiles → Edit TOML** to edit all saved profiles together.
The editor rejects concurrent edits and protects environment-controlled fields.
If another profile changed, choose **Keep draft and review again**.
If the same profile changed, copy any edits you need before discarding the draft.
Changing the target host, user, or port clears the device baseline.
Saving configuration does not apply remote changes.

The dashboard supports light and dark themes and small screens.
Closing the browser stops its refresh requests.
It does not stop the executable or an operation.

## Inspection

```sh
homelab status pi
homelab status pi --json --non-interactive
```

Inspection reports compatibility, CPU use, load, memory, disk space, temperature, uptime, and throttling.
Missing metrics have `null` values in JSON.
Each result includes its observation timestamp.
Unsupported devices return a nonzero exit status after the observation appears.
The compatibility check requires the Raspberry Pi OS Lite `pi-gen` stage2 image record.

Inspection also reports:

- Tailscale preferences, reported primary routes, forwarding, connected IPv4 subnets, startup, and key expiry when available.
- Caddy's Cloudflare module, configuration compatibility, and web-port listeners.
- Certificate credential-file presence, without reading its contents.
- Raspberry Pi Connect sign-in, remote shell, screen sharing, and user lingering.

These checks use the SSH user's existing permissions.
They do not invoke sudo.

## Adoption

```sh
homelab adopt pi --tailscale
homelab adopt pi --tailscale --caddy
```

Adoption shows the proposed local profile before confirmation.
Select Tailscale and Caddy independently.
Adoption rechecks remote state and rejects observations older than two minutes.
It rejects concurrent profile edits and requires removal of environment overrides.
It saves local desired settings and a baseline without changing the Pi.
Unavailable preferences or unsupported configurations block adoption of that service.

Caddy adoption recognizes this Caddyfile subset:

- A global `default_bind` with the observed Tailscale IPv4 address.
- `auto_https disable_redirects` and an explicit wildcard HTTP redirect.
- One wildcard HTTPS site with Cloudflare DNS validation through `{env.CF_API_TOKEN}`.
- DNS resolvers `1.1.1.1` and `1.0.0.1`.
- Explicit host matchers with one HTTP or HTTPS `reverse_proxy` or static `respond` each.
- An unmatched-host `404` response.

Use [the fixture](../crates/core/tests/fixtures/Caddyfile) as a syntax example.
Blocks require line breaks, as required by Caddy.
The parser accepts equivalent directive ordering, named host matcher blocks, and comments.
It also accepts an explicit `https://` prefix on the wildcard site.
Bare proxy addresses receive the equivalent `http://` prefix.
It preserves the unmatched-host response body and static-response status.
Custom directives, imports, environment substitutions outside the token reference, and embedded tokens block adoption.
Static text can contain literal newlines, tabs, quotes, and backslashes.
Response bodies have a 4 KiB limit and cannot contain braces, backticks, or other control characters.
Statuses 204, 205, and 304 require an empty body.
An unsupported Caddy configuration does not block Tailscale-only adoption.
Custom systemd drop-ins still block service activation and upgrades.
After upgrading from the first preview, inspect and adopt again if the extended model reports baseline drift.

## Plan and apply

In **Changes**, select **Configuration** and **Review change plan**.
The review uses one observation even as the overview receives new readings.
Check the profile, target and proposed steps. Resolve any blockers before
selecting **Confirm and apply**. If a review expires, start a new review.
When no changes are needed, **Recheck and record** verifies the Pi and
records the result in **Activity**. Expand **Additional guidance** to see
any follow-up tasks. Expand an operation in **Activity** to inspect its
steps and open **Event log** for the timestamped messages.
**Upgrades** checks stable releases and builds a separate version-specific plan.
**Adoption** saves selected observed settings locally after a second inspection.
If the connection drops during apply, check **Activity** before taking further action.

```sh
homelab plan pi
homelab apply pi
homelab history
```

`plan` is read-only.
`apply` displays a new plan and asks for confirmation.
Plans expire after two minutes.
Apply rechecks the saved profile and remote settings.
Unknown or unsupported settings block changes.
Adopt existing settings before editing the desired profile.

Use `--reconcile` only after reviewing baseline drift or an interrupted operation.
This option acknowledges the observed state for a new plan.
It does not replay old commands.

Tailscale installation uses its official signed Debian repository.
Ordinary apply does not upgrade an existing installation.
Changes preserve unrelated preferences and device identity.
Routing enables persistent IPv4 and IPv6 forwarding.
An existing forwarding configuration receives a `.homelab-previous` recovery copy.

Provisioning uses sudo and prompts when necessary.
Credentials travel over SSH stdin, not command arguments.
When sign-in is pending, inspect status for the Tailscale sign-in link.
Complete sign-in and approve routes in the Tailscale admin console.
Then review a new plan.
Use a direct LAN connection when disabling Tailscale because the change can disconnect Tailscale access.

## Private web services

Add Caddy settings in the dashboard or the `[profiles.<name>.caddy]` section.
Specify `enabled`, `service_domain`, and explicit service routes.
For a static route, omit `upstream` and set `response.body` and `response.status`:

```toml
[[profiles.pi.caddy.routes]]
name = "status"
response = { body = "Ready", status = 200 }
```

The dashboard route editor provides both route types.
Static-response verification compares the status and body without probing an upstream.
See [the example configuration](../examples/homelab.toml).
Complete Tailscale authentication before reviewing the Caddy plan.
Create DNS-only wildcard records that point to the observed Tailscale address.

The Cloudflare token requires DNS Edit and Zone Read for the selected zone.
Supply it through the masked CLI prompt, the dashboard, or `HOMELAB_CF_API_TOKEN`.
Homelab stores it in `/etc/caddy/cloudflare.env` for renewal.
The file has root ownership and mode `0600`.

New installations use the official Caddy Debian package for support files.
Homelab masks the service before installation to prevent the default public site from starting.
The custom build uses xcaddy `0.4.7`, Caddy `2.11.9`, and Cloudflare module `0.2.4`.
The build installs the Go toolchain and can take several minutes.
The binary resides in `/usr/local/bin/caddy`, outside package ownership.
Homelab preserves an existing compatible custom binary.

Homelab validates the candidate configuration before activation.
The service binds to the observed Tailscale IPv4 address.
It starts after tailscaled and retries when that address is unavailable.
Recovery copies remain under `/etc/caddy`.
Failed activation restores previous files and startup state when possible.
Unsupported Caddyfiles and custom systemd drop-ins block activation.

Clear **Enable Caddy** to stop the service and disable startup.
This action retains configuration, credentials, and certificate state.
Removing Caddy settings from the profile leaves Caddy unmanaged.

```sh
homelab verify pi
```

Verification separates service state, configuration, listeners, DNS, certificates, controller HTTPS, upstream access, and LAN-port refusal.
An unreachable LAN address is unavailable evidence, not proof of isolation.
Certificate issuance can remain pending after activation.
An upstream failure appears against its own route.
The dashboard provides the same checks.

See [maintenance](maintenance.md) for release checks, reviewed upgrades, diagnostics, and local monitoring.

## Operation history and recovery

Ctrl+C requests a stop after the current bounded step.
The dashboard's **Stop after current step** control stops only the selected running operation.
It does not shut down the server or undo completed changes.
The operation panel returns after a page reload.

An SSH disconnect does not prove that the remote command stopped.
Inspect actual state before reviewing another plan.
Package and network changes do not have a complete rollback.

SQLite retains redacted operation records for 30 days.
Use `homelab history --clear` to remove them.
Logs contain timestamps, controller events, step outcomes, exit statuses, and verification results.
They exclude remote stdout and stderr because those streams can contain credentials or device identity.

## Setup recipes

Choose **Export setup** in the dashboard to review and download a recipe.
Choose **Import setup** to upload a TOML recipe or paste its contents.
Uploads have an 8 KiB limit.
Enter a new profile name and the replacement Pi's SSH details.
Review its subnets, exit-node setting, domain, and upstreams before confirming the local save.

```sh
homelab export pi setup.toml
homelab import setup.toml replacement \
  --host raspberrypi.local --user your-user \
  --identity-file '~/.ssh/id_ed25519_raspberrypi'
```

Export uses saved settings and excludes environment overrides.
It refuses to overwrite an existing file.
Import requires a new profile name and displays settings for review.
`--yes` confirms that review in a noninteractive invocation.
Changing a dashboard input invalidates its review.
Concurrent configuration edits require a fresh review.
Import saves local configuration without connecting to or provisioning the target.

Recipes exclude SSH connection details, credentials, and device identity.
They also exclude controller monitoring preferences.
They can contain private network names and addresses.
They are not backups of the OS, certificates, or application data.
