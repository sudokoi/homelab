//! Explicitly update the controller without reading profiles or connecting to a Pi.
use std::{fs, process::Command};

use anyhow::{Context, Result, ensure};
use semver::Version;

const CHANNEL: &str =
    "https://raw.githubusercontent.com/sudokoi/homelab/release-channels/stable.txt";
const INSTALLER: &str = include_str!("../../../scripts/install-homelab.sh");

fn latest() -> Result<Version> {
    let output = Command::new("curl")
        .args([
            "-q",
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--tlsv1.2",
            "--connect-timeout",
            "15",
            "--max-time",
            "30",
            "--retry",
            "2",
            "--max-filesize",
            "256",
            CHANNEL,
        ])
        .output()
        .context("Cannot run curl to check the stable release channel.")?;
    ensure!(
        output.status.success(),
        "Cannot read the stable release channel. {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    let text = std::str::from_utf8(&output.stdout)?.trim();
    let version = Version::parse(text).context("No valid stable Homelab release is available.")?;
    ensure!(
        version.pre.is_empty() && version.build.is_empty(),
        "Invalid stable release version."
    );
    Ok(version)
}

pub fn run() -> Result<()> {
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    let latest = latest()?;
    if latest.cmp_precedence(&current).is_le() {
        println!("Homelab {current} is already up to date (latest stable: {latest}).");
        return Ok(());
    }

    let exe = std::env::current_exe()?.canonicalize()?;
    let parent = exe
        .parent()
        .context("Cannot locate the Homelab installation directory.")?;
    let original = fs::File::open(&exe)?;
    original
        .try_lock()
        .context("Cannot lock the executable. Another upgrade may be running.")?;
    let stage = tempfile::Builder::new()
        .prefix(".homelab-upgrade-")
        .tempdir_in(parent)
        .with_context(|| {
            format!(
                "Cannot stage the upgrade in {}. Check directory permissions.",
                parent.display()
            )
        })?;
    println!("Upgrading Homelab {current} → {latest}…");
    // Run the bundled installer, never a downloaded script. Pin the checked
    // version and stage beside the executable so the final rename is atomic.
    let output = Command::new("/bin/sh")
        .args(["-c", INSTALLER])
        .env("HOMELAB_CHANNEL", "stable")
        .env("HOMELAB_VERSION", latest.to_string())
        .env("HOMELAB_INSTALL_DIR", stage.path())
        .output()
        .context("Cannot start the bundled installer.")?;
    ensure!(
        output.status.success(),
        "Upgrade failed. Kept Homelab {current}. {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let old = original.metadata()?;
        let live = fs::symlink_metadata(&exe)?;
        ensure!(
            (old.dev(), old.ino()) == (live.dev(), live.ino()),
            "The installed executable changed during the upgrade. Retry."
        );
    }
    fs::rename(stage.path().join("homelab"), &exe)
        .with_context(|| format!("Cannot replace {}.", exe.display()))?;
    println!(
        "Installed Homelab {latest} at {}. Restart any running `homelab serve` to use it.",
        exe.display()
    );
    Ok(())
}
