use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use anyhow::{Result, ensure};
use homelab_model::{ChangePlan, OperationRecord, Progress, StepKind, StepRecord};
use secrecy::ExposeSecret;

use crate::{
    config,
    controller::{Controller, Snapshot, fingerprint},
    history::{self, History},
    inspect, plan,
    ssh::{AccessError, Credentials, HostTrust, Session},
};

#[derive(Clone)]
pub struct ReviewedPlan {
    pub view: ChangePlan,
    pub(crate) snapshot: Snapshot,
}

impl Controller {
    pub fn plan(&self, snapshot: &Snapshot, reconcile: bool) -> Result<ReviewedPlan> {
        Ok(ReviewedPlan {
            view: plan::build_with_policy(snapshot, reconcile)?,
            snapshot: snapshot.clone(),
        })
    }

    /// The caller owns confirmation. Re-inspection and revision checks remain in core.
    pub async fn apply(
        &self,
        reviewed: &ReviewedPlan,
        history: &History,
        credentials: &Credentials,
        trust: HostTrust,
        stop: Arc<AtomicBool>,
    ) -> Result<OperationRecord> {
        ensure!(
            reviewed.view.blockers.is_empty(),
            "Resolve the plan blockers before applying."
        );
        if reviewed
            .view
            .steps
            .iter()
            .any(|step| step.kind == StepKind::StoreCertificateCredential)
        {
            let token = credentials.certificate_token.as_ref().ok_or_else(|| {
                anyhow::anyhow!("Supply a Cloudflare API token for certificate renewal.")
            })?;
            let value = token.expose_secret();
            ensure!(
                (10..=4096).contains(&value.len())
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'),
                "The Cloudflare API token has an invalid format."
            );
        }
        ensure!(
            crate::now().saturating_sub(reviewed.view.observed_at) <= 120,
            "The change plan expired. Inspect and review a new plan."
        );
        let guard = history.lock()?;
        history.recover(&guard)?;
        let snapshot = &reviewed.snapshot;
        let (saved, current) = self.profile(&snapshot.profile.name)?;
        ensure!(
            saved == snapshot.saved && current.effective == snapshot.profile.effective,
            "The profile changed. Review a new change plan."
        );
        let mut session = Session::connect(&current.effective, credentials, trust.clone()).await?;
        // Even a no-change plan is re-inspected, but never invokes sudo or remote writes.
        let remote_guard = if reviewed.view.steps.is_empty() {
            None
        } else {
            let output = session
                .privileged("true", &[], credentials, Duration::from_secs(20))
                .await?;
            ensure!(output.exit_code == 0, AccessError::SudoPassword);
            Some(session.lock_operation(credentials).await?)
        };
        let result = self
            .apply_locked(reviewed, history, credentials, trust, stop, &mut session)
            .await;
        if let Some(guard) = remote_guard {
            let _ = guard.eof().await;
            let _ = guard.close().await;
        }
        let _ = session.close().await;
        result
    }

    async fn apply_locked(
        &self,
        reviewed: &ReviewedPlan,
        history: &History,
        credentials: &Credentials,
        trust: HostTrust,
        stop: Arc<AtomicBool>,
        session: &mut Session,
    ) -> Result<OperationRecord> {
        let snapshot = &reviewed.snapshot;
        let profile = &snapshot.profile.effective;
        let fresh = inspect::on_session(session).await?;
        if reviewed
            .view
            .steps
            .iter()
            .any(|step| step.kind == StepKind::ConfigureCaddy)
        {
            ensure!(
                fresh.services.tailscale.backend.as_deref() == Some("Running"),
                "Tailscale authentication is required before Caddy activation."
            );
        }
        ensure!(
            fingerprint(&fresh)? == fingerprint(&snapshot.report)?,
            "The Pi changed after plan review. Inspect and review a new plan."
        );
        let (blockers, _) = crate::updates::preflight(
            &fresh,
            reviewed
                .view
                .steps
                .iter()
                .any(|step| matches!(step.kind, StepKind::UpgradeTailscale { .. })),
            reviewed
                .view
                .steps
                .iter()
                .any(|step| matches!(step.kind, StepKind::UpgradeCaddy { .. })),
        );
        ensure!(
            blockers.is_empty(),
            "Upgrade preflight failed: {}",
            blockers.join(" ")
        );
        let (saved, current) = self.profile(&snapshot.profile.name)?;
        ensure!(
            saved == snapshot.saved && current.effective == *profile,
            "The profile changed while connecting. Review a new plan."
        );
        let mut record = OperationRecord {
            id: uuid::Uuid::new_v4().simple().to_string(),
            profile: snapshot.profile.name.clone(),
            started_at: crate::now(),
            updated_at: crate::now(),
            status: Progress::Running,
            message: "Applying the reviewed change plan.".into(),
            events: vec![],
            steps: reviewed
                .view
                .steps
                .iter()
                .cloned()
                .map(|step| StepRecord {
                    step,
                    status: Progress::Pending,
                })
                .collect(),
        };
        let target = history::target(profile);
        history::event(
            &mut record,
            "Profile revision and remote state rechecked. Starting the reviewed operation.",
        );
        history.save(&target, &record)?;
        for index in 0..record.steps.len() {
            if stop.load(Ordering::Relaxed) {
                record.status = Progress::Stopped;
                record.message =
                    "Stop requested. Inspect actual state before reviewing another plan.".into();
                break;
            }
            record.steps[index].status = Progress::Running;
            let description = record.steps[index].step.description.clone();
            history::event(
                &mut record,
                format!("Starting step {}: {description}", index + 1),
            );
            history.save(&target, &record)?;
            let kind = &record.steps[index].step.kind;
            let script = script(kind, profile)?;
            let mut payload = zeroize::Zeroizing::new(Vec::new());
            if *kind == StepKind::StoreCertificateCredential {
                payload.extend_from_slice(
                    credentials
                        .certificate_token
                        .as_ref()
                        .unwrap()
                        .expose_secret()
                        .as_bytes(),
                );
                payload.push(b'\n');
            } else if *kind == StepKind::ConfigureCaddy {
                let config = crate::caddy::render(
                    profile.caddy.as_ref().unwrap(),
                    crate::caddy::address(&fresh.services.tailscale.addresses)?,
                )?;
                payload.extend_from_slice(
                    format!("{}\n{config}{}", config.lines().count(), crate::caddy::UNIT)
                        .as_bytes(),
                );
            }
            // Output is intentionally discarded: package scripts and Tailscale can print
            // identity material. History stores only typed progress and fixed messages.
            let result = session
                .privileged(&script, &payload, credentials, Duration::from_secs(1800))
                .await;
            match result {
                Ok(output) if output.exit_code == 0 => {
                    record.steps[index].status = Progress::Completed;
                    history::event(
                        &mut record,
                        format!("Step {} completed with exit status 0.", index + 1),
                    );
                }
                Ok(output)
                    if *kind == StepKind::AuthenticateTailscale && output.exit_code == 124 =>
                {
                    record.steps[index].status = Progress::Waiting;
                    record.status = Progress::Waiting;
                    record.message = "Tailscale authentication is pending. Inspect status for the sign-in link, complete sign-in, then review a new plan.".into();
                    break;
                }
                Ok(output) => {
                    record.steps[index].status = Progress::Failed;
                    record.status = Progress::Failed;
                    record.message = "A remote step failed. Inspect the Pi and recovery copies before reviewing a new plan. Package and network changes might be partial.".into();
                    history::event(
                        &mut record,
                        format!(
                            "Step {} failed with exit status {}.",
                            index + 1,
                            output.exit_code
                        ),
                    );
                    break;
                }
                Err(_) => {
                    record.steps[index].status = Progress::Uncertain;
                    record.status = Progress::Uncertain;
                    record.message = "SSH did not confirm the result. The remote command might still be running. Reconnect and inspect actual state before retrying.".into();
                    break;
                }
            }
            record.updated_at = crate::now();
            history.save(&target, &record)?;
        }
        if record.status == Progress::Running && stop.load(Ordering::Relaxed) {
            record.status = Progress::Stopped;
            record.message = "Stop requested. The current step finished; no further steps were started. Inspect actual state before reviewing another plan.".into();
        }
        if record.status == Progress::Running {
            history::event(
                &mut record,
                "Remote steps finished. Inspecting the Pi to verify desired settings.",
            );
            history.save(&target, &record)?;
            match inspect::inspect(profile, credentials, trust).await {
                Ok(report) => {
                    let mut verified =
                        self.snapshot(snapshot.saved.clone(), snapshot.profile.clone(), report);
                    // The old baseline describes the pre-operation state. Verification
                    // compares desired settings with actual results, not that baseline.
                    verified.profile.effective.baseline = None;
                    let remaining = plan::build(&verified)?;
                    if remaining.steps.is_empty()
                        && remaining.blockers.is_empty()
                        && crate::updates::verified(&reviewed.view, &verified.report)
                    {
                        if snapshot.profile.overrides.is_empty() {
                            let mut replacement = snapshot.saved.clone();
                            replacement.baseline = Some(fingerprint(&verified.report)?);
                            if config::replace_profile(
                                &self.config_path,
                                &snapshot.profile.name,
                                &snapshot.saved,
                                replacement,
                            )
                            .is_err()
                            {
                                record.status = Progress::Uncertain;
                                record.message = "Remote settings were verified, but the local profile changed. Inspect and adopt a fresh baseline.".into();
                            }
                        }
                        if record.status == Progress::Running {
                            record.status = Progress::Completed;
                            record.message = "Desired settings verified. Route approval and external connectivity checks remain separate.".into();
                        }
                    } else if !remaining.steps.is_empty()
                        && remaining.steps.iter().all(|step| {
                            !reviewed
                                .view
                                .steps
                                .iter()
                                .any(|approved| approved.kind == step.kind)
                        })
                    {
                        record.status = Progress::Waiting;
                        record.message = "Prerequisite steps are complete. Inspect and review a new plan for the remaining service changes.".into();
                    } else {
                        record.status = Progress::Failed;
                        record.message = "Post-operation inspection did not match the desired configuration. Review a fresh plan.".into();
                    }
                }
                Err(_) => {
                    record.status = Progress::Uncertain;
                    record.message = "The final inspection failed. Reconnect and inspect the Pi to resolve the operation result.".into();
                }
            }
        }
        record.updated_at = crate::now();
        let message = record.message.clone();
        history::event(&mut record, message);
        history.save(&target, &record)?;
        Ok(record)
    }
}

fn script(kind: &StepKind, profile: &homelab_model::Profile) -> Result<String> {
    config::validate_profile(profile)?;
    Ok(match kind {
        StepKind::InstallTailscale => include_str!("provision/install-tailscale.sh").into(),
        StepKind::StartTailscale => "systemctl enable --now tailscaled".into(),
        StepKind::EnableForwarding => include_str!("provision/forwarding.sh").into(),
        StepKind::ConfigureTailscale => format!(
            "tailscale set --advertise-routes={} --advertise-exit-node={}",
            shell_words::quote(&profile.tailscale.advertise_routes.join(",")),
            profile.tailscale.advertise_exit_node,
        ),
        // External timeout preserves existing non-default settings by passing no flags.
        StepKind::AuthenticateTailscale => "timeout 12 tailscale up".into(),
        StepKind::StopTailscale => "systemctl disable --now tailscaled".into(),
        StepKind::InstallCaddy => include_str!("provision/install-caddy.sh").into(),
        StepKind::StoreCertificateCredential => {
            include_str!("provision/caddy-credential.sh").into()
        }
        StepKind::ConfigureCaddy => include_str!("provision/activate-caddy.sh").into(),
        StepKind::StopCaddy => "systemctl disable --now caddy".into(),
        StepKind::UpgradeTailscale { version } | StepKind::UpgradeCaddy { version } => {
            crate::updates::stable(version)?;
            let body = if matches!(kind, StepKind::UpgradeTailscale { .. }) {
                include_str!("provision/upgrade-tailscale.sh")
            } else {
                include_str!("provision/upgrade-caddy.sh")
            };
            format!(
                "HOMELAB_UPGRADE_VERSION={}\n{body}",
                shell_words::quote(version)
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };

    #[test]
    fn disabling_tailscale_preserves_preferences_and_accepts_stopped_daemon() {
        let profile = crate::plan::tests::snapshot().profile.effective;
        let script = script(&StepKind::StopTailscale, &profile).unwrap();
        // Include a stopped daemon whose unit is still enabled at boot.
        // Run the actual step under the same fail-fast shell as SSH.
        for active in ["yes", "no"] {
            let harness = format!(
                r#"
active={active}
enabled=yes
want_running=yes
systemctl() {{
    case "$1" in
        disable) enabled=no; [ "${{2:-}}" != "--now" ] || active=no ;;
        stop) active=no ;;
        *) return 2 ;;
    esac
}}
tailscale() {{
    [ "$active" = yes ] || return 1
    want_running=no
}}
{script}
[ "$active" = no ] && [ "$enabled" = no ]
[ "$want_running" = yes ]
"#
            );
            let output = Command::new("sh")
                .args(["-eu", "-c", &harness])
                .output()
                .unwrap();
            assert!(output.status.success(), "{active}: {output:?}");
        }
    }

    #[test]
    fn scripts_parse_and_never_reset_identity_or_unrelated_preferences() {
        let snapshot = crate::plan::tests::snapshot();
        for kind in [
            StepKind::InstallTailscale,
            StepKind::StartTailscale,
            StepKind::EnableForwarding,
            StepKind::ConfigureTailscale,
            StepKind::AuthenticateTailscale,
            StepKind::StopTailscale,
            StepKind::InstallCaddy,
            StepKind::StoreCertificateCredential,
            StepKind::ConfigureCaddy,
            StepKind::StopCaddy,
            StepKind::UpgradeTailscale {
                version: "1.104.7".into(),
            },
            StepKind::UpgradeCaddy {
                version: "2.11.10".into(),
            },
        ] {
            let script = script(&kind, &snapshot.profile.effective).unwrap();
            let mut child = Command::new("sh")
                .arg("-n")
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(script.as_bytes())
                .unwrap();
            assert!(child.wait().unwrap().success());
            for forbidden in [
                "--reset",
                "--auth-key",
                "--accept-dns",
                "tailscale logout",
                "rm -rf /var/lib/tailscale",
            ] {
                assert!(!script.contains(forbidden));
            }
        }
    }
}
