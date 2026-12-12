# Versioning and releases

Changesets is the application version source.
The private root `package.json` represents the executable, not an npm library.
All four Rust crates inherit the same version.

## Current release status

Normal version tags such as `v0.3.1` publish stable GitHub releases.
Tags with a prerelease suffix such as `v0.4.0-rc.1` publish GitHub prereleases.
CI and disposable real-systemd checks are required before publication.
The initial release used a manual `v0.1.0` tag without a version bump.
The automatic Changesets version-PR workflow is active for future releases.
Review and merge a version PR to publish its version through the workflow below.

## Install an executable

### Install with one command

```sh
curl -fsSL https://raw.githubusercontent.com/sudokoi/homelab/main/scripts/install-homelab.sh | sh
```

The installer selects the archive for your OS and CPU architecture.
It checks the system requirements and verifies the archive against `SHA256SUMS`.
It checks the executable version before replacing an existing installation.
It installs to `~/.local/bin` without sudo.
It does not change configuration, shell profiles, or Pi settings.

Start the dashboard with `~/.local/bin/homelab serve`.
To use `homelab` in the current shell, add its directory to `PATH`:

```sh
export PATH="$HOME/.local/bin:$PATH"
```

The installer defaults to the latest stable release.
To include prereleases, replace `| sh` with `| HOMELAB_CHANNEL=preview sh`.
The preview channel selects the highest published semantic version, including stable releases.
An unavailable channel fails with an explicit message.
The installer never silently switches from stable to preview.
`HOMELAB_VERSION` overrides channel selection.
Use these environment variables to select a published version or installation directory:

```sh
curl -fsSL https://raw.githubusercontent.com/sudokoi/homelab/main/scripts/install-homelab.sh \
  | HOMELAB_VERSION=0.1.0 HOMELAB_INSTALL_DIR="$HOME/.local/bin" sh
```

Set the variables on the `sh` command, as shown above.
The installation directory must be an absolute path.
Downloads and validation occur before the installer replaces an existing executable.

The repository contains the [installer source](../scripts/install-homelab.sh).
The command reads that source directly from `main`.
There is no separate Gist to synchronize.
Version pointers live on the repository's `release-channels` branch.
The final **Release** job calls **Installer release channels** after publication.
It verifies that the published tag is complete and the channel branch matches the selected versions.
It selects only releases with all three required archives and `SHA256SUMS`.
Run that workflow manually after changing a release's preview status or removing a release.
If the channel job fails, rerun that job or use `gh workflow run release-channels.yml --ref main`.
GitHub can cache the raw channel files for several minutes. Set `HOMELAB_VERSION`
to install a specific published version immediately.
The publisher fast-forwards the channel branch and rejects concurrent conflicting changes.

### Manual installation

Download the archive for your controller and `SHA256SUMS` from
[GitHub Releases](https://github.com/sudokoi/homelab/releases).
Choose `aarch64` for Apple Silicon or Linux ARM64.
Choose `x86_64` for Linux x86-64.
Releases after v0.3.0 do not include an Intel Mac archive.
The minimum controller versions are macOS 15 and Linux with glibc 2.39.

Verify the downloaded archive before extracting it:

```sh
# macOS; use sha256sum on Linux.
shasum -a 256 homelab-*.tar.gz
```

Compare the result with the matching filename in `SHA256SUMS`.
Extract the selected archive with `tar -xzf <archive>`.
Inside the extracted directory:

```sh
./homelab --version
mkdir -p ~/.config/homelab
# Copy only when you do not already have a configuration.
cp -n homelab.example.toml ~/.config/homelab/config.toml
```

Edit the profile's hostname, SSH username, key path, and desired settings.
The managed Pi must run Raspberry Pi OS Lite based on Debian 13, ARM64,
with SSH enabled. Provisioning requires sudo.
Start with `./homelab check`, then `./homelab status pi`.
For an existing setup, inspect and adopt its settings before editing desired settings.
Run `./homelab serve` to open the dashboard.

You can move the executable into a directory on your `PATH`.
The extracted dashboard assets do not need a separate installation.
macOS downloads are not signed or notarized. Use the operating system's
explicit approval flow if Gatekeeper blocks a verified download.

## Normal workflow

1. Run `pnpm install --frozen-lockfile`.
2. Run `pnpm changeset` for a user-visible change.
3. Commit the changeset with the code.
4. Push to `main`, or merge the implementation PR.
5. Review the generated version PR and its CI run.
6. Merge the version PR.

The version command updates the changelog and synchronizes `Cargo.toml` and
the four workspace entries in `Cargo.lock`.
The workflow publishes `v<version>` only when the version changes and no changesets remain.
It checks that an existing tag points to the expected commit.

The tag starts the release workflow. GitHub suppresses automatic events from
`GITHUB_TOKEN` tag pushes, so the version job also dispatches that workflow at
the new tag. A human-created tag triggers the same workflow directly.
This setup needs no long-lived personal access token.
The repository must permit Actions to create pull requests.

## Runner builds

The release workflow runs the shared CI workflow.
It builds the dashboard once and embeds it in three native executables:

- `aarch64-apple-darwin`, on macOS 15.
- `aarch64-unknown-linux-gnu`, on Ubuntu 24.04 ARM.
- `x86_64-unknown-linux-gnu`, on Ubuntu 24.04.

Every runner runs formatting, tests, Clippy, a release build, and executable smoke checks.
Archives contain the executable, MIT license, and placeholder configuration.
The ARM64 Linux runner also builds a static `homelab-monitor-VERSION-aarch64-unknown-linux-musl`
executable. The publish job requires all three archives and the matching monitor.
It includes all four files in `SHA256SUMS`. The controller downloads the monitor
only for installation and upgrades.
The workflow publishes only after CI succeeds.
macOS signing and notarization are not configured.

## Verification boundary

Some real-Pi acceptance checks in
[ADR 0008](decisions/0008-release-and-verification.md) and
[the delivery sequence](decisions/README.md) still need evidence.
See [the verification record](verification.md) for completed and blocked checks.
The package suite models systemd outcomes. The separate real-systemd suite tests
service lifecycle, delayed-address recovery, and interrupted activation in an
isolated container. These checks do not establish Pi boot recovery, external
Tailscale routing, or unattended production certificate renewal.

## Retry

For a failed release build, fix the cause in a new changeset and publish a new version.
Do not move a published tag.
A transient runner failure can be retried with GitHub's rerun control.
To recover a tag whose dispatch was interrupted:

```sh
gh workflow run release.yml --ref vX.Y.Z
```

Use a tag that matches the checked-in application version.
