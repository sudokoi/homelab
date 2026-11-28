use std::path::PathBuf;

use anyhow::{Context, Result, ensure};
use homelab_model::{AdoptionSelection, Inspection, Profile, ProfileView};
use sha2::{Digest, Sha256};

use crate::{
    config, inspect,
    ssh::{Credentials, HostTrust},
};

pub fn digest(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub fn fingerprint(report: &Inspection) -> Result<String> {
    let services = &report.services;
    let value = serde_json::json!({
        "compatible": report.compatible,
        "tailscale": services.tailscale.desired,
        "tailscale_configured": services.tailscale.configured,
        "tailscale_service": services.tailscale.service,
        "tailscale_conflict": services.tailscale.conflict,
        "addresses": services.tailscale.addresses,
        "caddy": services.caddy.desired,
        "caddy_service": services.caddy.service,
        "caddy_conflict": services.caddy.conflict,
        "caddy_hash": services.caddy.config_hash,
        "caddy_module": services.caddy.cloudflare_module,
        "caddy_configured": services.caddy.configured,
        "caddy_unit": services.caddy.unit_hash,
        "caddy_dropins": services.caddy.custom_dropins,
        "caddy_credential_present": services.caddy.credential_file_present,
        "caddy_incomplete": services.caddy.incomplete_installation,
        "ipv4_forwarding": services.ipv4_forwarding,
        "ipv6_forwarding": services.ipv6_forwarding,
        "persistent_forwarding": services.persistent_forwarding,
    });
    Ok(digest(&serde_json::to_vec(&value)?))
}

#[derive(Clone)]
pub struct Controller {
    pub config_path: PathBuf,
}

#[derive(Clone)]
pub struct Snapshot {
    pub profile: ProfileView,
    pub report: Inspection,
    pub(crate) saved: Profile,
}

impl Controller {
    pub fn profiles(&self) -> Result<Vec<ProfileView>> {
        config::load(&self.config_path)?
            .profiles
            .into_iter()
            .map(|(name, saved)| {
                let (effective, overrides) = config::effective(&saved)?;
                Ok(ProfileView {
                    name,
                    effective,
                    overrides,
                })
            })
            .collect()
    }

    pub fn profile(&self, name: &str) -> Result<(Profile, ProfileView)> {
        let saved = config::load(&self.config_path)?
            .profiles
            .remove(name)
            .context("Unknown profile.")?;
        let (effective, overrides) = config::effective(&saved)?;
        Ok((
            saved,
            ProfileView {
                name: name.into(),
                effective,
                overrides,
            },
        ))
    }

    pub fn snapshot(&self, saved: Profile, profile: ProfileView, report: Inspection) -> Snapshot {
        Snapshot {
            saved,
            profile,
            report,
        }
    }

    pub async fn inspect(
        &self,
        name: &str,
        credentials: &Credentials,
        trust: HostTrust,
    ) -> Result<Snapshot> {
        let (saved, profile) = self.profile(name)?;
        let report = inspect::inspect(&profile.effective, credentials, trust).await?;
        Ok(self.snapshot(saved, profile, report))
    }

    pub async fn adopt(
        &self,
        snapshot: &Snapshot,
        selection: &AdoptionSelection,
        credentials: &Credentials,
        trust: HostTrust,
    ) -> Result<()> {
        self.proposed(snapshot, selection)?;
        let (saved, current) = self.profile(&snapshot.profile.name)?;
        ensure!(
            saved == snapshot.saved && current.effective == snapshot.profile.effective,
            "The profile changed. Inspect it again before adoption."
        );
        let fresh = inspect::inspect(&current.effective, credentials, trust).await?;
        self.commit_adoption(snapshot, selection, &fresh)
    }

    pub fn proposed(&self, snapshot: &Snapshot, selection: &AdoptionSelection) -> Result<Profile> {
        ensure!(
            snapshot.report.compatible,
            "Adoption requires a supported Pi."
        );
        ensure!(
            crate::now().saturating_sub(snapshot.report.observed_at) <= 120,
            "This observation is stale. Inspect the Pi again."
        );
        ensure!(
            snapshot.profile.overrides.is_empty(),
            "Remove environment overrides before adoption. Adoption must use the saved connection and settings."
        );
        ensure!(
            selection.tailscale || selection.caddy,
            "Select a service to adopt."
        );
        let mut replacement = snapshot.saved.clone();
        let services = &snapshot.report.services;
        if selection.tailscale {
            replacement.tailscale = services.tailscale.desired.clone().context(
                "Tailscale settings cannot be adopted. Resolve the reported conflict first.",
            )?;
        }
        if selection.caddy {
            ensure!(
                services.caddy.conflict.is_none(),
                "Caddy settings cannot be adopted. Resolve the reported conflict first."
            );
            replacement.caddy = services.caddy.desired.clone();
            ensure!(
                !services.caddy.service.installed || replacement.caddy.is_some(),
                "Caddy configuration is unavailable."
            );
        }
        replacement.baseline = Some(fingerprint(&snapshot.report)?);
        config::validate_profile(&replacement)?;
        Ok(replacement)
    }

    fn commit_adoption(
        &self,
        snapshot: &Snapshot,
        selection: &AdoptionSelection,
        fresh: &Inspection,
    ) -> Result<()> {
        let replacement = self.proposed(snapshot, selection)?;
        ensure!(
            fingerprint(&snapshot.report)? == fingerprint(fresh)?,
            "The Pi settings changed after inspection. Review a fresh observation."
        );
        config::replace_profile(
            &self.config_path,
            &snapshot.profile.name,
            &snapshot.saved,
            replacement,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> (tempfile::TempDir, Controller, Snapshot) {
        let dir = tempfile::tempdir().unwrap();
        let config_path = dir.path().join("config.toml");
        let settings: homelab_model::Settings =
            toml::from_str(include_str!("../../../examples/homelab.toml")).unwrap();
        config::save(&config_path, &settings).unwrap();
        let saved = settings.profiles["pi"].clone();
        let report: Inspection = serde_json::from_value(serde_json::json!({
            "observed_at": crate::now(), "hostname":"pi", "model":"Raspberry Pi 4",
            "architecture":"aarch64", "os_id":"debian", "os_version":"13", "pi_os":true,
            "compatible":true, "incompatible":[], "uptime_seconds": 10, "load":null,
            "memory":null, "disk":null, "temperature_c":null, "throttled":null,
            "cpu_percent":null, "services": homelab_model::Services::default(), "warnings":[]
        }))
        .unwrap();
        let controller = Controller { config_path };
        let mut snapshot = controller.snapshot(
            saved.clone(),
            ProfileView {
                name: "pi".into(),
                effective: saved,
                overrides: vec![],
            },
            report,
        );
        snapshot.report.services.tailscale.desired = Some(homelab_model::TailscaleConfig {
            enabled: true,
            advertise_routes: vec!["192.0.2.0/24".into()],
            advertise_exit_node: true,
        });
        snapshot.report.services.caddy.conflict = Some("Custom configuration.".into());
        (dir, controller, snapshot)
    }

    #[test]
    fn adopts_selected_settings_and_records_baseline_without_changing_other_settings() {
        let (_dir, controller, snapshot) = fixture();
        let selection = AdoptionSelection {
            tailscale: true,
            caddy: false,
        };
        controller
            .commit_adoption(&snapshot, &selection, &snapshot.report)
            .unwrap();
        let adopted = config::load(&controller.config_path)
            .unwrap()
            .profiles
            .remove("pi")
            .unwrap();
        assert!(adopted.tailscale.advertise_exit_node);
        assert_eq!(adopted.host, snapshot.saved.host);
        assert_eq!(adopted.caddy, snapshot.saved.caddy);
        assert!(adopted.baseline.is_some());
    }

    #[test]
    fn rejects_remote_drift_profile_edits_overrides_stale_data_and_unsupported_caddy() {
        let (_dir, controller, mut snapshot) = fixture();
        let selection = AdoptionSelection {
            tailscale: true,
            caddy: false,
        };
        let original = std::fs::read(&controller.config_path).unwrap();
        let mut fresh = snapshot.report.clone();
        fresh
            .services
            .tailscale
            .desired
            .as_mut()
            .unwrap()
            .advertise_exit_node = false;
        assert!(
            controller
                .commit_adoption(&snapshot, &selection, &fresh)
                .is_err()
        );
        assert!(
            controller
                .proposed(
                    &snapshot,
                    &AdoptionSelection {
                        tailscale: false,
                        caddy: true
                    }
                )
                .is_err()
        );
        snapshot.profile.overrides.push("host".into());
        assert!(controller.proposed(&snapshot, &selection).is_err());
        snapshot.profile.overrides.clear();
        snapshot.report.observed_at -= 121;
        assert!(controller.proposed(&snapshot, &selection).is_err());
        assert_eq!(std::fs::read(&controller.config_path).unwrap(), original);
        snapshot.report.observed_at = crate::now();
        let mut edited = config::load(&controller.config_path).unwrap();
        edited.profiles.get_mut("pi").unwrap().host = "other.local".into();
        config::save(&controller.config_path, &edited).unwrap();
        assert!(
            controller
                .commit_adoption(&snapshot, &selection, &snapshot.report)
                .is_err()
        );
        assert_eq!(
            config::load(&controller.config_path).unwrap().profiles["pi"].host,
            "other.local"
        );
    }
}
