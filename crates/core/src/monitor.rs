use std::{path::PathBuf, time::Duration};

use anyhow::{Context, Result, ensure};
use homelab_model::CaddyConfig;
use serde::{Deserialize, Serialize};

use crate::{
    config,
    controller::{Controller, Snapshot, digest, fingerprint},
    inspect,
    ssh::{AccessError, Credentials, HostTrust, Session},
};

const SCRIPT: &str = include_str!("provision/monitor.sh");
const UNIT: &str = include_str!("provision/monitor.service");
const UPSTREAM: &str = "http://127.0.0.1:9100";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Install,
    Upgrade,
    Uninstall,
    Status,
}

#[derive(Serialize)]
pub struct Review {
    pub action: Action,
    pub host: String,
    pub sha256: Option<String>,
    pub revision: String,
}

fn route(host: &str, config: &CaddyConfig) -> Result<()> {
    config::validate_caddy(config)?;
    ensure!(
        config.enabled
            && config.routes.iter().any(|r| {
                format!("{}.{}", r.name, config.service_domain) == host
                    && r.upstream == UPSTREAM
                    && r.response.is_none()
            }),
        "Configure and apply a private Caddy route for the SSH hostname to {UPSTREAM} first."
    );
    Ok(())
}

fn binary() -> Result<Vec<u8>> {
    let path = std::env::var_os("HOMELAB_MONITOR_BINARY").map(PathBuf::from)
        .context("Set HOMELAB_MONITOR_BINARY to the trusted ARM64 Linux monitor executable before starting Homelab.")?;
    let bytes = std::fs::read(path).context("Cannot read the monitor executable.")?;
    ensure!(
        bytes.starts_with(b"\x7fELF\x02\x01")
            && bytes.get(18..20) == Some(&[183, 0])
            && bytes.len() <= 32 * 1024 * 1024,
        "Expected an ARM64 Linux executable up to 32 MiB."
    );
    Ok(bytes)
}

pub fn review(snapshot: &Snapshot, action: Action) -> Result<(Review, Vec<u8>)> {
    let profile = &snapshot.profile.effective;
    let report = &snapshot.report;
    ensure!(report.compatible, "The Pi is not compatible.");
    let payload = if matches!(action, Action::Install | Action::Upgrade) {
        route(
            &profile.host,
            profile
                .caddy
                .as_ref()
                .context("Enable private web services first.")?,
        )?;
        route(
            &profile.host,
            report
                .services
                .caddy
                .desired
                .as_ref()
                .context("Apply the private Caddy configuration first.")?,
        )?;
        ensure!(
            report.services.tailscale.backend.as_deref() == Some("Running"),
            "Connect Tailscale first."
        );
        binary()?
    } else {
        Vec::new()
    };
    let sha256 = (!payload.is_empty()).then(|| digest(&payload));
    let revision = digest(&serde_json::to_vec(&(
        action,
        &snapshot.profile,
        report.observed_at,
        fingerprint(report)?,
        &sha256,
    ))?);
    Ok((
        Review {
            action,
            host: profile.host.clone(),
            sha256,
            revision,
        },
        payload,
    ))
}

impl Controller {
    pub async fn monitor(
        &self,
        snapshot: &Snapshot,
        action: Action,
        revision: &str,
        credentials: &Credentials,
        trust: HostTrust,
    ) -> Result<String> {
        let (saved, current) = self.profile(&snapshot.profile.name)?;
        ensure!(
            saved == snapshot.saved && current.effective == snapshot.profile.effective,
            "Profile changed. Review again."
        );
        let (plan, payload) = review(snapshot, action)?;
        ensure!(
            plan.revision == revision,
            "Monitor review changed. Review again."
        );
        let mut session = Session::connect(&current.effective, credentials, trust).await?;
        let deadline = Duration::from_secs(20);
        if action == Action::Status {
            let out = session.execute(
                "systemctl show homelab-monitor.service -p LoadState -p ActiveState -p UnitFileState",
                deadline,
            ).await?;
            ensure!(!out.stdout.is_empty(), "Cannot determine monitor status.");
            return Ok(String::from_utf8(out.stdout)?);
        }
        ensure!(
            session
                .privileged("true", &[], credentials, deadline)
                .await?
                .exit_code
                == 0,
            AccessError::SudoPassword
        );
        let _lock = session.lock_operation(credentials).await?;
        let fresh = inspect::on_session(&mut session).await?;
        ensure!(
            fingerprint(&fresh)? == fingerprint(&snapshot.report)?
                && fresh.compatible
                && (action == Action::Uninstall
                    || fresh.services.tailscale.backend.as_deref() == Some("Running")),
            "The Pi changed. Inspect it and review again."
        );
        let script = format!(
            "action={}\ndigest={}\nservice={}\n{SCRIPT}",
            serde_json::to_string(&action)?,
            plan.sha256.unwrap_or_default(),
            shell_words::quote(&UNIT.replace("@HOST@", &plan.host))
        );
        let out = session
            .privileged(&script, &payload, credentials, Duration::from_secs(180))
            .await?;
        ensure!(
            out.exit_code == 0,
            "Monitor change failed. Check port 9100, existing files, systemd and the monitor journal."
        );
        Ok(if action == Action::Uninstall {
            "Monitor removed. History retained. Remove the unused Caddy route."
        } else {
            "Monitor active. HTTPS access depends on the private route."
        }
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accepts_the_exact_private_route() {
        let mut config:CaddyConfig=serde_json::from_value(serde_json::json!({
            "enabled":true,"service_domain":"home.example.com","routes":[{"name":"pi","upstream":UPSTREAM}]
        })).unwrap();
        assert!(route("pi.home.example.com", &config).is_ok());
        assert!(route("other.home.example.com", &config).is_err());
        config.routes[0].upstream = "http://127.0.0.1:8080".into();
        assert!(route("pi.home.example.com", &config).is_err());
    }
}
