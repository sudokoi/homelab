mod collect;
mod history;

use std::{
    convert::Infallible,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::Result;
use axum::{
    Json, Router,
    extract::{Path, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{
        IntoResponse, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::get,
};
use clap::Parser;
use collect::Collector;
use history::{Batch, Store};
use tokio::sync::watch;

#[derive(Parser)]
#[command(version, about = "Read-only local device monitor")]
struct Options {
    /// Exact HTTPS hostname served by the optional private Caddy route.
    #[arg(long)]
    hostname: Option<String>,
    #[arg(long, default_value = "monitor.sqlite3")]
    database: PathBuf,
    #[arg(long,default_value_t=30,value_parser=clap::value_parser!(u64).range(1..=30))]
    retention_days: u64,
    #[arg(long,default_value_t=100,value_parser=clap::value_parser!(u64).range(8..=100))]
    metrics_storage_mb: u64,
    #[arg(long,default_value_t=2,value_parser=clap::value_parser!(u64).range(2..=10))]
    refresh_interval_seconds: u64,
}

#[derive(rust_embed::RustEmbed)]
#[folder = "../../dist/monitor/"]
struct Assets;

#[derive(Clone)]
struct App {
    hostname: Option<String>,
    current: watch::Receiver<String>,
    store: Arc<Mutex<Store>>,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

async fn boundary(State(app): State<App>, request: Request, next: Next) -> Response {
    let headers = request.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let origin = if matches!(host, "127.0.0.1:9100" | "localhost:9100") {
        format!("http://{host}")
    } else if app.hostname.as_deref() == Some(host)
        && headers
            .get("x-forwarded-proto")
            .is_some_and(|v| v == "https")
    {
        format!("https://{host}")
    } else {
        return StatusCode::FORBIDDEN.into_response();
    };
    if headers
        .get(header::ORIGIN)
        .is_some_and(|v| v != origin.as_str())
        || headers
            .get("sec-fetch-site")
            .is_some_and(|v| v != "same-origin" && v != "none" && request.uri().path() != "/")
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        "cross-origin-resource-policy",
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(header::CONTENT_SECURITY_POLICY,HeaderValue::from_static("default-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'"));
    response
}

async fn stream(State(app): State<App>) -> impl IntoResponse {
    let events = futures_util::stream::unfold((app.current, true), |(mut rx, first)| async move {
        if !first && rx.changed().await.is_err() {
            return None;
        }
        let data = rx.borrow_and_update().clone();
        Some((
            Ok::<_, Infallible>(Event::default().data(data)),
            (rx, false),
        ))
    });
    Sse::new(events).keep_alive(KeepAlive::default())
}

async fn history(State(app): State<App>, Path(hours): Path<u64>) -> Response {
    if !matches!(hours, 1 | 24 | 168 | 720) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match tokio::task::spawn_blocking(move || app.store.lock().unwrap().list(hours, now())).await {
        Ok(Ok(data)) => Json(data).into_response(),
        _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn asset(request: Request) -> Response {
    let path = request.uri().path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let Some(asset) = Assets::get(path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [(
            header::CONTENT_TYPE,
            mime_guess::from_path(path)
                .first_or_octet_stream()
                .to_string(),
        )],
        asset.data.into_owned(),
    )
        .into_response()
}

fn router(app: App) -> Router {
    Router::new()
        .route("/api/live", get(stream))
        .route("/api/history/{hours}", get(history))
        .fallback(get(asset))
        .layer(middleware::from_fn_with_state(app.clone(), boundary))
        .with_state(app)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let opts = Options::parse();
    let socket = tokio::net::TcpListener::bind("127.0.0.1:9100").await?;
    let store = Arc::new(Mutex::new(Store::open(
        &opts.database,
        opts.retention_days,
        opts.metrics_storage_mb,
    )?));
    let (tx, current) = watch::channel("null".to_string());
    let app = App {
        hostname: opts.hostname,
        current,
        store: store.clone(),
    };
    let mut collector = Collector::new()?;
    let interval = Duration::from_secs(opts.refresh_interval_seconds);
    std::thread::spawn(move || {
        let mut last = Instant::now();
        let mut batch = Batch::default();
        let mut failed = false;
        loop {
            std::thread::sleep(interval);
            let mut sample = collector.sample();
            batch.add(&sample);
            if last.elapsed().as_secs() >= 60 {
                let pending = std::mem::take(&mut batch);
                let paused = sample
                    .disk
                    .is_some_and(|disk| disk.available_bytes < 256 * 1024 * 1024);
                let error = paused || store.lock().unwrap().flush(pending, now()).is_err();
                if error != failed {
                    eprintln!(
                        "History writes {}",
                        if error { "paused" } else { "resumed" }
                    );
                }
                failed = error;
                last = Instant::now();
            }
            sample.history_error = failed;
            tx.send_replace(serde_json::to_string(&sample).unwrap());
        }
    });
    eprintln!("Homelab Monitor listening on http://127.0.0.1:9100");
    axum::serve(socket, router(app)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower::ServiceExt;

    #[tokio::test]
    async fn accepts_only_read_only_same_origin_requests() {
        let app = router(App {
            hostname: Some("pi.example.test".into()),
            current: watch::channel("null".into()).1,
            store: Arc::new(Mutex::new(
                Store::open(std::path::Path::new(":memory:"), 1, 8).unwrap(),
            )),
        });
        for (host, origin, method, path, status) in [
            ("127.0.0.1:9100", "http://127.0.0.1:9100", "GET", "/", 200),
            (
                "pi.example.test",
                "https://pi.example.test",
                "GET",
                "/api/history/24",
                200,
            ),
            ("evil.test", "https://evil.test", "GET", "/api/live", 403),
            (
                "pi.example.test",
                "https://evil.test",
                "GET",
                "/api/live",
                403,
            ),
            (
                "pi.example.test",
                "https://pi.example.test",
                "POST",
                "/api/history/24",
                405,
            ),
            (
                "pi.example.test",
                "https://pi.example.test",
                "GET",
                "/api/history/999",
                400,
            ),
            (
                "pi.example.test",
                "https://pi.example.test",
                "GET",
                "/api/profiles",
                404,
            ),
        ] {
            let req = Request::builder()
                .uri(path)
                .method(method)
                .header("host", host)
                .header("origin", origin)
                .header("x-forwarded-proto", "https")
                .body(axum::body::Body::empty())
                .unwrap();
            assert_eq!(app.clone().oneshot(req).await.unwrap().status(), status);
        }
    }
}
