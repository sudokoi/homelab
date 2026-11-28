use std::io::{self, IsTerminal};

use anyhow::{Result, ensure};
use homelab_core::{
    inspect,
    ssh::{AccessError, Credentials, HostTrust},
};
use homelab_model::{Inspection, Profile};

/// Prompts live in the interface; host verification and authentication live in core.
pub async fn inspect(
    profile: &Profile,
    non_interactive: bool,
    password: bool,
) -> Result<Inspection> {
    Ok(observe(profile, non_interactive, password).await?.0)
}

pub async fn observe(
    profile: &Profile,
    non_interactive: bool,
    password: bool,
) -> Result<(Inspection, Credentials, HostTrust)> {
    let interactive = !non_interactive && io::stdin().is_terminal();
    let mut credentials = Credentials::default();
    let mut trust = HostTrust::default();
    if password {
        ensure!(interactive, "Password authentication needs a terminal.");
        credentials.password = Some(rpassword::prompt_password("SSH password: ")?.into());
    }
    loop {
        match inspect::inspect(profile, &credentials, trust.clone()).await {
            Ok(report) => return Ok((report, credentials, trust)),
            Err(error) if interactive => match error.downcast_ref::<AccessError>() {
                Some(AccessError::UnknownHost { fingerprint })
                    if trust.approved_fingerprint.is_none() =>
                {
                    eprintln!("Unknown SSH host {}:{}", profile.host, profile.port);
                    eprintln!("SHA-256 fingerprint: {fingerprint}");
                    ensure!(
                        super::confirm("Trust this host after verifying its fingerprint? [y/N] ")?,
                        "Host trust declined."
                    );
                    trust.approved_fingerprint = Some(fingerprint.clone());
                }
                Some(AccessError::KeyPassphrase) if credentials.key_passphrase.is_none() => {
                    credentials.key_passphrase =
                        Some(rpassword::prompt_password("SSH key passphrase: ")?.into());
                }
                Some(AccessError::Authentication) if credentials.password.is_none() => {
                    credentials.password =
                        Some(rpassword::prompt_password("SSH password: ")?.into());
                }
                _ => return Err(error),
            },
            Err(error) => return Err(error),
        }
    }
}
