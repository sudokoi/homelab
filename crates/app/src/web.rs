use std::{
    collections::HashMap,
    sync::Arc,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::{self, Next},
    response::sse::{Event, KeepAlive, Sse},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use homelab_core::{
    controller::{Controller, Snapshot},
    history::History,
    provision::ReviewedPlan,
    ssh::{AccessError, Credentials, HostTrust},
};
use homelab_model::{
    AccessRequest, AdoptRequest, ApiError, ApplyRequest, InspectRequest, PlanRequest, PlanView,
    SnapshotView,
};
use serde::Deserialize;
use tokio::sync::{Mutex, watch};

#[derive(rust_embed::RustEmbed)]
#[folder = "../../dist/controller/"]
struct Assets;

struct Authentication {
    launch: Option<(String, Instant)>,
    session: Option<(String, Instant)>,
}

#[derive(Clone)]
struct App {
    controller: Controller,
    origin: String,
    host: String,
    nonce: String,
    auth: Arc<Mutex<Authentication>>,
    snapshots: Arc<Mutex<HashMap<String, Snapshot>>>,
    observations: Arc<Mutex<()>>,
    events: watch::Sender<()>,
    operation: Arc<Mutex<()>>,
    plans: Arc<Mutex<HashMap<String, ReviewedPlan>>>,
    history: History,
    stop: Arc<AtomicBool>,
    active: Arc<Mutex<Option<ActiveOperation>>>,
    health: homelab_core::health::HealthStore,
}

struct ActiveOperation {
    id: String,
    profile: String,
    stop: Arc<AtomicBool>,
}

fn token() -> String {
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

fn problem(status: StatusCode, message: &str) -> Response {
    (
        status,
        Json(ApiError {
            message: message.into(),
            kind: "error".into(),
            fingerprint: None,
        }),
    )
        .into_response()
}

fn failure(error: anyhow::Error) -> Response {
    let (kind, fingerprint) = match error.downcast_ref::<AccessError>() {
        Some(AccessError::UnknownHost { fingerprint }) => {
            ("unknown_host", Some(fingerprint.clone()))
        }
        Some(AccessError::KeyPassphrase) => ("passphrase", None),
        Some(AccessError::Authentication) => ("password", None),
        Some(AccessError::SudoPassword) => ("sudo", None),
        _ => ("error", None),
    };
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(ApiError {
            message: error.to_string(),
            kind: kind.into(),
            fingerprint,
        }),
    )
        .into_response()
}

fn credentials(access: AccessRequest) -> (Credentials, HostTrust) {
    (
        Credentials {
            password: access.password.map(Into::into),
            key_passphrase: access.key_passphrase.map(Into::into),
            sudo_password: access.sudo_password.map(Into::into),
            certificate_token: None,
        },
        HostTrust {
            approved_fingerprint: access.approved_fingerprint,
        },
    )
}

async fn boundary(State(app): State<App>, request: Request, next: Next) -> Response {
    let origin = request
        .headers()
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok());
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    let rejected = if host != Some(&app.host)
        || origin.is_some_and(|value| value != app.origin)
        || (request.method() != Method::GET && origin != Some(&app.origin))
    {
        Some(problem(
            StatusCode::FORBIDDEN,
            "This request did not originate from the local dashboard.",
        ))
    } else if request.uri().path().starts_with("/api/") && request.uri().path() != "/api/session" {
        let cookie = request
            .headers()
            .get(header::COOKIE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| {
                value
                    .split(';')
                    .find_map(|part| part.trim().strip_prefix("homelab_session="))
            });
        let auth = app.auth.lock().await;
        let valid = auth.session.as_ref().is_some_and(|(value, expires)| {
            cookie == Some(value.as_str()) && *expires > Instant::now()
        });
        (!valid).then(|| {
            problem(
                StatusCode::UNAUTHORIZED,
                "Open the dashboard with the launch link from `homelab serve`.",
            )
        })
    } else {
        None
    };
    let mut response = match rejected {
        Some(response) => response,
        None => next.run(request).await,
    };
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("content-security-policy", HeaderValue::from_str(&format!(
        "default-src 'self'; script-src 'nonce-{}'; style-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'", app.nonce
    )).unwrap());
    response
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Launch {
    token: String,
}

async fn launch(State(app): State<App>, Json(body): Json<Launch>) -> Response {
    let mut auth = app.auth.lock().await;
    if !auth
        .launch
        .as_ref()
        .is_some_and(|(token, expires)| token == &body.token && *expires > Instant::now())
    {
        return problem(
            StatusCode::UNAUTHORIZED,
            "The launch link has expired or was already used. Restart `homelab serve` for a new link.",
        );
    }
    auth.launch = None;
    let session = token();
    auth.session = Some((
        session.clone(),
        Instant::now() + Duration::from_secs(8 * 3600),
    ));
    (
        [(
            header::SET_COOKIE,
            format!("homelab_session={session}; HttpOnly; SameSite=Strict; Path=/; Max-Age=28800"),
        )],
        Json(true),
    )
        .into_response()
}

async fn profiles(State(app): State<App>) -> Response {
    match app.controller.profiles() {
        Ok(profiles) => Json(profiles).into_response(),
        Err(error) => failure(error),
    }
}

// Send invalidations only. The authenticated APIs supply the data.
async fn events(State(app): State<App>) -> Response {
    let Some((_, expiry)) = app.auth.lock().await.session.clone() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let stop = app.stop.clone();
    let stream = futures_util::stream::unfold(app.events.subscribe(), move |mut rx| {
        let stop = stop.clone();
        async move {
            if stop.load(Ordering::Relaxed)
                || !matches!(
                    tokio::time::timeout_at(expiry.into(), rx.changed()).await,
                    Ok(Ok(()))
                )
                || stop.load(Ordering::Relaxed)
                || Instant::now() >= expiry
            {
                return None;
            }
            Some((
                Ok::<_, std::convert::Infallible>(Event::default().data("sync")),
                rx,
            ))
        }
    });
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    profile: String,
}

// Coalesce simultaneous automatic reads. Explicit SSH actions bypass this lookup.
async fn observe(State(app): State<App>, Json(query): Json<Observation>) -> Response {
    let _reading = app.observations.lock().await;
    let (_, profile) = match app.controller.profile(&query.profile) {
        Ok(value) => value,
        Err(error) => return failure(error),
    };
    let now = homelab_core::now();
    {
        let snapshots = app.snapshots.lock().await;
        if let Some((id, snapshot)) = snapshots
            .iter()
            .filter(|(_, snapshot)| {
                snapshot.profile.name == profile.name
                    && snapshot.profile.effective == profile.effective
                    && now.saturating_sub(snapshot.report.observed_at) < 15
            })
            .max_by_key(|(_, snapshot)| snapshot.report.observed_at)
        {
            return Json(SnapshotView {
                id: id.clone(),
                profile,
                report: snapshot.report.clone(),
            })
            .into_response();
        }
    }
    inspect(
        State(app.clone()),
        Json(InspectRequest {
            profile: query.profile,
            access: AccessRequest::default(),
        }),
    )
    .await
}

async fn inspect(State(app): State<App>, Json(body): Json<InspectRequest>) -> Response {
    let Ok(_operation) = app.operation.try_lock() else {
        return problem(
            StatusCode::CONFLICT,
            "Another inspection or adoption is running. Try again shortly.",
        );
    };
    let (credentials, trust) = credentials(body.access);
    match app
        .controller
        .inspect(&body.profile, &credentials, trust)
        .await
    {
        Ok(mut snapshot) => {
            let sample =
                homelab_core::health::sample(&snapshot.profile.effective, &snapshot.report, None);
            if app
                .health
                .record(&snapshot.profile.effective, &sample)
                .is_err()
            {
                snapshot
                    .report
                    .warnings
                    .push("The local health history could not be saved.".into());
            }
            let id = token();
            let view = SnapshotView {
                id: id.clone(),
                profile: snapshot.profile.clone(),
                report: snapshot.report.clone(),
            };
            let mut snapshots = app.snapshots.lock().await;
            snapshots.retain(|_, snapshot| {
                homelab_core::now().saturating_sub(snapshot.report.observed_at) <= 120
            });
            if snapshots.len() >= 32 {
                snapshots.clear();
            }
            snapshots.insert(id, snapshot);
            app.events.send_replace(());
            Json(view).into_response()
        }
        Err(error) => failure(error),
    }
}

async fn adopt(State(app): State<App>, Json(body): Json<AdoptRequest>) -> Response {
    let Ok(_operation) = app.operation.try_lock() else {
        return problem(
            StatusCode::CONFLICT,
            "Another inspection or adoption is running. Try again shortly.",
        );
    };
    let Some(snapshot) = app.snapshots.lock().await.get(&body.snapshot).cloned() else {
        return problem(
            StatusCode::CONFLICT,
            "This observation expired. Inspect the Pi again.",
        );
    };
    let (credentials, trust) = credentials(body.access);
    match app
        .controller
        .adopt(&snapshot, &body.selection, &credentials, trust)
        .await
    {
        Ok(()) => {
            app.snapshots.lock().await.clear();
            app.events.send_replace(());
            Json(true).into_response()
        }
        Err(error) => failure(error),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MonitorRequest {
    snapshot: String,
    action: homelab_core::monitor::Action,
    revision: Option<String>,
    access: AccessRequest,
}

async fn pi_monitor(State(app): State<App>, Json(body): Json<MonitorRequest>) -> Response {
    let Some(snapshot) = app.snapshots.lock().await.get(&body.snapshot).cloned() else {
        return problem(StatusCode::CONFLICT, "Inspect the Pi again.");
    };
    if homelab_core::now().saturating_sub(snapshot.report.observed_at) > 120 {
        return problem(
            StatusCode::CONFLICT,
            "Review expired. Inspect the Pi again.",
        );
    }
    let Some(revision) = body.revision else {
        return match homelab_core::monitor::review(&snapshot, body.action).await {
            Ok((plan, _)) => Json(plan).into_response(),
            Err(err) => failure(err),
        };
    };
    let Ok(_guard) = app.operation.try_lock() else {
        return problem(StatusCode::CONFLICT, "Another operation is running.");
    };
    let (credentials, trust) = credentials(body.access);
    match app
        .controller
        .monitor(&snapshot, body.action, &revision, &credentials, trust)
        .await
    {
        Ok(message) => {
            if body.action != homelab_core::monitor::Action::Status {
                app.snapshots.lock().await.remove(&body.snapshot);
                app.events.send_replace(());
            }
            Json(message).into_response()
        }
        Err(err) => failure(err),
    }
}

async fn plan(State(app): State<App>, Json(body): Json<PlanRequest>) -> Response {
    let Some(snapshot) = app.snapshots.lock().await.get(&body.snapshot).cloned() else {
        return problem(
            StatusCode::CONFLICT,
            "This observation expired. Inspect the Pi again.",
        );
    };
    match app.controller.plan(&snapshot, body.reconcile) {
        Ok(reviewed) => {
            let id = token();
            let view = PlanView {
                id: id.clone(),
                plan: reviewed.view.clone(),
            };
            let mut plans = app.plans.lock().await;
            plans
                .retain(|_, plan| homelab_core::now().saturating_sub(plan.view.observed_at) <= 120);
            if plans.len() >= 32 {
                plans.clear();
            }
            plans.insert(id, reviewed);
            Json(view).into_response()
        }
        Err(error) => failure(error),
    }
}

async fn apply(State(app): State<App>, Json(body): Json<ApplyRequest>) -> Response {
    let Ok(guard) = app.operation.clone().try_lock_owned() else {
        return problem(StatusCode::CONFLICT, "Another operation is running.");
    };
    let Some(plan) = app.plans.lock().await.get(&body.plan).cloned() else {
        return problem(
            StatusCode::CONFLICT,
            "This plan expired. Review a new plan.",
        );
    };
    let (mut credentials, trust) = credentials(body.access);
    credentials.certificate_token = body.certificate_token.map(Into::into);
    let stop = Arc::new(AtomicBool::new(false));
    {
        let mut active = app.active.lock().await;
        if app.stop.load(Ordering::Relaxed) {
            return problem(StatusCode::CONFLICT, "The controller is shutting down.");
        }
        *active = Some(ActiveOperation {
            id: token(),
            profile: plan.view.profile.clone(),
            stop: stop.clone(),
        });
    }
    // The task owns the operation guard. A disconnected browser cannot cancel it.
    app.events.send_replace(());
    let task = tokio::spawn(async move {
        let _guard = guard;
        let result = app
            .controller
            .apply(&plan, &app.history, &credentials, trust, stop)
            .await;
        if result.is_ok() {
            app.plans.lock().await.remove(&body.plan);
            app.snapshots.lock().await.clear();
        }
        *app.active.lock().await = None;
        app.events.send_replace(());
        result
    });
    match task.await {
        Ok(Ok(record)) => Json(record).into_response(),
        Ok(Err(error)) => failure(error),
        Err(_) => problem(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Operation interrupted. Inspect actual state and operation history.",
        ),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateQuery {
    #[serde(default)]
    previews: bool,
}

async fn updates(Json(body): Json<UpdateQuery>) -> Response {
    match homelab_core::updates::check(body.previews).await {
        Ok(catalog) => Json(catalog).into_response(),
        Err(error) => failure(error),
    }
}

async fn upgrade_plan(
    State(app): State<App>,
    Json(body): Json<homelab_model::UpgradeRequest>,
) -> Response {
    let Some(snapshot) = app.snapshots.lock().await.get(&body.snapshot).cloned() else {
        return problem(
            StatusCode::CONFLICT,
            "Inspect the Pi before reviewing an upgrade.",
        );
    };
    let result = match homelab_core::updates::check(false).await {
        Ok(catalog) => app
            .controller
            .upgrade_plan(&snapshot, &catalog, body.tailscale, body.caddy),
        Err(error) => Err(error),
    };
    match result {
        Ok(reviewed) => {
            let id = token();
            let view = PlanView {
                id: id.clone(),
                plan: reviewed.view.clone(),
            };
            if reviewed.view.steps.is_empty() {
                return Json(view).into_response();
            }
            let mut plans = app.plans.lock().await;
            plans
                .retain(|_, plan| homelab_core::now().saturating_sub(plan.view.observed_at) <= 120);
            if plans.len() >= 32 {
                plans.clear();
            }
            plans.insert(id, reviewed);
            Json(view).into_response()
        }
        Err(error) => failure(error),
    }
}

async fn active_operation(State(app): State<App>) -> Response {
    let active = app.active.lock().await;
    Json(
        active
            .as_ref()
            .map(|active| homelab_model::ActiveOperationView {
                id: active.id.clone(),
                profile: active.profile.clone(),
                stop_requested: active.stop.load(Ordering::Relaxed),
            }),
    )
    .into_response()
}

async fn stop_operation(
    State(app): State<App>,
    Json(body): Json<homelab_model::StopOperation>,
) -> Response {
    let active = app.active.lock().await;
    let Some(active) = active.as_ref().filter(|active| active.id == body.id) else {
        return problem(
            StatusCode::CONFLICT,
            "This operation is no longer running. Refresh operation history.",
        );
    };
    active.stop.store(true, Ordering::Relaxed);
    app.events.send_replace(());
    Json(true).into_response()
}

async fn history(State(app): State<App>) -> Response {
    if let Ok(guard) = app.history.lock()
        && let Err(error) = app.history.recover(&guard)
    {
        return failure(error);
    }
    match app.history.list() {
        Ok(records) => Json(records).into_response(),
        Err(error) => failure(error),
    }
}

async fn clear_history(State(app): State<App>) -> Response {
    match app.history.clear() {
        Ok(()) => {
            app.events.send_replace(());
            Json(true).into_response()
        }
        Err(error) => failure(error),
    }
}

async fn verify(State(app): State<App>, Json(body): Json<InspectRequest>) -> Response {
    let Ok(_operation) = app.operation.try_lock() else {
        return problem(StatusCode::CONFLICT, "Another operation is running.");
    };
    let (_, view) = match app.controller.profile(&body.profile) {
        Ok(profile) => profile,
        Err(error) => return failure(error),
    };
    let (credentials, trust) = credentials(body.access);
    match homelab_core::verify::verify(&view.effective, &credentials, trust).await {
        Ok(report) => Json(report).into_response(),
        Err(error) => failure(error),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HealthQuery {
    profile: String,
    #[serde(default)]
    days: Option<u16>,
}

async fn health_history(State(app): State<App>, Json(body): Json<HealthQuery>) -> Response {
    let result = app
        .controller
        .profile(&body.profile)
        .and_then(|(_, view)| app.health.list(&view.effective, body.days.unwrap_or(1)));
    match result {
        Ok(history) => Json(history).into_response(),
        Err(error) => failure(error),
    }
}

async fn clear_health(State(app): State<App>, Json(body): Json<HealthQuery>) -> Response {
    let Ok(_guard) = app.operation.try_lock() else {
        return problem(
            StatusCode::CONFLICT,
            "Wait for the current operation before clearing health history.",
        );
    };
    let result = app
        .controller
        .profile(&body.profile)
        .and_then(|(_, view)| app.health.clear(&view.effective));
    match result {
        Ok(()) => {
            app.events.send_replace(());
            Json(true).into_response()
        }
        Err(error) => failure(error),
    }
}

async fn diagnose(State(app): State<App>, Json(body): Json<InspectRequest>) -> Response {
    let Ok(_guard) = app.operation.try_lock() else {
        return problem(StatusCode::CONFLICT, "Another operation is running.");
    };
    let (_, view) = match app.controller.profile(&body.profile) {
        Ok(profile) => profile,
        Err(error) => return failure(error),
    };
    let (credentials, trust) = credentials(body.access);
    match homelab_core::health::collect(&view.effective, &credentials, trust).await {
        Ok(sample) => match app.health.record(&view.effective, &sample) {
            Ok(()) => {
                app.events.send_replace(());
                Json(sample).into_response()
            }
            Err(error) => failure(error),
        },
        Err(error) => failure(error),
    }
}

async fn monitor(app: App) {
    let mut attempted = HashMap::<String, Instant>::new();
    while !app.stop.load(Ordering::Relaxed) {
        monitor_once(&app, &mut attempted).await;
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn monitor_once(app: &App, attempted: &mut HashMap<String, Instant>) {
    if let Ok(profiles) = app.controller.profiles() {
        attempted.retain(|name, _| {
            profiles
                .iter()
                .any(|p| &p.name == name && p.effective.monitoring.enabled)
        });
        for profile in profiles
            .into_iter()
            .filter(|p| p.effective.monitoring.enabled)
        {
            if app.stop.load(Ordering::Relaxed) {
                break;
            }
            if attempted.get(&profile.name).is_some_and(|at| {
                at.elapsed().as_secs() < profile.effective.monitoring.interval_seconds
            }) {
                continue;
            }
            let Ok(_operation) = app.operation.try_lock() else {
                break;
            };
            // Also avoid sampling during a CLI operation in this state directory.
            let Ok(_guard) = app.history.lock() else {
                break;
            };
            attempted.insert(profile.name.clone(), Instant::now());
            let result = tokio::time::timeout(
                Duration::from_secs(180),
                homelab_core::health::collect(
                    &profile.effective,
                    &Credentials::default(),
                    HostTrust::default(),
                ),
            )
            .await;
            let sample = match result {
                Ok(Ok(sample)) => sample,
                Ok(Err(error)) => homelab_core::health::unavailable(Some(&error)),
                Err(_) => homelab_core::health::unavailable(None),
            };
            // A storage failure must not terminate monitoring of the remaining profiles.
            if let Err(error) = app.health.record(&profile.effective, &sample) {
                eprintln!("Cannot save local health history: {error}");
            } else {
                app.events.send_replace(());
            }
        }
    }
}

async fn configuration(State(app): State<App>) -> Response {
    match homelab_core::config::view(&app.controller.config_path) {
        Ok(config) => Json(config).into_response(),
        Err(error) => failure(error),
    }
}

async fn save_configuration(
    State(app): State<App>,
    Json(body): Json<homelab_model::SaveConfiguration>,
) -> Response {
    let Ok(_guard) = app.operation.try_lock() else {
        return problem(
            StatusCode::CONFLICT,
            "Wait for the current operation before editing configuration.",
        );
    };
    match homelab_core::config::edit(&app.controller.config_path, &body) {
        Ok(()) => {
            app.snapshots.lock().await.clear();
            app.plans.lock().await.clear();
            app.events.send_replace(());
            Json(true).into_response()
        }
        Err(error) => failure(error),
    }
}

async fn save_profile(
    State(app): State<App>,
    Json(body): Json<homelab_model::SaveProfile>,
) -> Response {
    let Ok(_guard) = app.operation.try_lock() else {
        return problem(
            StatusCode::CONFLICT,
            "Wait for the current operation before editing configuration.",
        );
    };
    match homelab_core::config::edit_profile(&app.controller.config_path, &body) {
        Ok(()) => {
            app.snapshots.lock().await.clear();
            app.plans.lock().await.clear();
            app.events.send_replace(());
            Json(true).into_response()
        }
        Err(error) => failure(error),
    }
}

async fn export_setup(
    State(app): State<App>,
    Json(body): Json<homelab_model::ExportSetup>,
) -> Response {
    let result = (|| -> anyhow::Result<_> {
        let (saved, _) = app.controller.profile(&body.profile)?;
        Ok(homelab_model::SetupText {
            text: homelab_core::recipe::text(&saved)?,
        })
    })();
    match result {
        Ok(recipe) => Json(recipe).into_response(),
        Err(error) => failure(error),
    }
}

async fn review_setup(Json(body): Json<homelab_model::ReviewSetup>) -> Response {
    match homelab_core::recipe::import(&body.text, &body.connection) {
        Ok(profile) => Json(profile).into_response(),
        Err(error) => failure(error),
    }
}

async fn asset(State(app): State<App>, request: Request) -> Response {
    let path = request.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let Some(asset) = Assets::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let data = if path == "index.html" {
        let text = String::from_utf8_lossy(&asset.data)
            .replace("<script", &format!("<script nonce=\"{}\"", app.nonce));
        text.into_bytes()
    } else {
        asset.data.into_owned()
    };
    let mime = mime_guess::from_path(path)
        .first_or_octet_stream()
        .to_string();
    ([(header::CONTENT_TYPE, mime)], Body::from(data)).into_response()
}

fn router(app: App) -> Router {
    Router::new()
        .route("/api/session", post(launch))
        .route("/api/events", get(events))
        .route("/api/observe", post(observe))
        .route("/api/profiles", get(profiles))
        .route("/api/profiles/save", post(save_profile))
        .route("/api/recipes/export", post(export_setup))
        .route("/api/recipes/review", post(review_setup))
        .route("/api/inspect", post(inspect))
        .route("/api/adopt", post(adopt))
        .route("/api/plan", post(plan))
        .route("/api/apply", post(apply))
        .route("/api/operation", get(active_operation))
        .route("/api/operation/stop", post(stop_operation))
        .route("/api/history", get(history))
        .route("/api/history/clear", post(clear_history))
        .route("/api/verify", post(verify))
        .route("/api/monitor", post(pi_monitor))
        .route("/api/updates", post(updates))
        .route("/api/upgrades/plan", post(upgrade_plan))
        .route("/api/diagnose", post(diagnose))
        .route("/api/health", post(health_history))
        .route("/api/health/clear", post(clear_health))
        .route(
            "/api/configuration",
            get(configuration).post(save_configuration),
        )
        .fallback(get(asset))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .layer(middleware::from_fn_with_state(app.clone(), boundary))
        .with_state(app)
}

async fn bind_dashboard(
    port: Option<u16>,
    preferred: u16,
) -> std::io::Result<tokio::net::TcpListener> {
    use std::{io::ErrorKind, net::Ipv4Addr};
    use tokio::net::TcpListener;

    let bind = |port| TcpListener::bind((Ipv4Addr::LOCALHOST, port));
    match bind(port.unwrap_or(preferred)).await {
        Err(error) if port.is_none() && error.kind() == ErrorKind::AddrInUse => bind(0).await,
        result => result,
    }
}

fn dashboard_host(port: u16, use_ip: bool) -> String {
    let name = if use_ip {
        "127.0.0.1"
    } else {
        "homelab.localhost"
    };
    // Browsers omit the default HTTP port in Host and Origin.
    if port == 80 {
        name.into()
    } else {
        format!("{name}:{port}")
    }
}

pub async fn serve(
    controller: Controller,
    history: History,
    health: homelab_core::health::HealthStore,
    port: Option<u16>,
    use_ip: bool,
    no_open: bool,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        Assets::get("index.html").is_some(),
        "Dashboard assets are missing. Run pnpm dashboard:build first."
    );
    let listener = bind_dashboard(port, 8080).await?;
    let host = dashboard_host(listener.local_addr()?.port(), use_ip);
    let launch = token();
    let origin = format!("http://{host}");
    let url = format!("{origin}/#token={launch}");
    let (events, _) = watch::channel(());
    let notify = events.clone();
    let app = App {
        controller,
        origin,
        host,
        nonce: token(),
        auth: Arc::new(Mutex::new(Authentication {
            launch: Some((launch, Instant::now() + Duration::from_secs(120))),
            session: None,
        })),
        snapshots: Default::default(),
        observations: Default::default(),
        events,
        operation: Default::default(),
        plans: Default::default(),
        history: history.with_save_listener(move || {
            notify.send_replace(());
        }),
        stop: Default::default(),
        active: Default::default(),
        health,
    };
    println!("Open the dashboard (single-use link, valid for two minutes):\n{url}");
    if !no_open {
        let _ = open::that_detached(&url);
    }
    let stop = app.stop.clone();
    let active = app.active.clone();
    let shutdown = app.events.clone();
    let operation = app.operation.clone();
    let monitoring = tokio::spawn(monitor(app.clone()));
    let result = axum::serve(listener, router(app))
        .with_graceful_shutdown(async move {
            let _ = tokio::signal::ctrl_c().await;
            stop.store(true, Ordering::Relaxed);
            shutdown.send_replace(());
            if let Some(active) = active.lock().await.as_ref() {
                active.stop.store(true, Ordering::Relaxed);
            }
        })
        .await;
    monitoring.abort();
    let _ = monitoring.await;
    result?;
    let _guard = operation.lock().await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn only_an_implicit_port_can_fall_back() {
        let first = bind_dashboard(Some(0), 8080).await.unwrap();
        let busy = first.local_addr().unwrap().port();
        let fallback = bind_dashboard(None, busy)
            .await
            .unwrap()
            .local_addr()
            .unwrap();
        assert!(fallback.ip().is_loopback());
        assert_ne!(fallback.port(), busy);
        assert_eq!(
            bind_dashboard(Some(busy), busy).await.unwrap_err().kind(),
            std::io::ErrorKind::AddrInUse
        );
    }

    #[tokio::test]
    async fn named_dashboard_only_accepts_its_own_origin() {
        let (_dir, mut app) = fixture();
        app.host = dashboard_host(8080, false);
        app.origin = format!("http://{}", app.host);
        let router = router(app);
        for (host, origin, expected) in [
            (
                "homelab.localhost:8080",
                "http://127.0.0.1:8080",
                StatusCode::FORBIDDEN,
            ),
            (
                "other.localhost:8080",
                "http://homelab.localhost:8080",
                StatusCode::FORBIDDEN,
            ),
            (
                "homelab.localhost:8080",
                "http://homelab.localhost:8080",
                StatusCode::OK,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(request(Method::GET, "/", host, Some(origin), None, ""))
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
        }
    }

    fn fixture() -> (tempfile::TempDir, App) {
        let dir = tempfile::tempdir().unwrap();
        let app = App {
            controller: Controller {
                config_path: dir.path().join("config.toml"),
            },
            origin: "http://127.0.0.1:4321".into(),
            host: dashboard_host(4321, true),
            nonce: "test-nonce".into(),
            auth: Arc::new(Mutex::new(Authentication {
                launch: Some((
                    "launch-token".into(),
                    Instant::now() + Duration::from_secs(120),
                )),
                session: None,
            })),
            snapshots: Default::default(),
            observations: Default::default(),
            events: watch::channel(()).0,
            operation: Default::default(),
            plans: Default::default(),
            history: History::new(dir.path().join("state")),
            stop: Default::default(),
            active: Default::default(),
            health: homelab_core::health::HealthStore::new(dir.path().join("state")),
        };
        (dir, app)
    }

    fn request(
        method: Method,
        path: &str,
        host: &str,
        origin: Option<&str>,
        cookie: Option<&str>,
        body: &str,
    ) -> Request {
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, host)
            .header(header::CONTENT_TYPE, "application/json");
        if let Some(origin) = origin {
            builder = builder.header(header::ORIGIN, origin);
        }
        if let Some(cookie) = cookie {
            builder = builder.header(header::COOKIE, cookie);
        }
        builder.body(Body::from(body.to_owned())).unwrap()
    }

    #[tokio::test]
    async fn launch_is_single_use_and_session_is_httponly() {
        let (_dir, app) = fixture();
        let router = router(app);
        let response = router
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/session",
                "127.0.0.1:4321",
                Some("http://127.0.0.1:4321"),
                None,
                r#"{"token":"launch-token"}"#,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let cookie = response.headers()[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Strict"));
        let cookie = cookie.split(';').next().unwrap().to_owned();
        let replay = router
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/session",
                "127.0.0.1:4321",
                Some("http://127.0.0.1:4321"),
                None,
                r#"{"token":"launch-token"}"#,
            ))
            .await
            .unwrap();
        assert_eq!(replay.status(), StatusCode::UNAUTHORIZED);
        let profiles = router
            .oneshot(request(
                Method::GET,
                "/api/profiles",
                "127.0.0.1:4321",
                None,
                Some(&cookie),
                "",
            ))
            .await
            .unwrap();
        assert_eq!(profiles.status(), StatusCode::OK);
        assert_eq!(profiles.headers()[header::CACHE_CONTROL], "no-store");
        let body = profiles.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&body[..], b"[]");
    }

    #[tokio::test]
    async fn rejects_unauthenticated_cross_origin_and_rebinding_requests() {
        let (_dir, app) = fixture();
        app.auth.lock().await.session =
            Some(("session".into(), Instant::now() + Duration::from_secs(60)));
        let router = router(app);
        for (method, path, host, origin, cookie, expected) in [
            (
                Method::GET,
                "/api/profiles",
                "127.0.0.1:4321",
                None,
                None,
                StatusCode::UNAUTHORIZED,
            ),
            (
                Method::GET,
                "/",
                "evil.example:4321",
                None,
                None,
                StatusCode::FORBIDDEN,
            ),
            (
                Method::POST,
                "/api/inspect",
                "127.0.0.1:4321",
                None,
                Some("homelab_session=session"),
                StatusCode::FORBIDDEN,
            ),
            (
                Method::POST,
                "/api/adopt",
                "127.0.0.1:4321",
                Some("http://evil.example"),
                Some("homelab_session=session"),
                StatusCode::FORBIDDEN,
            ),
            (
                Method::POST,
                "/api/session",
                "127.0.0.1:4321",
                Some("http://evil.example"),
                None,
                StatusCode::FORBIDDEN,
            ),
        ] {
            let response = router
                .clone()
                .oneshot(request(method, path, host, origin, cookie, "{}"))
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
            assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        }
    }

    #[tokio::test]
    async fn expired_launch_and_session_are_rejected() {
        let (_dir, app) = fixture();
        {
            let mut auth = app.auth.lock().await;
            auth.launch = Some((
                "launch-token".into(),
                Instant::now() - Duration::from_secs(1),
            ));
            auth.session = Some(("session".into(), Instant::now() - Duration::from_secs(1)));
        }
        let router = router(app);
        let response = router
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/session",
                "127.0.0.1:4321",
                Some("http://127.0.0.1:4321"),
                None,
                r#"{"token":"launch-token"}"#,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        let response = router
            .oneshot(request(
                Method::GET,
                "/api/profiles",
                "127.0.0.1:4321",
                None,
                Some("homelab_session=session"),
                "",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn rejects_oversize_bodies_and_protects_all_mutation_routes() {
        let (_dir, app) = fixture();
        let router = router(app);
        let body = format!(r#"{{"token":"{}"}}"#, "x".repeat(17 * 1024));
        let response = router
            .clone()
            .oneshot(request(
                Method::POST,
                "/api/session",
                "127.0.0.1:4321",
                Some("http://127.0.0.1:4321"),
                None,
                &body,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        for path in [
            "/api/operation/stop",
            "/api/observe",
            "/api/profiles/save",
            "/api/recipes/review",
            "/api/recipes/export",
            "/api/apply",
            "/api/configuration",
            "/api/history/clear",
            "/api/plan",
            "/api/upgrades/plan",
            "/api/updates",
            "/api/diagnose",
            "/api/health",
            "/api/health/clear",
        ] {
            let response = router
                .clone()
                .oneshot(request(
                    Method::POST,
                    path,
                    "127.0.0.1:4321",
                    Some("http://127.0.0.1:4321"),
                    None,
                    "{}",
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
    }

    #[tokio::test]
    async fn recipe_review_is_local_and_import_is_revision_checked() {
        use homelab_model::*;
        let (_dir, app) = fixture();
        app.auth.lock().await.session =
            Some(("session".into(), Instant::now() + Duration::from_secs(60)));
        let config_path = app.controller.config_path.clone();
        let settings: Settings =
            toml::from_str(include_str!("../../../examples/homelab.toml")).unwrap();
        homelab_core::config::save(&config_path, &settings).unwrap();
        let router = router(app);
        let call = |path: &str, body: serde_json::Value| {
            let router = router.clone();
            let request = request(
                Method::POST,
                path,
                "127.0.0.1:4321",
                Some("http://127.0.0.1:4321"),
                Some("homelab_session=session"),
                &body.to_string(),
            );
            async move { router.oneshot(request).await.unwrap() }
        };
        let response = call("/api/recipes/export", serde_json::json!({"profile":"pi"})).await;
        assert_eq!(response.status(), StatusCode::OK);
        let recipe: SetupText =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert!(!recipe.text.contains("identity_file"));
        assert!(!recipe.text.contains("raspberrypi.local"));
        let mut connection = settings.profiles["pi"].clone();
        connection.host = "replacement.invalid".into();
        connection.baseline = Some("must-not-copy".into());
        let response = call(
            "/api/recipes/review",
            serde_json::json!({"text":recipe.text,"connection":connection}),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let profile: Profile =
            serde_json::from_slice(&response.into_body().collect().await.unwrap().to_bytes())
                .unwrap();
        assert!(profile.baseline.is_none());
        assert_eq!(profile.host, "replacement.invalid");
        assert_eq!(
            homelab_core::config::load(&config_path)
                .unwrap()
                .profiles
                .len(),
            1
        );
        let request = serde_json::json!({
            "revision": homelab_core::config::view(&config_path).unwrap().revision,
            "name": "replacement", "profile":profile, "create":true,
        });
        assert_eq!(
            call("/api/profiles/save", request.clone()).await.status(),
            StatusCode::OK
        );
        assert_eq!(
            call("/api/profiles/save", request).await.status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        let response = call(
            "/api/recipes/review",
            serde_json::json!({
                "text":"version = 1\ncf_api_token = \"secret-value\"", "connection":connection,
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert!(!String::from_utf8_lossy(&body).contains("secret-value"));
    }

    #[tokio::test]
    async fn event_stream_requires_authentication_and_closes_on_shutdown() {
        let (_dir, app) = fixture();
        let routes = router(app.clone());
        let get = |cookie| request(Method::GET, "/api/events", &app.host, None, cookie, "");
        let denied = routes.clone().oneshot(get(None)).await.unwrap();
        assert_eq!(denied.status(), StatusCode::UNAUTHORIZED);
        app.auth.lock().await.session =
            Some(("session".into(), Instant::now() + Duration::from_secs(60)));
        let response = routes
            .oneshot(get(Some("homelab_session=session")))
            .await
            .unwrap();
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "text/event-stream"
        );
        let mut body = response.into_body();
        app.events.send_replace(());
        let frame = tokio::time::timeout(Duration::from_secs(1), body.frame())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(frame.data_ref().unwrap().as_ref(), b"data: sync\n\n");
        app.stop.store(true, Ordering::Relaxed);
        app.events.send_replace(());
        assert!(
            tokio::time::timeout(Duration::from_secs(1), body.frame())
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn tabs_share_only_fresh_observations_of_the_same_profile() {
        let (_dir, app) = fixture();
        let mut settings: homelab_model::Settings =
            toml::from_str(include_str!("../../../examples/homelab.toml")).unwrap();
        homelab_core::config::save(&app.controller.config_path, &settings).unwrap();
        let (saved, profile) = app.controller.profile("pi").unwrap();
        let report = serde_json::from_value(serde_json::json!({
            "observed_at":homelab_core::now(), "hostname":"pi", "architecture":"aarch64",
            "pi_os":true, "compatible":true, "incompatible":[], "warnings":[],
            "services":homelab_model::Services::default()
        }))
        .unwrap();
        let snapshot = app.controller.snapshot(saved, profile, report);
        app.snapshots.lock().await.insert("shared".into(), snapshot);
        // Hold the SSH lock. A cache miss must return a conflict, never contact a device.
        let _operation = app.operation.lock().await;
        let tab = || {
            observe(
                State(app.clone()),
                Json(Observation {
                    profile: "pi".into(),
                }),
            )
        };
        let (first, second) = tokio::join!(tab(), tab());
        for response in [first, second] {
            let data = response.into_body().collect().await.unwrap().to_bytes();
            assert_eq!(
                serde_json::from_slice::<SnapshotView>(&data).unwrap().id,
                "shared"
            );
        }
        settings.profiles.get_mut("pi").unwrap().port = 2222;
        homelab_core::config::save(&app.controller.config_path, &settings).unwrap();
        assert_eq!(tab().await.status(), StatusCode::CONFLICT);
        settings.profiles.get_mut("pi").unwrap().port = 22;
        homelab_core::config::save(&app.controller.config_path, &settings).unwrap();
        app.snapshots
            .lock()
            .await
            .get_mut("shared")
            .unwrap()
            .report
            .observed_at -= 16;
        assert_eq!(tab().await.status(), StatusCode::CONFLICT);
    }

    #[tokio::test]
    async fn monitoring_is_opt_in_pauses_during_operations_and_deduplicates_failures() {
        let (_directory, app) = fixture();
        let mut settings: homelab_model::Settings =
            toml::from_str(include_str!("../../../examples/homelab.toml")).unwrap();
        let profile = settings.profiles.get_mut("pi").unwrap();
        // A closed local port fails immediately without reaching any real device.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        profile.host = "127.0.0.1".into();
        profile.port = listener.local_addr().unwrap().port();
        drop(listener);
        homelab_core::config::save(&app.controller.config_path, &settings).unwrap();
        let mut attempted = HashMap::new();
        monitor_once(&app, &mut attempted).await;
        assert!(attempted.is_empty());
        settings.profiles.get_mut("pi").unwrap().monitoring.enabled = true;
        homelab_core::config::save(&app.controller.config_path, &settings).unwrap();
        let operation = app.operation.lock().await;
        monitor_once(&app, &mut attempted).await;
        assert!(attempted.is_empty());
        drop(operation);
        let lock = app.history.lock().unwrap();
        monitor_once(&app, &mut attempted).await;
        assert!(attempted.is_empty());
        drop(lock);
        monitor_once(&app, &mut attempted).await;
        let at = attempted["pi"];
        monitor_once(&app, &mut attempted).await;
        assert_eq!(attempted["pi"], at);
        let profile = &settings.profiles["pi"];
        let history = app.health.list(profile, 1).unwrap();
        assert_eq!(history.alerts.len(), 1);
        assert_eq!(history.alerts[0].diagnostic.code, "connection");
        attempted.clear();
        monitor_once(&app, &mut attempted).await;
        assert_eq!(app.health.list(profile, 1).unwrap().alerts.len(), 1);
        app.stop.store(true, Ordering::Relaxed);
        attempted.clear();
        monitor_once(&app, &mut attempted).await;
        assert!(attempted.is_empty());
    }

    #[tokio::test]
    async fn stop_targets_only_the_current_operation_and_does_not_stop_the_server() {
        let (_dir, app) = fixture();
        app.auth.lock().await.session =
            Some(("session".into(), Instant::now() + Duration::from_secs(60)));
        let stop = Arc::new(AtomicBool::new(false));
        *app.active.lock().await = Some(ActiveOperation {
            id: "current".into(),
            profile: "pi".into(),
            stop: stop.clone(),
        });
        let router = router(app.clone());
        for (id, expected) in [
            ("previous", StatusCode::CONFLICT),
            ("current", StatusCode::OK),
            ("current", StatusCode::OK),
        ] {
            let response = router
                .clone()
                .oneshot(request(
                    Method::POST,
                    "/api/operation/stop",
                    "127.0.0.1:4321",
                    Some("http://127.0.0.1:4321"),
                    Some("homelab_session=session"),
                    &serde_json::json!({"id":id}).to_string(),
                ))
                .await
                .unwrap();
            assert_eq!(response.status(), expected);
            assert_eq!(stop.load(Ordering::Relaxed), id == "current");
            assert!(!app.stop.load(Ordering::Relaxed));
        }
        let next_stop = Arc::new(AtomicBool::new(false));
        *app.active.lock().await = Some(ActiveOperation {
            id: "next".into(),
            profile: "pi".into(),
            stop: next_stop.clone(),
        });
        let response = router
            .oneshot(request(
                Method::POST,
                "/api/operation/stop",
                "127.0.0.1:4321",
                Some("http://127.0.0.1:4321"),
                Some("homelab_session=session"),
                r#"{"id":"current"}"#,
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CONFLICT);
        assert!(!next_stop.load(Ordering::Relaxed));
    }

    #[tokio::test]
    async fn embedded_assets_have_a_csp_nonce_and_unknown_paths_are_not_spa_fallbacks() {
        let (_dir, app) = fixture();
        let router = router(app);
        let response = router
            .clone()
            .oneshot(request(Method::GET, "/", "127.0.0.1:4321", None, None, ""))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert!(
            response.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .contains("'nonce-test-nonce'")
        );
        let body = response.into_body().collect().await.unwrap().to_bytes();
        assert!(
            std::str::from_utf8(&body)
                .unwrap()
                .contains("<script nonce=\"test-nonce\"")
        );
        let response = router
            .oneshot(request(
                Method::GET,
                "/not-a-file",
                "127.0.0.1:4321",
                None,
                None,
                "",
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
