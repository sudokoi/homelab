//! Read release metadata, then freeze exact versions in an ordinary reviewed operation.
use std::time::Duration;

use anyhow::{Result, ensure};
use homelab_model::*;
use semver::Version;
use serde_json::Value;

use crate::{
    controller::{Controller, Snapshot},
    provision::ReviewedPlan,
};

pub fn version(text: &str) -> Result<Version> {
    let text = text
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_start_matches('v');
    Version::parse(text)
        .map_err(|_| anyhow::anyhow!("The service did not report a supported semantic version."))
}

pub fn stable(text: &str) -> Result<Version> {
    let value = Version::parse(text)?;
    ensure!(
        value.pre.is_empty() && value.build.is_empty() && value.to_string() == text,
        "Service upgrades require an exact stable version."
    );
    Ok(value)
}

pub(crate) fn parse_preflight(
    sections: &std::collections::BTreeMap<&str, &str>,
) -> UpgradePreflight {
    let get = |key| sections.get(key).copied().unwrap_or("");
    let free = |key| {
        get(key)
            .lines()
            .nth(1)?
            .split_whitespace()
            .nth(3)?
            .parse::<u64>()
            .ok()?
            .checked_mul(1024)
    };
    let package_busy = serde_json::from_str::<Value>(get("upgrade_locks"))
        .ok()
        .and_then(|value| {
            let locks = value["locks"].as_array()?;
            let files: Vec<_> = get("upgrade_lock_files").lines().collect();
            if files.len() != 4 {
                return None;
            }
            let mut identities = Vec::new();
            for file in files {
                if file == "absent" {
                    continue;
                }
                let (device, inode) = file.split_once(' ')?;
                let (major, minor) = device.split_once(':')?;
                major.parse::<u64>().ok()?;
                minor.parse::<u64>().ok()?;
                identities.push((device, inode.parse::<u64>().ok()?));
            }
            for lock in locks {
                // Match kernel device/inode identity, even when another user's
                // process hides the path or command name from this SSH account.
                let identity = (lock["maj:min"].as_str()?, lock["inode"].as_u64()?);
                if identities.contains(&identity) {
                    return Some(true);
                }
            }
            Some(false)
        });
    let connection: Vec<_> = get("upgrade_ssh").split_whitespace().collect();
    let ssh_server_address = (connection.len() == 4)
        .then(|| connection[2])
        .and_then(|address| address.parse::<std::net::IpAddr>().ok())
        .map(|address| address.to_string());
    UpgradePreflight {
        apt_free_bytes: free("upgrade_apt"),
        archive_free_bytes: free("upgrade_archives"),
        temporary_free_bytes: free("upgrade_temporary"),
        build_free_bytes: free("upgrade_build"),
        package_busy,
        tools: get("upgrade_tools").lines().map(str::to_owned).collect(),
        ssh_server_address,
    }
}

pub(crate) fn preflight(
    report: &Inspection,
    tailscale: bool,
    caddy: bool,
) -> (Vec<String>, Vec<String>) {
    let mut blockers = Vec::new();
    let mut guidance = Vec::new();
    if !tailscale && !caddy {
        return (blockers, guidance);
    }
    let check = &report.upgrade_preflight;
    for (path, available, minimum) in [
        (
            "/var/lib/apt/lists",
            check.apt_free_bytes,
            512 * 1024 * 1024,
        ),
        (
            "/var/cache/apt/archives",
            check.archive_free_bytes,
            512 * 1024 * 1024,
        ),
        ("/tmp", check.temporary_free_bytes, 512 * 1024 * 1024),
        (
            "/usr/local/bin",
            check.build_free_bytes,
            if caddy { 2 * 1024 * 1024 * 1024 } else { 0 },
        ),
    ] {
        if minimum == 0 {
            continue;
        }
        match available {
            Some(bytes) if bytes >= minimum => {}
            Some(_) => blockers.push(format!(
                "Free at least {} MiB on the filesystem containing {path} before upgrading.",
                minimum / 1024 / 1024
            )),
            None => blockers.push(format!(
                "Cannot measure free space for {path}. Check filesystem access and inspect again."
            )),
        }
    }
    match check.package_busy {
        Some(false) => {},
        Some(true) => blockers.push("APT or dpkg holds a package lock. Wait for that operation to finish, then inspect again. Do not delete lock files.".into()),
        None => blockers.push("Cannot determine package lock state. Check lslocks availability and process visibility, then inspect again.".into()),
    }
    for tool in [
        "apt-get",
        "dpkg-query",
        "curl",
        "tar",
        "systemctl",
        "systemd-run",
    ] {
        if tool == "systemd-run" && !caddy {
            continue;
        }
        if !check.tools.iter().any(|found| found == tool) {
            blockers.push(format!(
                "Required upgrade tool {tool} is unavailable. Install it and inspect again."
            ));
        }
    }
    if caddy && !check.tools.iter().any(|tool| tool == "go") {
        guidance.push("Go is not installed. The reviewed Caddy upgrade installs golang-go before building the candidate.".into());
    }
    let address = check
        .ssh_server_address
        .as_deref()
        .and_then(|address| address.parse::<std::net::IpAddr>().ok());
    let is_tailscale = |address: std::net::IpAddr| match address {
        std::net::IpAddr::V4(ip) => (u32::from(ip) & 0xffc0_0000) == 0x6440_0000,
        std::net::IpAddr::V6(ip) => ip
            .to_ipv4_mapped()
            .map(|ip| (u32::from(ip) & 0xffc0_0000) == 0x6440_0000)
            .unwrap_or_else(|| ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0]),
    };
    match address {
        Some(address) if is_tailscale(address) && tailscale => blockers.push("This SSH session uses a Tailscale address. Select the Pi's LAN address and inspect again before upgrading Tailscale.".into()),
        Some(address) => guidance.push(format!("SSH server address: {address}. Confirm an independent LAN path; a subnet router or tunnel can still depend on Tailscale.")),
        None if tailscale => blockers.push("Cannot determine the SSH server address. Use LAN SSH and inspect again before upgrading Tailscale.".into()),
        None => guidance.push("SSH connection type is unknown. Confirm a reliable connection before upgrading Caddy.".into()),
    }
    guidance.push("Preflight is a point-in-time check. Package tools enforce their own locks; available disk space can change during an upgrade.".into());
    (blockers, guidance)
}

async fn json(client: &reqwest::Client, url: &str) -> Result<Value> {
    let mut response = client.get(url).send().await?.error_for_status()?;
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        ensure!(
            bytes.len() + chunk.len() <= 2 * 1024 * 1024,
            "Release metadata exceeds the size limit."
        );
        bytes.extend_from_slice(&chunk);
    }
    Ok(serde_json::from_slice(&bytes)?)
}

fn github_releases(value: &Value, repo: &str, previews: bool) -> Result<Option<AvailableUpdate>> {
    let releases = value
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("Invalid release metadata."))?;
    let mut candidates = Vec::new();
    for release in releases {
        if release["draft"].as_bool() != Some(false) {
            continue;
        }
        let preview = release["prerelease"].as_bool().unwrap_or(true);
        if preview && !previews {
            continue;
        }
        let Some(tag) = release["tag_name"]
            .as_str()
            .and_then(|tag| tag.strip_prefix('v'))
        else {
            continue;
        };
        let Ok(parsed) = Version::parse(tag) else {
            continue;
        };
        if !parsed.build.is_empty() || (!previews && !parsed.pre.is_empty()) {
            continue;
        }
        // The controller installer requires archives for each supported controller.
        if repo == "sudokoi/homelab" {
            let assets = release["assets"].as_array().cloned().unwrap_or_default();
            let names: Vec<_> = assets.iter().filter_map(|a| a["name"].as_str()).collect();
            if !names.contains(&"SHA256SUMS")
                || [
                    "aarch64-apple-darwin",
                    "aarch64-unknown-linux-gnu",
                    "x86_64-unknown-linux-gnu",
                ]
                .iter()
                .any(|target| !names.contains(&format!("homelab-{tag}-{target}.tar.gz").as_str()))
            {
                continue;
            }
        }
        candidates.push((
            parsed,
            AvailableUpdate {
                version: tag.into(),
                url: format!("https://github.com/{repo}/releases/tag/v{tag}"),
                preview,
            },
        ));
    }
    Ok(candidates
        .into_iter()
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, value)| value))
}

pub async fn check(previews: bool) -> Result<UpdateCatalog> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .user_agent("homelab-release-check")
        .build()?;
    let (homelab, tailscale, caddy) = tokio::join!(
        json(
            &client,
            "https://api.github.com/repos/sudokoi/homelab/releases?per_page=100"
        ),
        json(&client, "https://pkgs.tailscale.com/stable/?mode=json"),
        json(
            &client,
            "https://api.github.com/repos/caddyserver/caddy/releases/latest"
        ),
    );
    let homelab = homelab.and_then(|v| github_releases(&v, "sudokoi/homelab", previews));
    let caddy =
        caddy.and_then(|v| github_releases(&Value::Array(vec![v]), "caddyserver/caddy", false));
    let tailscale = tailscale.and_then(|v| {
        let value = v["Version"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("Missing Tailscale version."))?;
        stable(value)?;
        Ok(Some(AvailableUpdate {
            version: value.into(),
            url: "https://tailscale.com/changelog".into(),
            preview: false,
        }))
    });
    let mut catalog = UpdateCatalog {
        checked_at: crate::now(),
        current: env!("CARGO_PKG_VERSION").into(),
        homelab: None,
        tailscale: None,
        caddy: None,
        errors: vec![],
    };
    for (name, result, target) in [
        ("Homelab", homelab, &mut catalog.homelab),
        ("Tailscale", tailscale, &mut catalog.tailscale),
        ("Caddy", caddy, &mut catalog.caddy),
    ] {
        match result {
            Ok(value) => *target = value,
            Err(_) => catalog.errors.push(format!("{name} release check failed. Check controller internet access or API rate limits, then retry.")),
        }
    }
    Ok(catalog)
}

impl Controller {
    pub fn upgrade_plan(
        &self,
        snapshot: &Snapshot,
        catalog: &UpdateCatalog,
        tailscale: bool,
        caddy: bool,
    ) -> Result<ReviewedPlan> {
        ensure!(
            tailscale || caddy,
            "Select at least one service to upgrade."
        );
        ensure!(
            crate::now().saturating_sub(catalog.checked_at) <= 120,
            "Update information expired. Check updates again."
        );
        ensure!(
            crate::now().saturating_sub(snapshot.report.observed_at) <= 120,
            "This observation expired. Inspect the Pi again."
        );
        let mut reviewed = ReviewedPlan {
            snapshot: snapshot.clone(),
            view: ChangePlan {
                profile: snapshot.profile.name.clone(),
                observed_at: snapshot.report.observed_at,
                steps: vec![],
                blockers: vec![],
                guidance: vec![],
            },
        };
        let profile = &snapshot.profile.effective;
        let observed = &snapshot.report.services;
        for (selected, name, current, candidate) in [
            (
                tailscale,
                "Tailscale",
                &observed.tailscale.service,
                &catalog.tailscale,
            ),
            (caddy, "Caddy", &observed.caddy.service, &catalog.caddy),
        ] {
            if !selected {
                continue;
            }
            if !current.installed || current.active != Some(true) || current.enabled != Some(true) {
                reviewed.view.blockers.push(format!(
                    "{name} must be installed, running, and enabled before upgrade."
                ));
                continue;
            }
            let Some(candidate) = candidate else {
                reviewed.view.blockers.push(format!(
                    "No verified {name} release information is available."
                ));
                continue;
            };
            let desired = stable(&candidate.version)?;
            let Ok(current) = version(current.version.as_deref().unwrap_or("")) else {
                reviewed
                    .view
                    .blockers
                    .push(format!("Cannot compare the installed {name} version."));
                continue;
            };
            if desired <= current {
                reviewed.view.guidance.push(if desired == current {
                    format!("{name} {current} is up to date.")
                } else {
                    format!("{name} {current} is newer than stable {desired}.")
                });
                continue;
            }
            let kind = if name == "Tailscale" {
                StepKind::UpgradeTailscale {
                    version: candidate.version.clone(),
                }
            } else {
                StepKind::UpgradeCaddy {
                    version: candidate.version.clone(),
                }
            };
            reviewed.view.steps.push(PlanStep {
                kind,
                description: format!(
                    "Upgrade {name} from {current} to {} and restart its service.",
                    candidate.version
                ),
            });
        }
        if reviewed.view.steps.is_empty() {
            return Ok(reviewed);
        }
        let configuration = crate::plan::build(snapshot)?;
        reviewed.view.blockers.extend(configuration.blockers);
        if !configuration.steps.is_empty() {
            reviewed
                .view
                .blockers
                .push("Reconcile the configuration before upgrading services.".into());
        }
        if profile.baseline.is_none() {
            reviewed
                .view
                .blockers
                .push("Adopt the current setup before upgrading services.".into());
        }
        let tailscale = reviewed
            .view
            .steps
            .iter()
            .any(|step| matches!(step.kind, StepKind::UpgradeTailscale { .. }));
        let caddy = reviewed
            .view
            .steps
            .iter()
            .any(|step| matches!(step.kind, StepKind::UpgradeCaddy { .. }));
        if caddy
            && (profile.caddy.as_ref().is_none_or(|c| !c.enabled)
                || observed.caddy.custom_dropins
                || observed.caddy.unit_hash.as_ref()
                    != Some(&crate::controller::digest(crate::caddy::UNIT.as_bytes()))
                || !observed.caddy.cloudflare_module)
        {
            reviewed.view.blockers.push("Caddy upgrades require the managed service unit, a supported configuration, and the Cloudflare module.".into());
        }
        let (blockers, guidance) = preflight(&snapshot.report, tailscale, caddy);
        reviewed.view.blockers.extend(blockers);
        reviewed.view.guidance.extend(guidance);
        if tailscale {
            reviewed.view.guidance.push("Use LAN SSH for upgrades. Restarting Tailscale can interrupt the current connection. Inspect again if the result is uncertain.".into());
        }
        if caddy {
            reviewed.view.guidance.push("Build Caddy with xcaddy v0.4.7 and Cloudflare module v0.2.4. Validate before activation and retain /usr/local/bin/caddy.homelab-previous for recovery.".into());
        }
        Ok(reviewed)
    }
}

pub fn verified(plan: &ChangePlan, report: &Inspection) -> bool {
    plan.steps.iter().all(|step| {
        let (expected, actual) = match &step.kind {
            StepKind::UpgradeTailscale { version } => {
                (version, &report.services.tailscale.service.version)
            }
            StepKind::UpgradeCaddy { version } => (version, &report.services.caddy.service.version),
            _ => return true,
        };
        matches!((version(actual.as_deref().unwrap_or("")), stable(expected)),
            (Ok(actual), Ok(expected)) if actual == expected)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready() -> UpgradePreflight {
        UpgradePreflight {
            apt_free_bytes: Some(4 * 1024 * 1024 * 1024),
            archive_free_bytes: Some(4 * 1024 * 1024 * 1024),
            temporary_free_bytes: Some(4 * 1024 * 1024 * 1024),
            build_free_bytes: Some(4 * 1024 * 1024 * 1024),
            package_busy: Some(false),
            tools: [
                "apt-get",
                "dpkg-query",
                "curl",
                "tar",
                "systemctl",
                "systemd-run",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            ssh_server_address: Some("192.168.1.3".into()),
        }
    }

    #[test]
    fn preflight_blocks_low_space_locks_missing_tools_and_tailscale_connections() {
        let mut report = crate::plan::tests::snapshot().report;
        report.upgrade_preflight = ready();
        assert!(preflight(&report, true, true).0.is_empty());
        assert!(
            preflight(&report, false, true)
                .1
                .iter()
                .any(|line| line.contains("golang-go"))
        );
        for address in [
            "100.64.0.1",
            "100.127.255.254",
            "fd7a:115c:a1e0::1",
            "::ffff:100.64.0.1",
        ] {
            report.upgrade_preflight.ssh_server_address = Some(address.into());
            assert!(
                preflight(&report, true, false)
                    .0
                    .iter()
                    .any(|line| line.contains("Tailscale address"))
            );
            assert!(preflight(&report, false, true).0.is_empty());
        }
        report.upgrade_preflight = ready();
        report.upgrade_preflight.temporary_free_bytes = Some(1);
        report.upgrade_preflight.build_free_bytes = None;
        report.upgrade_preflight.package_busy = Some(true);
        report.upgrade_preflight.tools.clear();
        let blockers = preflight(&report, true, true).0.join("\n");
        for expected in [
            "/tmp",
            "/usr/local/bin",
            "package lock",
            "curl",
            "systemd-run",
        ] {
            assert!(blockers.contains(expected));
        }
        report.upgrade_preflight = Default::default();
        assert!(!preflight(&report, true, true).0.is_empty());
        assert!(preflight(&report, false, false).0.is_empty());
    }

    #[test]
    fn lock_probe_normalizes_empty_success_but_preserves_command_failure() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        let command = directory.path().join("lslocks");
        for (body, expected) in [
            ("exit 0", Some(false)),
            ("printf '{\"locks\":[]}'\nexit 1", None),
        ] {
            std::fs::write(&command, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&command, std::fs::Permissions::from_mode(0o755)).unwrap();
            let script = format!(
                "section() {{ printf '\\n@@%s\\n' \"$1\"; }}\n{}",
                include_str!("inspect/preflight.sh")
            );
            let output = std::process::Command::new("sh")
                .args(["-c", &script])
                .env(
                    "PATH",
                    format!(
                        "{}:{}",
                        directory.path().display(),
                        std::env::var("PATH").unwrap()
                    ),
                )
                .output()
                .unwrap();
            assert!(output.status.success());
            let text = String::from_utf8(output.stdout).unwrap();
            let mut sections: std::collections::BTreeMap<_, _> = text
                .split("\n@@")
                .skip(1)
                .map(|section| section.split_once('\n').unwrap())
                .map(|(name, value)| (name, value.trim()))
                .collect();
            sections.insert("upgrade_lock_files", "absent\nabsent\nabsent\nabsent");
            assert_eq!(parse_preflight(&sections).package_busy, expected);
        }
    }

    #[test]
    fn lock_probe_distinguishes_busy_unknown_and_idle() {
        for (text, expected) in [
            (r#"{"locks":[]}"#, Some(false)),
            (r#"{"locks":[{"maj:min":"179:2","inode":123}]}"#, Some(true)),
            (
                r#"{"locks":[{"maj:min":"179:3","inode":123}]}"#,
                Some(false),
            ),
            (r#"{"locks":[{}]}"#, None),
            ("broken", None),
        ] {
            let sections = std::collections::BTreeMap::from([
                ("upgrade_locks", text),
                ("upgrade_lock_files", "179:2 123\nabsent\nabsent\nabsent"),
            ]);
            assert_eq!(parse_preflight(&sections).package_busy, expected);
        }
    }
    #[test]
    fn metadata_uses_semantic_order_and_filters_previews() {
        let data = serde_json::json!([
            {"draft":false,"prerelease":false,"tag_name":"v2.9.0"},
            {"draft":false,"prerelease":false,"tag_name":"v2.10.0"},
            {"draft":true,"prerelease":false,"tag_name":"v9.0.0"},
            {"draft":false,"prerelease":true,"tag_name":"v3.0.0-rc.1"},
            {"draft":false,"prerelease":false,"tag_name":"v2.1.0;bad"}
        ]);
        assert_eq!(
            github_releases(&data, "caddyserver/caddy", false)
                .unwrap()
                .unwrap()
                .version,
            "2.10.0"
        );
        assert_eq!(
            github_releases(&data, "caddyserver/caddy", true)
                .unwrap()
                .unwrap()
                .version,
            "3.0.0-rc.1"
        );
        assert!(
            github_releases(&data, "sudokoi/homelab", true)
                .unwrap()
                .is_none()
        );
        for invalid in ["1.2.3;id", "1.2.3-rc.1", "1.2.3+custom", "v1.2.3"] {
            assert!(stable(invalid).is_err());
        }
    }

    #[test]
    fn controller_releases_require_apple_silicon_and_both_linux_archives() {
        let mut data = serde_json::json!([{
            "draft": false, "prerelease": false, "tag_name": "v0.4.0",
            "assets": [
                {"name": "SHA256SUMS"},
                {"name": "homelab-0.4.0-aarch64-apple-darwin.tar.gz"},
                {"name": "homelab-0.4.0-aarch64-unknown-linux-gnu.tar.gz"},
                {"name": "homelab-0.4.0-x86_64-unknown-linux-gnu.tar.gz"}
            ]
        }]);
        let latest = |data: &Value| github_releases(data, "sudokoi/homelab", false).unwrap();
        assert_eq!(latest(&data).unwrap().version, "0.4.0");
        data[0]["assets"][1]["name"] = "homelab-0.4.0-x86_64-apple-darwin.tar.gz".into();
        assert!(latest(&data).is_none());
    }

    #[test]
    fn upgrade_plans_require_convergence_and_freeze_exact_versions() {
        let mut snapshot = crate::plan::tests::snapshot();
        snapshot.report.upgrade_preflight = ready();
        snapshot.profile.effective.caddy = None;
        let ts = &mut snapshot.report.services.tailscale;
        ts.service = ServiceState {
            installed: true,
            active: Some(true),
            enabled: Some(true),
            version: Some("1.100.0".into()),
        };
        ts.backend = Some("Running".into());
        ts.desired = Some(snapshot.profile.effective.tailscale.clone());
        ts.configured = ts.desired.clone();
        snapshot.profile.effective.baseline =
            Some(crate::controller::fingerprint(&snapshot.report).unwrap());
        let catalog = UpdateCatalog {
            checked_at: crate::now(),
            current: "0.1.0".into(),
            homelab: None,
            caddy: None,
            errors: vec![],
            tailscale: Some(AvailableUpdate {
                version: "1.104.7".into(),
                url: String::new(),
                preview: false,
            }),
        };
        let controller = Controller {
            config_path: PathBuf::new(),
        };
        let plan = controller
            .upgrade_plan(&snapshot, &catalog, true, false)
            .unwrap();
        assert!(plan.view.blockers.is_empty(), "{:?}", plan.view.blockers);
        assert_eq!(
            plan.view.steps[0].kind,
            StepKind::UpgradeTailscale {
                version: "1.104.7".into()
            }
        );
        assert!(!verified(&plan.view, &snapshot.report));
        snapshot.report.services.tailscale.service.version = Some("1.104.7".into());
        assert!(verified(&plan.view, &snapshot.report));
        let current = controller
            .upgrade_plan(&snapshot, &catalog, true, false)
            .unwrap();
        assert!(current.view.steps.is_empty());
        assert!(current.view.blockers.is_empty());
        assert_eq!(current.view.guidance, ["Tailscale 1.104.7 is up to date."]);
        let mut both = catalog.clone();
        snapshot.report.services.caddy.service = ServiceState {
            installed: true,
            active: Some(true),
            enabled: Some(true),
            version: Some("2.11.9".into()),
        };
        let missing = controller
            .upgrade_plan(&snapshot, &both, true, true)
            .unwrap();
        assert_eq!(
            missing.view.blockers,
            ["No verified Caddy release information is available."]
        );
        both.caddy = Some(AvailableUpdate {
            version: "2.11.8".into(),
            url: String::new(),
            preview: false,
        });
        let current = controller
            .upgrade_plan(&snapshot, &both, true, true)
            .unwrap();
        assert!(current.view.steps.is_empty());
        assert!(current.view.blockers.is_empty());
        assert_eq!(
            current.view.guidance,
            [
                "Tailscale 1.104.7 is up to date.",
                "Caddy 2.11.9 is newer than stable 2.11.8."
            ]
        );
        snapshot.report.services.tailscale.service.version = Some("1.101.0".into());
        assert!(
            !controller
                .upgrade_plan(&snapshot, &catalog, true, false)
                .unwrap()
                .view
                .blockers
                .is_empty()
        );
    }
    use std::path::PathBuf;
}
