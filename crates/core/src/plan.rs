//! Pure reconciliation: a plan contains bounded actions, never executable user text.
use anyhow::Result;
use homelab_model::{ChangePlan, PlanStep, StepKind};

use crate::controller::{Snapshot, fingerprint};

pub fn build(snapshot: &Snapshot) -> Result<ChangePlan> {
    build_with_policy(snapshot, false)
}

pub fn build_with_policy(snapshot: &Snapshot, reconcile: bool) -> Result<ChangePlan> {
    let profile = &snapshot.profile.effective;
    crate::config::validate_profile(profile)?;
    let report = &snapshot.report;
    let ts = &report.services.tailscale;
    let desired = &profile.tailscale;
    let mut plan = ChangePlan {
        profile: snapshot.profile.name.clone(),
        observed_at: report.observed_at,
        steps: vec![],
        blockers: vec![],
        guidance: vec![],
    };
    if !report.compatible {
        plan.blockers
            .push("Provisioning requires a supported Raspberry Pi OS Lite installation.".into());
    }
    if crate::now().saturating_sub(report.observed_at) > 120 {
        plan.blockers
            .push("This observation expired. Inspect the Pi again.".into());
    }
    if !reconcile
        && profile
            .baseline
            .as_ref()
            .is_some_and(|baseline| fingerprint(report).ok().as_ref() != Some(baseline))
    {
        plan.blockers.push("Observed settings differ from the saved baseline. Review and adopt the current state before changing desired settings.".into());
    }
    let mut add = |kind, description: &str| {
        plan.steps.push(PlanStep {
            kind,
            description: description.into(),
        })
    };
    if desired.enabled {
        if !ts.service.installed {
            add(
                StepKind::InstallTailscale,
                "Install Tailscale from its official signed Debian repository.",
            );
        }
        if ts.service.active != Some(true) || ts.service.enabled != Some(true) {
            add(
                StepKind::StartTailscale,
                "Start tailscaled and enable startup at boot.",
            );
        }
        if (desired.advertise_exit_node || !desired.advertise_routes.is_empty())
            && (report.services.ipv4_forwarding != Some(true)
                || report.services.ipv6_forwarding != Some(true)
                || report.services.persistent_forwarding != Some(true))
        {
            add(
                StepKind::EnableForwarding,
                "Enable persistent IPv4 and IPv6 forwarding, preserving a recovery copy.",
            );
        }
        let observed = ts.configured.as_ref().or(ts.desired.as_ref());
        let deferred =
            ts.service.installed && observed.is_none() && ts.service.active != Some(true);
        if !deferred
            && observed.is_none_or(|observed| {
                let mut routes = observed.advertise_routes.clone();
                let mut wanted = desired.advertise_routes.clone();
                routes.sort();
                wanted.sort();
                routes != wanted || observed.advertise_exit_node != desired.advertise_exit_node
            })
        {
            add(
                StepKind::ConfigureTailscale,
                "Set only advertised subnet routes and exit-node advertising; retain other Tailscale preferences.",
            );
        }
        if !deferred && ts.backend.as_deref() != Some("Running") {
            add(
                StepKind::AuthenticateTailscale,
                "Request Tailscale startup or authentication. Complete sign-in in your browser if requested.",
            );
        }
        if ts.service.installed && observed.is_none() && ts.service.active == Some(true) {
            plan.blockers.push("Tailscale preferences are unavailable or contain unsupported routes. Inspect and resolve the conflict first.".into());
        }
        if deferred {
            plan.guidance.push("Start the existing daemon, then inspect its preferences before reviewing advertising or authentication changes.".into());
        }
        if desired.advertise_exit_node || !desired.advertise_routes.is_empty() {
            plan.guidance.push("Approve subnet routes and exit-node use at https://login.tailscale.com/admin/machines. Verify access from another network.".into());
        }
        plan.guidance.push(
            "Review device key expiry in the Tailscale admin console for unattended operation."
                .into(),
        );
    } else if ts.service.installed
        && (ts.service.active != Some(false) || ts.service.enabled != Some(false))
    {
        add(
            StepKind::StopTailscale,
            "Stop Tailscale and disable startup. Retain its identity and preferences.",
        );
        plan.guidance.push(
            "Disabling Tailscale can disconnect SSH. Use a direct LAN connection for this change."
                .into(),
        );
        if report.services.caddy.service.active == Some(true)
            && !profile.caddy.as_ref().is_some_and(|c| !c.enabled)
        {
            plan.blockers
                .push("Disable Caddy before stopping its Tailscale dependency.".into());
        }
    }
    if !reconcile && profile.baseline.is_none() && ts.service.installed && !plan.steps.is_empty() {
        plan.blockers.push("Adopt the existing Tailscale settings before modifying this installation, then edit the desired configuration.".into());
    }
    if reconcile {
        plan.guidance.push("You acknowledged existing settings and baseline drift. This plan replaces only the displayed managed settings after a fresh state check.".into());
    }
    caddy_plan(snapshot, &mut plan, reconcile)?;
    Ok(plan)
}

fn caddy_plan(snapshot: &Snapshot, plan: &mut ChangePlan, reconcile: bool) -> Result<()> {
    use crate::{caddy, controller::digest};
    let Some(desired) = &snapshot.profile.effective.caddy else {
        return Ok(());
    };
    let observed = &snapshot.report.services.caddy;
    if !desired.enabled {
        if observed.service.installed
            && (observed.service.active != Some(false) || observed.service.enabled != Some(false))
        {
            plan.steps.insert(0, PlanStep { kind:StepKind::StopCaddy, description:"Stop Caddy and disable startup; retain configuration, credentials, and certificates.".into() });
        }
        return Ok(());
    }
    if snapshot.report.services.tailscale.backend.as_deref() != Some("Running") {
        plan.guidance.push("Caddy activation is deferred until Tailscale is authenticated. Complete the Tailscale steps, inspect, and review a new plan.".into());
        return Ok(());
    }
    let address = match caddy::address(&snapshot.report.services.tailscale.addresses) {
        Ok(address) => address,
        Err(_) => {
            plan.blockers
                .push("Caddy needs an observed Tailscale IPv4 address.".into());
            return Ok(());
        }
    };
    if observed.custom_dropins {
        plan.blockers.push("Caddy has custom systemd drop-ins. Review and remove those overrides before Homelab can manage its service.".into());
    }
    if observed.service.installed
        && observed.configured.is_none()
        && !observed.incomplete_installation
    {
        plan.blockers.push("The existing Caddy configuration cannot be represented. It will be preserved; resolve its reported adoption conflict first.".into());
        return Ok(());
    }
    let start = plan.steps.len();
    let unit_hash = digest(caddy::UNIT.as_bytes());
    if !observed.service.installed
        || !observed.cloudflare_module
        || observed.unit_hash.as_ref() != Some(&unit_hash)
    {
        plan.steps.push(PlanStep { kind:StepKind::InstallCaddy, description:"Install official Caddy service support and a pinned Cloudflare-enabled build, or preserve an existing compatible custom binary outside package ownership.".into() });
    }
    if observed.credential_file_present != Some(true) {
        plan.steps.push(PlanStep { kind:StepKind::StoreCertificateCredential, description:"Transfer the supplied Cloudflare token to a root-only file for unattended certificate renewal.".into() });
    }
    if observed.config_hash.as_ref()
        != Some(&digest(caddy::render(desired, address)?.trim().as_bytes()))
        || observed.unit_hash.as_ref() != Some(&unit_hash)
        || observed.service.active != Some(true)
        || observed.service.enabled != Some(true)
    {
        plan.steps.push(PlanStep { kind:StepKind::ConfigureCaddy, description:"Validate and activate the private wildcard Caddyfile and boot service; retain recovery copies and restore them after activation failure.".into() });
    }
    if plan.steps.len() > start
        && observed.service.installed
        && !observed.incomplete_installation
        && snapshot.profile.effective.baseline.is_none()
        && !reconcile
    {
        plan.blockers.push("Adopt the compatible Caddy configuration before changing desired settings, or explicitly acknowledge the observed state.".into());
    }
    plan.guidance.push(format!("Create DNS-only A records for *.{} pointing to {address}. Each service name must resolve to this address; do not enable Cloudflare proxying.", desired.service_domain));
    plan.guidance.push("The Cloudflare token needs DNS Edit and Zone Read for the selected zone. Certificate issuance and each upstream's health are checked separately.".into());
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use homelab_model::*;

    pub fn snapshot() -> Snapshot {
        let profile: Profile =
            toml::from_str::<Settings>(include_str!("../../../examples/homelab.toml"))
                .unwrap()
                .profiles
                .remove("pi")
                .unwrap();
        let report: Inspection = serde_json::from_value(serde_json::json!({
            "observed_at":crate::now(), "hostname":"pi", "model":"Raspberry Pi 4",
            "architecture":"aarch64", "os_id":"debian", "os_version":"13", "pi_os":true,
            "compatible":true, "incompatible":[], "uptime_seconds":null, "load":null,
            "memory":null, "disk":null, "temperature_c":null, "throttled":null,
            "cpu_percent":null, "services":Services::default(), "warnings":[]
        }))
        .unwrap();
        Snapshot {
            saved: profile.clone(),
            profile: ProfileView {
                name: "pi".into(),
                effective: profile,
                overrides: vec![],
            },
            report,
        }
    }

    #[test]
    fn fresh_install_and_second_apply_converge() {
        let mut snapshot = snapshot();
        snapshot.profile.effective.caddy = None;
        let plan = build(&snapshot).unwrap();
        assert!(plan.blockers.is_empty());
        assert_eq!(
            plan.steps.iter().map(|step| &step.kind).collect::<Vec<_>>(),
            [
                &StepKind::InstallTailscale,
                &StepKind::StartTailscale,
                &StepKind::ConfigureTailscale,
                &StepKind::AuthenticateTailscale
            ]
        );
        let ts = &mut snapshot.report.services.tailscale;
        ts.service = ServiceState {
            installed: true,
            active: Some(true),
            enabled: Some(true),
            version: None,
        };
        ts.configured = Some(snapshot.profile.effective.tailscale.clone());
        ts.desired = ts.configured.clone();
        ts.backend = Some("Running".into());
        let plan = build(&snapshot).unwrap();
        assert!(plan.steps.is_empty() && plan.blockers.is_empty());
    }

    #[test]
    fn protects_existing_settings_and_checks_persistent_forwarding() {
        let mut snapshot = snapshot();
        snapshot.profile.effective.caddy = None;
        snapshot.report.services.tailscale.service.installed = true;
        assert!(!build(&snapshot).unwrap().blockers.is_empty());
        snapshot.profile.effective.baseline = Some(fingerprint(&snapshot.report).unwrap());
        snapshot.profile.effective.tailscale.advertise_exit_node = true;
        snapshot.report.services.ipv4_forwarding = Some(true);
        snapshot.report.services.ipv6_forwarding = Some(true);
        snapshot.profile.effective.baseline = Some(fingerprint(&snapshot.report).unwrap());
        let plan = build(&snapshot).unwrap();
        assert!(
            plan.steps
                .iter()
                .any(|step| step.kind == StepKind::EnableForwarding)
        );
        snapshot.report.services.tailscale.service.enabled = Some(true);
        assert!(
            build(&snapshot)
                .unwrap()
                .blockers
                .iter()
                .any(|b| b.contains("baseline"))
        );
        snapshot.report.compatible = false;
        assert!(
            build(&snapshot)
                .unwrap()
                .blockers
                .iter()
                .any(|b| b.contains("supported"))
        );
    }

    #[test]
    fn caddy_requires_authentication_preserves_custom_configs_and_converges() {
        let mut snapshot = snapshot();
        let config = crate::caddy::adopt(
            include_str!("../tests/fixtures/Caddyfile"),
            "100.64.0.10",
            true,
        )
        .unwrap();
        snapshot.profile.effective.caddy = Some(config.clone());
        let plan = build(&snapshot).unwrap();
        assert!(
            !plan
                .steps
                .iter()
                .any(|s| s.kind == StepKind::ConfigureCaddy)
        );
        snapshot.report.services.tailscale.backend = Some("Running".into());
        snapshot.report.services.tailscale.addresses = vec!["100.64.0.10".into()];
        let plan = build(&snapshot).unwrap();
        assert!(
            plan.steps
                .iter()
                .any(|s| s.kind == StepKind::StoreCertificateCredential)
        );
        assert!(
            plan.steps
                .iter()
                .any(|s| s.kind == StepKind::ConfigureCaddy)
        );
        snapshot.report.services.caddy.service.installed = true;
        assert!(
            build_with_policy(&snapshot, true)
                .unwrap()
                .blockers
                .iter()
                .any(|b| b.contains("preserved"))
        );
        snapshot.report.services.caddy = CaddyState {
            service: ServiceState {
                installed: true,
                active: Some(true),
                enabled: Some(true),
                version: None,
            },
            configured: Some(config.clone()),
            desired: Some(config.clone()),
            config_hash: Some(crate::controller::digest(
                crate::caddy::render(&config, "100.64.0.10")
                    .unwrap()
                    .trim()
                    .as_bytes(),
            )),
            unit_hash: Some(crate::controller::digest(crate::caddy::UNIT.as_bytes())),
            credential_file_present: Some(true),
            cloudflare_module: true,
            ..Default::default()
        };
        let plan = build(&snapshot).unwrap();
        assert!(!plan.steps.iter().any(|s| matches!(
            s.kind,
            StepKind::InstallCaddy
                | StepKind::ConfigureCaddy
                | StepKind::StoreCertificateCredential
        )));
        snapshot.profile.effective.caddy.as_mut().unwrap().enabled = false;
        assert_eq!(build(&snapshot).unwrap().steps[0].kind, StepKind::StopCaddy);
    }

    #[test]
    fn stopped_daemon_is_inspected_before_overwriting_unknown_preferences() {
        let mut snapshot = snapshot();
        snapshot.profile.effective.caddy = None;
        snapshot.report.services.tailscale.service.installed = true;
        snapshot.report.services.tailscale.service.active = Some(false);
        let plan = build_with_policy(&snapshot, true).unwrap();
        assert_eq!(plan.steps.len(), 1);
        assert_eq!(plan.steps[0].kind, StepKind::StartTailscale);
    }
}
