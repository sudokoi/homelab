# homelab

## 0.3.3

### Patch Changes

- [`e65ea50`](https://github.com/sudokoi/homelab/commit/e65ea502d3a7736d51217f980d8fa8d1c99040fc) Thanks [@sudokoi](https://github.com/sudokoi)! - `homelab upgrade` with a Pi profile now exits successfully when all selected services are current or newer than stable, even with `--apply`. The CLI and dashboard still check for configuration drift before upgrading a service.

- [`1ec8c55`](https://github.com/sudokoi/homelab/commit/1ec8c5583da1f79d4f4af716f3dc7201ce2f1723) Thanks [@sudokoi](https://github.com/sudokoi)! - `homelab serve` now opens `http://homelab.localhost:8080` and chooses a free port if 8080 is busy. If your browser cannot resolve `homelab.localhost`, run `homelab serve --use-ip` to open the dashboard at `127.0.0.1` instead.

## 0.3.2

### Patch Changes

- [`6b8f74c`](https://github.com/sudokoi/homelab/commit/6b8f74c4b3214fa94ec65b675cce28a86666851d) Thanks [@sudokoi](https://github.com/sudokoi)! - Run `homelab upgrade` or `homelab update` to install the latest stable controller in place. The command skips current or newer installations and verifies the download before replacing the executable.

## 0.3.1

### Patch Changes

- [`3b0080b`](https://github.com/sudokoi/homelab/commit/3b0080be0da3a25b51c75eb8904db0eb42315db0) Thanks [@sudokoi](https://github.com/sudokoi)! - Add an optional read-only Pi monitor that shows live resource usage, service status, and up to 30 days of history over private HTTPS, even when the controller is offline. Install, upgrade, or remove it from the Services page or the CLI.

## 0.3.0

### Minor Changes

- [#3](https://github.com/sudokoi/homelab/pull/3) [`7ce5b3c`](https://github.com/sudokoi/homelab/commit/7ce5b3c38c61302c6f3a0813f010bb2429859d61) Thanks [@sudokoi](https://github.com/sudokoi)! - Open a live Pi overview with service status, health samples and operation history.
  Create and edit profiles, import and export setup recipes, and review TOML
  changes in Profiles. Recover from conflicting edits without reloading the page.
  Review adoption, configuration changes and service upgrades in Changes.
  Check web services and track or stop running operations from the dashboard.
  Receive controller updates automatically and reuse fresh observations across tabs.
  Explore health trends, run diagnostics, review alerts and check controller releases.
  The executable now embeds only the Svelte dashboard. Source builds no longer require Trunk or a WebAssembly target.

## 0.2.0

### Minor Changes

- [`4a30b3f`](https://github.com/sudokoi/homelab/commit/4a30b3f0bedfe79d64c84a101594a9d95429302d) Thanks [@sudokoi](https://github.com/sudokoi)! - Add static-response Caddy adoption, reviewed exact-version service upgrades, guided diagnostics, and optional local monitoring with health history and browser alerts.

- [`8e5e6de`](https://github.com/sudokoi/homelab/commit/8e5e6dec858252c8bdd16856215ac5e49b0e4af2) Thanks [@sudokoi](https://github.com/sudokoi)! - Add a standalone Raspberry Pi controller with an authenticated browser dashboard, SSH inspection and adoption, reviewed Tailscale and private Caddy provisioning, setup recipes, and recoverable operation history.
  
  Publish native macOS and Linux executables for ARM64 and x86-64. Fresh-Pi boot, provisioning, and certificate-renewal verification remain pending; the initial release is a preview.

### Patch Changes

- [`a36da25`](https://github.com/sudokoi/homelab/commit/a36da2560e2b66120d282e110462d8d34dd51ff9) Thanks [@sudokoi](https://github.com/sudokoi)! - Resolve the installer version from automatically maintained stable and preview release channels, while retaining explicit version selection.

- [`a9abed6`](https://github.com/sudokoi/homelab/commit/a9abed6f09657e4338cb9aba4d58b2d7066fdaae) Thanks [@sudokoi](https://github.com/sudokoi)! - Add a single-command installer with platform detection, release checksum verification, and user-local installation.

- [`b1e8545`](https://github.com/sudokoi/homelab/commit/b1e8545399f3e79583e524cd84ecaaf5d61238cd) Thanks [@sudokoi](https://github.com/sudokoi)! - Display the Changesets-managed application version in the bundled dashboard.

- [`f30c128`](https://github.com/sudokoi/homelab/commit/f30c1282213a6591c669917b582353966d7bf8e8) Thanks [@sudokoi](https://github.com/sudokoi)! - Check upgrade disk space, package locks, required tools, and the observed SSH connection before review and again before execution.
