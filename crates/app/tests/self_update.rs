#![cfg(unix)]

use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn script(path: &Path, body: &str) {
    fs::write(path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn upgrade_and_update_replace_only_the_invoked_controller_after_validation() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let exe = root.join("installed controller");
    let link = root.join("homelab");
    fs::copy(env!("CARGO_BIN_EXE_homelab"), &exe).unwrap();
    std::os::unix::fs::symlink(&exe, &link).unwrap();
    let config = root.join("config.toml");
    fs::write(&config, "invalid configuration").unwrap();
    let run = |args: &[&str], version: &str| {
        Command::new(&link)
            .arg("--config")
            .arg(&config)
            .args(args)
            .env(
                "PATH",
                format!("{}:/usr/bin:/bin:/usr/sbin", root.display()),
            )
            .env("FIXTURE", root)
            .env("STABLE", version)
            .env("HOMELAB_CHANNEL", "preview")
            .env("HOMELAB_VERSION", "0.0.1")
            .env("HOMELAB_INSTALL_DIR", root.join("wrong destination"))
            .output()
            .unwrap()
    };
    script(
        &root.join("uname"),
        "case $1 in -m) echo aarch64;; -s) echo Linux;; esac",
    );
    script(&root.join("getconf"), "echo 'glibc 2.39'");
    script(
        &root.join("curl"),
        r#"
while [ "$#" -gt 0 ]; do
    case "$1" in
        --output) output=$2; shift ;;
        https://raw.githubusercontent.com/sudokoi/homelab/release-channels/stable.txt)
            echo "$STABLE"; exit 0 ;;
        https://github.com/sudokoi/homelab/releases/download/v99.0.0/*)
            cp "$FIXTURE/${1##*/}" "$output"; exit 0 ;;
    esac
    shift
done
exit 22"#,
    );

    for version in [env!("CARGO_PKG_VERSION"), "0.0.1"] {
        let out = run(&["update"], version);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(String::from_utf8_lossy(&out.stdout).contains("already up to date"));
    }
    assert!(!run(&["upgrade"], "99.0.0-rc.1").status.success());
    assert_eq!(
        run(&["upgrade", "--caddy"], "99.0.0").status.code(),
        Some(2)
    );

    let name = "homelab-99.0.0-aarch64-unknown-linux-gnu";
    let archive = format!("{name}.tar.gz");
    fs::create_dir(root.join(name)).unwrap();
    script(&root.join(name).join("homelab"), "echo 'homelab 99.0.0'");
    assert!(
        Command::new("tar")
            .current_dir(root)
            .args(["-czf", &archive, &format!("{name}/homelab")])
            .status()
            .unwrap()
            .success()
    );
    let sums = root.join("SHA256SUMS");
    fs::write(&sums, format!("{}  {archive}\n", "0".repeat(64))).unwrap();
    let failed = run(&["upgrade"], "99.0.0");
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("Checksum mismatch"));
    let hash = homelab_core::controller::digest(&fs::read(root.join(&archive)).unwrap());
    fs::write(&sums, format!("{hash}  {archive}\n")).unwrap();
    let upgraded = run(&["update"], "99.0.0");
    assert!(
        upgraded.status.success(),
        "{}",
        String::from_utf8_lossy(&upgraded.stderr)
    );
    assert!(link.is_symlink());
    assert_eq!(
        Command::new(&link)
            .arg("--version")
            .output()
            .unwrap()
            .stdout,
        b"homelab 99.0.0\n"
    );
    assert_eq!(fs::read_to_string(config).unwrap(), "invalid configuration");
    assert!(!root.join("wrong destination").exists());
}
