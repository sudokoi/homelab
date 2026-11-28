mod known_hosts;

use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use homelab_model::Profile;
use russh::{
    ChannelMsg, Disconnect, client,
    keys::{HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate, load_secret_key},
};
use secrecy::{ExposeSecret, SecretString};
use tokio::time::timeout;

use crate::config::{expand_home, validate_profile};
use known_hosts::KeyStatus;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const AUTH_TIMEOUT: Duration = Duration::from_secs(60);
const OUTPUT_LIMIT: usize = 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum AccessError {
    #[error("Unknown SSH host. Verify fingerprint {fingerprint} before trusting this device.")]
    UnknownHost { fingerprint: String },
    #[error(
        "SSH host key changed ({fingerprint}). Check whether the Pi was replaced or reflashed. Update known_hosts only after verifying its new identity."
    )]
    ChangedHost { fingerprint: String },
    #[error("SSH authentication failed. Supply an SSH password or check the selected key.")]
    Authentication,
    #[error("Cannot decrypt the SSH key. Supply its passphrase.")]
    KeyPassphrase,
    #[error(
        "Sudo requires a password or the account lacks sudo access. Supply the sudo password and retry."
    )]
    SudoPassword,
}

#[derive(Default)]
pub struct Credentials {
    pub password: Option<SecretString>,
    pub key_passphrase: Option<SecretString>,
    pub sudo_password: Option<SecretString>,
    pub certificate_token: Option<SecretString>,
}

#[derive(Clone, Default)]
pub struct HostTrust {
    /// Only an unknown host with this exact fingerprint can be added.
    pub approved_fingerprint: Option<String>,
}

struct Client {
    host: String,
    port: u16,
    known_hosts: PathBuf,
    trust: HostTrust,
}

impl client::Handler for Client {
    type Error = anyhow::Error;

    async fn check_server_key(&mut self, presented: &PublicKeyOrCertificate) -> Result<bool> {
        let PublicKeyOrCertificate::PublicKey { key, .. } = presented else {
            bail!("SSH host certificates are not supported. Configure a pinned host public key.");
        };
        let fingerprint = key.fingerprint(HashAlg::Sha256).to_string();
        match known_hosts::check(&self.known_hosts, &self.host, self.port, key)? {
            KeyStatus::Known => Ok(true),
            KeyStatus::Changed => Err(AccessError::ChangedHost { fingerprint }.into()),
            KeyStatus::Revoked => bail!("The SSH host key is revoked. Connection stopped."),
            KeyStatus::CertificateAuthority => {
                bail!(
                    "This host uses certificate-authority trust. Configure a pinned host public key."
                )
            }
            KeyStatus::Unknown => {
                if self.trust.approved_fingerprint.as_deref() != Some(&fingerprint) {
                    return Err(AccessError::UnknownHost { fingerprint }.into());
                }
                known_hosts::remember(&self.known_hosts, &self.host, self.port, key)?;
                Ok(true)
            }
        }
    }
}

pub struct Session {
    handle: client::Handle<Client>,
}

pub struct CommandOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_code: u32,
}

impl Session {
    pub async fn connect(
        profile: &Profile,
        credentials: &Credentials,
        trust: HostTrust,
    ) -> Result<Self> {
        validate_profile(profile)?;
        let known_hosts = match &profile.known_hosts_file {
            Some(path) => expand_home(path)?,
            None => dirs::home_dir()
                .context("Cannot find the home directory.")?
                .join(".ssh/known_hosts"),
        };
        let handler = Client {
            host: profile.host.to_ascii_lowercase(),
            port: profile.port,
            known_hosts,
            trust,
        };
        let config = Arc::new(client::Config {
            inactivity_timeout: Some(Duration::from_secs(1900)),
            ..Default::default()
        });
        let handle = timeout(
            CONNECT_TIMEOUT,
            client::connect(config, (profile.host.as_str(), profile.port), handler),
        )
        .await
        .context("SSH connection timed out.")??;
        let mut session = Self { handle };
        let result = timeout(AUTH_TIMEOUT, session.authenticate(profile, credentials))
            .await
            .context("SSH authentication timed out.")?;
        if let Err(error) = result {
            let _ = session.close().await;
            return Err(error);
        }
        Ok(session)
    }

    async fn authenticate(&mut self, profile: &Profile, credentials: &Credentials) -> Result<()> {
        if let Some(password) = &credentials.password {
            if self
                .handle
                .authenticate_password(&profile.user, password.expose_secret())
                .await?
                .success()
            {
                return Ok(());
            }
            return Err(AccessError::Authentication.into());
        }
        if let Some(path) = &profile.identity_file {
            let path = expand_home(path)?;
            let key = load_secret_key(
                &path,
                credentials
                    .key_passphrase
                    .as_ref()
                    .map(ExposeSecret::expose_secret),
            )
            .map_err(|error| match error {
                russh::keys::Error::KeyIsEncrypted => {
                    anyhow::Error::from(AccessError::KeyPassphrase)
                }
                _ => anyhow::anyhow!(
                    "Cannot load the SSH key. Check its path, format, and passphrase."
                ),
            })?;
            let hash = self.handle.best_supported_rsa_hash().await?.flatten();
            if self
                .handle
                .authenticate_publickey(
                    &profile.user,
                    PrivateKeyWithHashAlg::new(Arc::new(key), hash),
                )
                .await?
                .success()
            {
                return Ok(());
            }
            // An explicit identity does not silently fall back to unrelated agent keys.
            return Err(AccessError::Authentication.into());
        }
        #[cfg(unix)]
        if std::env::var_os("SSH_AUTH_SOCK").is_some() {
            use russh::keys::agent::{AgentIdentity, client::AgentClient};
            let mut agent = AgentClient::connect_env()
                .await
                .context("Cannot connect to the SSH agent.")?;
            let hash = self.handle.best_supported_rsa_hash().await?.flatten();
            for identity in agent.request_identities().await? {
                if let AgentIdentity::PublicKey { key, .. } = identity
                    && self
                        .handle
                        .authenticate_publickey_with(&profile.user, key, hash, &mut agent)
                        .await?
                        .success()
                {
                    return Ok(());
                }
            }
        }
        Err(AccessError::Authentication.into())
    }

    /// Runs a fixed application command. Credentials must never be part of `command`.
    pub async fn execute(&mut self, command: &str, deadline: Duration) -> Result<CommandOutput> {
        self.execute_input(command, &[], deadline).await
    }

    pub async fn execute_input(
        &mut self,
        command: &str,
        input: &[u8],
        deadline: Duration,
    ) -> Result<CommandOutput> {
        let mut channel = timeout(deadline, self.handle.channel_open_session())
            .await
            .context("Opening an SSH channel timed out.")??;
        let result = timeout(deadline, async {
            channel.exec(true, command).await?;
            if !input.is_empty() {
                channel.data(input).await?;
            }
            channel.eof().await?;
            let (mut stdout, mut stderr, mut exit_code) = (Vec::new(), Vec::new(), None);
            while let Some(message) = channel.wait().await {
                match message {
                    ChannelMsg::Data { data } => stdout.extend_from_slice(&data),
                    ChannelMsg::ExtendedData { data, .. } => stderr.extend_from_slice(&data),
                    ChannelMsg::ExitStatus { exit_status } => exit_code = Some(exit_status),
                    ChannelMsg::ExitSignal { .. } => {
                        bail!("Remote command terminated by a signal.")
                    }
                    _ => {}
                }
                ensure!(
                    stdout.len() + stderr.len() <= OUTPUT_LIMIT,
                    "Remote output exceeded the size limit."
                );
            }
            Ok(CommandOutput {
                stdout,
                stderr,
                exit_code: exit_code.context("SSH channel closed without an exit status.")?,
            })
        })
        .await
        .context("Remote command timed out. Its result is uncertain until another inspection.");
        let _ = timeout(Duration::from_secs(5), channel.close()).await;
        result?
    }

    /// Sudo and payload share stdin. The marker consumes any unused password when
    /// sudo's policy does not require one; no credential appears in command arguments.
    pub async fn privileged(
        &mut self,
        script: &str,
        payload: &[u8],
        credentials: &Credentials,
        deadline: Duration,
    ) -> Result<CommandOutput> {
        // A command can outlive an SSH disconnect. This second lock remains with
        // that process and prevents another controller from overlapping its work.
        let script = format!(
            "exec flock -n /run/lock/homelab-step.lock sh -eu -c {}",
            shell_words::quote(script)
        );
        let (command, input) = elevated(&script, payload, credentials);
        self.execute_input(&command, &input, deadline).await
    }

    /// Hold a remote kernel lock for the entire operation. Disconnect releases it.
    pub async fn lock_operation(
        &mut self,
        credentials: &Credentials,
    ) -> Result<russh::Channel<client::Msg>> {
        let marker = "HOMELAB_OPERATION_LOCKED";
        let script = format!(
            "exec flock -n /run/lock/homelab.lock sh -c 'printf \"{marker}\\n\"; cat >/dev/null'"
        );
        let (command, input) = elevated(&script, &[], credentials);
        let mut channel = self.handle.channel_open_session().await?;
        channel.exec(true, command).await?;
        channel.data(&input[..]).await?;
        let result = timeout(Duration::from_secs(20), async {
            let mut output = Vec::new();
            while let Some(message) = channel.wait().await {
                match message {
                    ChannelMsg::Data { data } => {
                        output.extend_from_slice(&data);
                        ensure!(output.len() < 4096, "Unexpected remote lock output.");
                        if output.windows(marker.len()).any(|bytes| bytes == marker.as_bytes()) { return Ok(()); }
                    }
                    ChannelMsg::ExitStatus { .. } => bail!("Cannot acquire the Pi operation lock. Check sudo access and other active controllers."),
                    _ => {}
                }
            }
            bail!("The Pi operation lock closed unexpectedly.")
        }).await;
        match result {
            Ok(Ok(())) => Ok(channel),
            other => {
                let _ = channel.close().await;
                other.context("Acquiring the Pi operation lock timed out.")??;
                unreachable!()
            }
        }
    }

    pub async fn close(&mut self) -> Result<()> {
        timeout(
            Duration::from_secs(5),
            self.handle.disconnect(Disconnect::ByApplication, "", ""),
        )
        .await
        .context("Closing the SSH connection timed out.")??;
        Ok(())
    }
}

fn elevated(
    script: &str,
    payload: &[u8],
    credentials: &Credentials,
) -> (String, zeroize::Zeroizing<Vec<u8>>) {
    let marker = uuid::Uuid::new_v4().simple().to_string();
    let wrapped = format!(
        "while IFS= read -r line; do [ \"$line\" = '{marker}' ] && break; done\nunset line\nset -eu\n{script}"
    );
    let sudo = if credentials.sudo_password.is_some() {
        "sudo -S -p ''"
    } else {
        "sudo -n"
    };
    let command = format!("{sudo} sh -c {}", shell_words::quote(&wrapped));
    let mut input = zeroize::Zeroizing::new(Vec::new());
    if let Some(password) = &credentials.sudo_password {
        input.extend_from_slice(password.expose_secret().as_bytes());
        input.push(b'\n');
    }
    input.extend_from_slice(marker.as_bytes());
    input.push(b'\n');
    input.extend_from_slice(payload);
    (command, input)
}
