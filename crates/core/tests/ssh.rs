use std::{
    sync::{
        Arc, Mutex,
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
    pi: Arc<Mutex<Pi>>,
}

#[derive(Default)]
struct Pi {
    managed: bool,
    installed: bool,
    active: bool,
    running: bool,
    mutations: usize,
    fail: bool,
    disconnect: bool,
    stop_after_mutation: Option<Arc<std::sync::atomic::AtomicBool>>,
    caddy_service: Option<(bool, bool)>,
    tailscale_version: Option<String>,
    upgrade_keeps_old_version: bool,
    upgrade_low_space: bool,
}

impl Pi {
    fn observation(&self) -> String {
        let mut observation = format!(
            "HOMELAB_PROBE_V1\n@@hostname\npi\n@@architecture\naarch64\n@@model\nRaspberry Pi 4\n@@os_release\nID=debian\nVERSION_ID=13\n@@pi_os\nRaspberry Pi reference 2026\nGenerated using pi-gen, stage2\n@@tailscale_installed\n{}\n@@tailscale_service\nActiveState={}\nUnitFileState={}\n@@tailscale_status\n{{\"BackendState\":\"{}\",\"TailscaleIPs\":[\"100.64.0.10\"]}}\n@@tailscale_prefs\n{{\"WantRunning\":{},\"AdvertiseRoutes\":[]}}\n@@caddy_installed\nno\n@@end\n",
            if self.installed { "yes" } else { "no" },
            if self.active { "active" } else { "inactive" },
            if self.active { "enabled" } else { "disabled" },
            if self.running {
                "Running"
            } else {
                "NeedsLogin"
            },
            self.running
        );
        if let Some((active, enabled)) = self.caddy_service {
            observation = observation.replace(
                "@@caddy_installed\nno",
                &format!(
                    "@@caddy_installed\nyes\n@@caddy_service\nActiveState={}\nUnitFileState={}",
                    if active { "active" } else { "inactive" },
                    if enabled { "enabled" } else { "disabled" },
                ),
            );
        }
        if let Some(version) = &self.tailscale_version {
            observation =
                observation.replace("@@end", &format!("@@tailscale_version\n{version}\n@@end"));
        }
        let space = if self.upgrade_low_space { 1 } else { 4194304 };
        let mut preflight = "@@upgrade_locks\n{\"locks\":[]}\n@@upgrade_tools\napt-get\ndpkg-query\ncurl\ntar\nsystemctl\nsystemd-run\ngo\n@@upgrade_ssh\n192.168.1.2 50000 192.168.1.3 22\n".to_owned();
        for name in ["apt", "archives", "temporary", "build"] {
            preflight.push_str(&format!("@@upgrade_{name}\nFilesystem 1024-blocks Used Available Capacity Mounted on\n/dev/root 8388608 1 {space} 1% /\n"));
        }
        preflight.push_str("@@upgrade_lock_files\n179:2 123\nabsent\nabsent\nabsent\n");
        observation.replace("@@end", &format!("{preflight}@@end"))
    }
}

#[tokio::test]
async fn verification_checks_desired_caddy_service_and_boot_state() {
    let mut fixture = Fixture::new(true).await;
    fixture.pi.lock().unwrap().managed = true;
    fixture.profile.caddy = Some(homelab_model::CaddyConfig {
        not_found_body: homelab_model::not_found(),
        enabled: false,
        service_domain: "home.example.invalid".into(),
        routes: vec![homelab_model::ServiceRoute {
            response: None,
            name: "app".into(),
            upstream: "http://127.0.0.1:8080".into(),
        }],
    });
    for state in [
        Some((false, false)),
        Some((true, false)),
        Some((false, true)),
        None,
    ] {
        fixture.pi.lock().unwrap().caddy_service = state;
        let report = homelab_core::verify::verify(
            &fixture.profile,
            &Credentials::default(),
            HostTrust::default(),
        )
        .await
        .unwrap();
        assert_eq!(
            matches!(report.checks[0].status, homelab_model::CheckStatus::Passed),
            matches!(state, None | Some((false, false))),
            "{state:?}"
        );
        assert_eq!(report.checks.len(), 1, "Disabled routes must not be probed");
    }
    let config = fixture.profile.caddy.as_mut().unwrap();
    config.enabled = true;
    config.routes.clear();
    for state in [
        Some((true, true)),
        Some((true, false)),
        Some((false, true)),
        None,
    ] {
        fixture.pi.lock().unwrap().caddy_service = state;
        let report = homelab_core::verify::verify(
            &fixture.profile,
            &Credentials::default(),
            HostTrust::default(),
        )
        .await
        .unwrap();
        assert_eq!(
            matches!(report.checks[0].status, homelab_model::CheckStatus::Passed),
            state == Some((true, true)),
            "{state:?}"
        );
    }
    assert_eq!(fixture.pi.lock().unwrap().mutations, 0);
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
        let command_text = String::from_utf8_lossy(command);
        {
            let mut pi = self.pi.lock().unwrap();
            if pi.managed {
                if command_text.contains("HOMELAB_PROBE_V1") {
                    session.data(channel, pi.observation().into_bytes())?;
                } else if command_text.contains("HOMELAB_OPERATION_LOCKED") {
                    session.data(channel, b"HOMELAB_OPERATION_LOCKED\n".to_vec())?;
                    return Ok(());
                } else if !command_text.contains("sh -eu -c true") {
                    pi.mutations += 1;
                    if let Some(stop) = &pi.stop_after_mutation {
                        stop.store(true, Ordering::Relaxed);
                    }
                    if pi.disconnect {
                        session.close(channel)?;
                        return Ok(());
                    }
                    if pi.fail {
                        session.extended_data(channel, 1, b"do-not-record-this-secret".to_vec())?;
                        session.exit_status_request(channel, 1)?;
                        session.eof(channel)?;
                        session.close(channel)?;
                        return Ok(());
                    }
                    if command_text.contains("pkgs.tailscale.com") {
                        pi.installed = true;
                    }
                    if command_text.contains("HOMELAB_UPGRADE_VERSION=1.104.7")
                        && !pi.upgrade_keeps_old_version
                    {
                        pi.tailscale_version = Some("1.104.7".into());
                    }
                    if command_text.contains("systemctl enable --now tailscaled") {
                        pi.active = true;
                    }
                    if command_text.contains("timeout 12 tailscale up") {
                        pi.running = true;
                    }
                }
                session.exit_status_request(channel, 0)?;
                session.eof(channel)?;
                session.close(channel)?;
                return Ok(());
            }
        }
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
    pi: Arc<Mutex<Pi>>,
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
        let pi = Arc::new(Mutex::new(Pi::default()));
        let server = Server {
            auth_attempts: auth_attempts.clone(),
            user_key: user_key.public_key().clone(),
            pi: pi.clone(),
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
                monitoring: Default::default(),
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
            pi,
        }
    }
}

async fn controller_fixture() -> (
    Fixture,
    homelab_core::controller::Controller,
    homelab_core::history::History,
) {
    let fixture = Fixture::new(true).await;
    fixture.pi.lock().unwrap().managed = true;
    let controller = homelab_core::controller::Controller {
        config_path: fixture._directory.path().join("config.toml"),
    };
    let mut settings = homelab_model::Settings::default();
    settings
        .profiles
        .insert("pi".into(), fixture.profile.clone());
    homelab_core::config::save(&controller.config_path, &settings).unwrap();
    let history = homelab_core::history::History::new(fixture._directory.path().join("state"));
    (fixture, controller, history)
}

#[tokio::test]
async fn apply_reinspects_converges_and_records_redacted_history() {
    let (fixture, controller, history) = controller_fixture().await;
    let credentials = Credentials::default();
    let snapshot = controller
        .inspect("pi", &credentials, HostTrust::default())
        .await
        .unwrap();
    let plan = controller.plan(&snapshot, false).unwrap();
    let result = controller
        .apply(
            &plan,
            &history,
            &credentials,
            HostTrust::default(),
            Default::default(),
        )
        .await
        .unwrap();
    assert_eq!(
        result.status,
        homelab_model::Progress::Completed,
        "{}",
        result.message
    );
    let count = fixture.pi.lock().unwrap().mutations;
    assert_eq!(count, 3);
    assert!(
        result
            .events
            .iter()
            .any(|event| event.message.contains("exit status 0"))
    );
    assert!(
        result
            .events
            .iter()
            .any(|event| event.message.contains("verify desired settings"))
    );
    let snapshot = controller
        .inspect("pi", &credentials, HostTrust::default())
        .await
        .unwrap();
    let plan = controller.plan(&snapshot, false).unwrap();
    assert!(plan.view.steps.is_empty());
    let result = controller
        .apply(
            &plan,
            &history,
            &credentials,
            HostTrust::default(),
            Default::default(),
        )
        .await
        .unwrap();
    assert_eq!(result.status, homelab_model::Progress::Completed);
    assert_eq!(fixture.pi.lock().unwrap().mutations, count);
    assert_eq!(history.list().unwrap().len(), 2);
}

#[tokio::test]
async fn stop_finishes_current_step_skips_remaining_and_allows_a_fresh_operation() {
    use homelab_model::Progress;
    for last_step in [false, true] {
        let (fixture, controller, history) = controller_fixture().await;
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        {
            let mut pi = fixture.pi.lock().unwrap();
            pi.stop_after_mutation = Some(stop.clone());
            if last_step {
                pi.installed = true;
                pi.active = true;
            }
        }
        let credentials = Credentials::default();
        let snapshot = controller
            .inspect("pi", &credentials, HostTrust::default())
            .await
            .unwrap();
        let plan = controller.plan(&snapshot, true).unwrap();
        if last_step {
            assert_eq!(plan.view.steps.len(), 1);
        }
        let record = controller
            .apply(&plan, &history, &credentials, HostTrust::default(), stop)
            .await
            .unwrap();
        assert_eq!(record.status, Progress::Stopped);
        assert_eq!(record.steps[0].status, Progress::Completed);
        assert!(
            record
                .steps
                .iter()
                .skip(1)
                .all(|step| step.status == Progress::Pending)
        );
        assert_eq!(fixture.pi.lock().unwrap().mutations, 1);
        assert!(
            record
                .events
                .last()
                .unwrap()
                .message
                .contains("Stop requested")
        );
        fixture.pi.lock().unwrap().stop_after_mutation = None;
        let snapshot = controller
            .inspect("pi", &credentials, HostTrust::default())
            .await
            .unwrap();
        let plan = controller.plan(&snapshot, true).unwrap();
        let record = controller
            .apply(
                &plan,
                &history,
                &credentials,
                HostTrust::default(),
                Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(record.status, Progress::Completed);
    }
}

#[tokio::test]
async fn apply_stops_on_drift_and_profile_changes_before_any_mutation() {
    let (fixture, controller, history) = controller_fixture().await;
    let credentials = Credentials::default();
    let snapshot = controller
        .inspect("pi", &credentials, HostTrust::default())
        .await
        .unwrap();
    let plan = controller.plan(&snapshot, false).unwrap();
    fixture.pi.lock().unwrap().installed = true;
    assert!(
        controller
            .apply(
                &plan,
                &history,
                &credentials,
                HostTrust::default(),
                Default::default()
            )
            .await
            .is_err()
    );
    assert_eq!(fixture.pi.lock().unwrap().mutations, 0);
    fixture.pi.lock().unwrap().installed = false;
    let mut settings = homelab_core::config::load(&controller.config_path).unwrap();
    settings
        .profiles
        .get_mut("pi")
        .unwrap()
        .tailscale
        .advertise_exit_node = true;
    homelab_core::config::save(&controller.config_path, &settings).unwrap();
    assert!(
        controller
            .apply(
                &plan,
                &history,
                &credentials,
                HostTrust::default(),
                Default::default()
            )
            .await
            .is_err()
    );
    assert_eq!(fixture.pi.lock().unwrap().mutations, 0);
}

#[tokio::test]
async fn upgrades_reinspect_versions_and_reject_false_success() {
    use homelab_model::*;
    for unchanged in [false, true] {
        let (fixture, controller, history) = controller_fixture().await;
        {
            let mut pi = fixture.pi.lock().unwrap();
            pi.installed = true;
            pi.active = true;
            pi.running = true;
            pi.tailscale_version = Some("1.100.0".into());
            pi.upgrade_keeps_old_version = unchanged;
        }
        let credentials = Credentials::default();
        let snapshot = controller
            .inspect("pi", &credentials, HostTrust::default())
            .await
            .unwrap();
        controller
            .adopt(
                &snapshot,
                &AdoptionSelection {
                    tailscale: true,
                    caddy: false,
                },
                &credentials,
                HostTrust::default(),
            )
            .await
            .unwrap();
        let snapshot = controller
            .inspect("pi", &credentials, HostTrust::default())
            .await
            .unwrap();
        let catalog = UpdateCatalog {
            checked_at: homelab_core::now(),
            current: "0.1.0".into(),
            homelab: None,
            tailscale: Some(AvailableUpdate {
                version: "1.104.7".into(),
                url: String::new(),
                preview: false,
            }),
            caddy: None,
            errors: vec![],
        };
        let plan = controller
            .upgrade_plan(&snapshot, &catalog, true, false)
            .unwrap();
        assert!(plan.view.blockers.is_empty(), "{:?}", plan.view.blockers);
        fixture.pi.lock().unwrap().upgrade_low_space = true;
        let blocked = controller
            .apply(
                &plan,
                &history,
                &credentials,
                HostTrust::default(),
                Default::default(),
            )
            .await;
        assert!(
            blocked
                .unwrap_err()
                .to_string()
                .contains("Upgrade preflight failed")
        );
        assert_eq!(fixture.pi.lock().unwrap().mutations, 0);
        assert!(history.list().unwrap().is_empty());
        fixture.pi.lock().unwrap().upgrade_low_space = false;
        let result = controller
            .apply(
                &plan,
                &history,
                &credentials,
                HostTrust::default(),
                Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(
            result.status,
            if unchanged {
                Progress::Failed
            } else {
                Progress::Completed
            }
        );
        assert_eq!(fixture.pi.lock().unwrap().mutations, 1);
        assert_eq!(history.list().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn failed_and_disconnected_steps_remain_distinct_and_do_not_replay() {
    for disconnected in [false, true] {
        let (fixture, controller, history) = controller_fixture().await;
        let credentials = Credentials::default();
        let snapshot = controller
            .inspect("pi", &credentials, HostTrust::default())
            .await
            .unwrap();
        let plan = controller.plan(&snapshot, false).unwrap();
        {
            let mut pi = fixture.pi.lock().unwrap();
            pi.fail = true;
            pi.disconnect = disconnected;
        }
        let record = controller
            .apply(
                &plan,
                &history,
                &credentials,
                HostTrust::default(),
                Default::default(),
            )
            .await
            .unwrap();
        assert_eq!(
            record.status,
            if disconnected {
                homelab_model::Progress::Uncertain
            } else {
                homelab_model::Progress::Failed
            }
        );
        assert_eq!(fixture.pi.lock().unwrap().mutations, 1);
        assert_eq!(record.steps[1].status, homelab_model::Progress::Pending);
        assert!(
            !serde_json::to_string(&history.list().unwrap())
                .unwrap()
                .contains("do-not-record-this-secret")
        );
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
