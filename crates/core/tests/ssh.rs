use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use homelab_core::ssh::{AccessError, Credentials, HostTrust, Session};
use homelab_model::Profile;
use russh::{
    Channel, ChannelId,
    keys::{
        HashAlg, PrivateKey, PublicKey,
        ssh_key::{Algorithm, LineEnding},
    },
    server::{self, VerifiedPublicKey},
};

#[derive(Clone)]
struct Server {
    auth_attempts: Arc<AtomicUsize>,
    user_key: PublicKey,
}

impl server::Handler for Server {
    type Error = russh::Error;

    async fn auth_password(
        &mut self,
        user: &str,
        password: &str,
    ) -> Result<server::Auth, Self::Error> {
        self.auth_attempts.fetch_add(1, Ordering::SeqCst);
        Ok(if user == "pi" && password == "test-password" {
            server::Auth::Accept
        } else {
            server::Auth::reject()
        })
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: VerifiedPublicKey<'_>,
    ) -> Result<server::Auth, Self::Error> {
        self.auth_attempts.fetch_add(1, Ordering::SeqCst);
        Ok(
            if user == "pi" && key.public_key.key_data() == self.user_key.key_data() {
                server::Auth::Accept
            } else {
                server::Auth::reject()
            },
        )
    }

    async fn channel_open_session(
        &mut self,
        _: Channel<server::Msg>,
        reply: server::ChannelOpenHandle,
        _: &mut server::Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        command: &[u8],
        session: &mut server::Session,
    ) -> Result<(), Self::Error> {
        session.channel_success(channel)?;
        match command {
            b"hang" => return Ok(()),
            b"large" => session.data(channel, vec![b'x'; 1024 * 1024 + 1])?,
            b"no-status" => {}
            _ => {
                session.data(channel, b"first\n".to_vec())?;
                session.extended_data(channel, 1, b"stderr\n".to_vec())?;
                session.exit_status_request(channel, 7)?;
                // The client must drain data after receiving exit status.
                session.data(channel, b"last\n".to_vec())?;
            }
        }
        session.eof(channel)?;
        session.close(channel)?;
        Ok(())
    }
}

struct Fixture {
    _directory: tempfile::TempDir,
    profile: Profile,
    fingerprint: String,
    auth_attempts: Arc<AtomicUsize>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Fixture {
    async fn new(known: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let host_key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let user_key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let fingerprint = host_key
            .public_key()
            .fingerprint(HashAlg::Sha256)
            .to_string();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let known_hosts = directory.path().join("known_hosts");
        let identity = directory.path().join("identity");
        std::fs::write(
            &identity,
            user_key.to_openssh(LineEnding::LF).unwrap().as_bytes(),
        )
        .unwrap();
        if known {
            std::fs::write(
                &known_hosts,
                format!(
                    "[127.0.0.1]:{port} {}\n",
                    host_key.public_key().to_openssh().unwrap()
                ),
            )
            .unwrap();
        }
        let config = Arc::new(server::Config {
            keys: vec![host_key],
            auth_rejection_time: Duration::from_millis(1),
            auth_rejection_time_initial: Some(Duration::from_millis(1)),
            inactivity_timeout: Some(Duration::from_secs(5)),
            ..Default::default()
        });
        let auth_attempts = Arc::new(AtomicUsize::new(0));
        let server = Server {
            auth_attempts: auth_attempts.clone(),
            user_key: user_key.public_key().clone(),
        };
        let task = tokio::spawn(async move {
            let mut connections = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    socket = listener.accept() => {
                        let (socket, _) = socket.unwrap();
                        let config = config.clone();
                        let server = server.clone();
                        connections.spawn(async move {
                            if let Ok(connection) = server::run_stream(config, socket, server).await {
                                let _ = connection.await;
                            }
                        });
                    }
                    _ = connections.join_next(), if !connections.is_empty() => {}
                }
            }
        });
        Self {
            _directory: directory,
            profile: Profile {
                host: "127.0.0.1".into(),
                user: "pi".into(),
                port,
                identity_file: Some(identity.to_string_lossy().into_owned()),
                known_hosts_file: Some(known_hosts.to_string_lossy().into_owned()),
                tailscale: Default::default(),
                caddy: None,
                baseline: None,
            },
            fingerprint,
            auth_attempts,
            task,
        }
    }
}

#[tokio::test]
async fn unknown_hosts_require_exact_trust_before_any_authentication() {
    let fixture = Fixture::new(false).await;
    let credentials = Credentials {
        password: Some("test-password".into()),
        ..Default::default()
    };
    let error = Session::connect(&fixture.profile, &credentials, HostTrust::default())
        .await
        .err()
        .unwrap();
    assert!(
        matches!(
            error.downcast_ref::<AccessError>(),
            Some(AccessError::UnknownHost { .. })
        ),
        "{error:#}"
    );
    assert_eq!(fixture.auth_attempts.load(Ordering::SeqCst), 0);

    let wrong = HostTrust {
        approved_fingerprint: Some("SHA256:wrong".into()),
    };
    assert!(
        Session::connect(&fixture.profile, &credentials, wrong)
            .await
            .is_err()
    );
    assert_eq!(fixture.auth_attempts.load(Ordering::SeqCst), 0);
    assert!(!std::path::Path::new(fixture.profile.known_hosts_file.as_ref().unwrap()).exists());

    let trust = HostTrust {
        approved_fingerprint: Some(fixture.fingerprint.clone()),
    };
    let mut session = Session::connect(&fixture.profile, &credentials, trust)
        .await
        .unwrap();
    session.close().await.unwrap();
    let mut session = Session::connect(&fixture.profile, &credentials, HostTrust::default())
        .await
        .unwrap();
    session.close().await.unwrap();
    assert_eq!(fixture.auth_attempts.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn changed_hosts_cannot_be_overridden_by_fingerprint_approval() {
    let fixture = Fixture::new(true).await;
    let other = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
    std::fs::write(
        fixture.profile.known_hosts_file.as_ref().unwrap(),
        format!(
            "[127.0.0.1]:{} {}\n",
            fixture.profile.port,
            other.public_key().to_openssh().unwrap()
        ),
    )
    .unwrap();
    let trust = HostTrust {
        approved_fingerprint: Some(fixture.fingerprint.clone()),
    };
    let error = Session::connect(&fixture.profile, &Credentials::default(), trust)
        .await
        .err()
        .unwrap();
    assert!(
        matches!(
            error.downcast_ref::<AccessError>(),
            Some(AccessError::ChangedHost { .. })
        ),
        "{error:#}"
    );
    assert_eq!(fixture.auth_attempts.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn private_key_authentication_drains_stdout_stderr_and_exit_status() {
    let fixture = Fixture::new(true).await;
    let mut session = Session::connect(
        &fixture.profile,
        &Credentials::default(),
        HostTrust::default(),
    )
    .await
    .unwrap();
    let output = session
        .execute("probe", Duration::from_secs(2))
        .await
        .unwrap();
    assert_eq!(output.stdout, b"first\nlast\n");
    assert_eq!(output.stderr, b"stderr\n");
    assert_eq!(output.exit_code, 7);
    session.close().await.unwrap();
}

#[tokio::test]
async fn rejects_missing_status_excess_output_and_hanging_commands() {
    let fixture = Fixture::new(true).await;
    let mut session = Session::connect(
        &fixture.profile,
        &Credentials::default(),
        HostTrust::default(),
    )
    .await
    .unwrap();
    for command in ["no-status", "large", "hang"] {
        assert!(
            session
                .execute(command, Duration::from_millis(500))
                .await
                .is_err(),
            "{command}"
        );
    }
    session.close().await.unwrap();
}

#[tokio::test]
async fn rejected_password_does_not_appear_in_error_messages() {
    let fixture = Fixture::new(true).await;
    let credentials = Credentials {
        password: Some("wrong-password".into()),
        ..Default::default()
    };
    let error = Session::connect(&fixture.profile, &credentials, HostTrust::default())
        .await
        .err()
        .unwrap();
    assert!(matches!(
        error.downcast_ref::<AccessError>(),
        Some(AccessError::Authentication)
    ));
    assert!(!format!("{error:#}").contains("wrong-password"));
}

#[tokio::test]
async fn encrypted_private_keys_require_a_passphrase() {
    let fixture = Fixture::new(true).await;
    let path = fixture.profile.identity_file.as_ref().unwrap();
    let key = russh::keys::load_secret_key(path, None).unwrap();
    let encrypted = key.encrypt(&mut rand::rng(), "key-passphrase").unwrap();
    std::fs::write(
        path,
        encrypted.to_openssh(LineEnding::LF).unwrap().as_bytes(),
    )
    .unwrap();
    let error = Session::connect(
        &fixture.profile,
        &Credentials::default(),
        HostTrust::default(),
    )
    .await
    .err()
    .unwrap();
    assert!(
        matches!(
            error.downcast_ref::<AccessError>(),
            Some(AccessError::KeyPassphrase)
        ),
        "{error:#}"
    );
    let credentials = Credentials {
        key_passphrase: Some("key-passphrase".into()),
        ..Default::default()
    };
    let mut session = Session::connect(&fixture.profile, &credentials, HostTrust::default())
        .await
        .unwrap();
    session.close().await.unwrap();
}
