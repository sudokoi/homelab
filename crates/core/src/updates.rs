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
                    "x86_64-apple-darwin",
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
        let mut reviewed = self.plan(snapshot, false)?;
        if !reviewed.view.steps.is_empty() {
            reviewed
                .view
                .blockers
                .push("Reconcile the configuration before upgrading services.".into());
        }
        reviewed.view.steps.clear();
        let profile = &snapshot.profile.effective;
        let observed = &snapshot.report.services;
        if profile.baseline.is_none() {
            reviewed
                .view
                .blockers
                .push("Adopt the current setup before upgrading services.".into());
        }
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
            if current.active != Some(true) || current.enabled != Some(true) {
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
                reviewed.view.guidance.push(format!(
                    "{name} {current} is already at or above the available stable version."
                ));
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
        if caddy
            && (profile.caddy.as_ref().is_none_or(|c| !c.enabled)
                || observed.caddy.custom_dropins
                || observed.caddy.unit_hash.as_ref()
                    != Some(&crate::controller::digest(crate::caddy::UNIT.as_bytes()))
                || !observed.caddy.cloudflare_module)
        {
            reviewed.view.blockers.push("Caddy upgrades require the managed service unit, a supported configuration, and the Cloudflare module.".into());
        }
        reviewed.view.guidance.push("Use LAN SSH for upgrades. Restarting Tailscale can interrupt the current connection. Inspect again if the result is uncertain.".into());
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
    fn upgrade_plans_require_convergence_and_freeze_exact_versions() {
        let mut snapshot = crate::plan::tests::snapshot();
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
