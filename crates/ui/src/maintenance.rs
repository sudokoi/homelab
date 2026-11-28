use std::collections::BTreeSet;

use homelab_model::*;
use leptos::{prelude::*, task::spawn_local};
use wasm_bindgen_futures::JsFuture;

use crate::{Dashboard, api};

#[component]
pub fn UpdatesPanel(ui: Dashboard) -> impl IntoView {
    let catalog = RwSignal::new(None::<UpdateCatalog>);
    let previews = RwSignal::new(false);
    let tailscale = RwSignal::new(false);
    let caddy = RwSignal::new(false);
    view! {
        <section class="configuration">
            <h2>"Updates"</h2>
            <p>"Check official releases from this controller. Service upgrades use a separate plan with exact versions."</p>
            <label class="check"><input type="checkbox" prop:checked=move || previews.get()
                on:change=move |e| { previews.set(event_target_checked(&e)); catalog.set(None); }/>"Include Homelab preview releases"</label>
            <button disabled=move || ui.busy.get() on:click=move |_| {
                ui.busy.set(true);
                ui.plan.set(None);
                spawn_local(async move {
                    match api::post("/api/updates", &serde_json::json!({"previews":previews.get_untracked()})).await {
                        Ok(value) => { catalog.set(Some(value)); ui.error.set(None); }
                        Err(error) => ui.error.set(Some(error)),
                    }
                    ui.busy.set(false);
                });
            }>"Check releases"</button>
            {move || catalog.get().map(|catalog| view! {
                <p>{format!("Running Homelab {} · Checked at Unix {}", catalog.current, catalog.checked_at)}</p>
                {catalog.errors.into_iter().map(|error| view! { <p class="warning">{error}</p> }).collect_view()}
                {catalog.homelab.map(|release| {
                    let command = format!("curl -fsSL https://raw.githubusercontent.com/sudokoi/homelab/main/scripts/install-homelab.sh | HOMELAB_VERSION={} sh", release.version);
                    view! {
                        <h3>{format!("Published Homelab {}{}", release.version, if release.preview { " (preview)" } else { "" })}</h3>
                        <a href=release.url target="_blank" rel="noreferrer">"Release notes"</a>
                        <p>"To install this version, stop the controller, run this command, then start it again. Check the version before replacing a newer local build."</p>
                        <pre>{command}</pre>
                    }
                })}
                <ul>
                    {catalog.tailscale.map(|r| view! { <li><a href=r.url target="_blank" rel="noreferrer">{format!("Tailscale {}", r.version)}</a></li> })}
                    {catalog.caddy.map(|r| view! { <li><a href=r.url target="_blank" rel="noreferrer">{format!("Caddy {}", r.version)}</a></li> })}
                </ul>
            })}
            <h3>"Upgrade selected Pi services"</h3>
            <p>"Inspect and adopt first. Resolve configuration changes before upgrading. Use LAN SSH because restarting Tailscale can interrupt access."</p>
            <label class="check"><input type="checkbox" prop:checked=move || tailscale.get()
                on:change=move |e| tailscale.set(event_target_checked(&e))/>"Tailscale"</label>
            <label class="check"><input type="checkbox" prop:checked=move || caddy.get()
                on:change=move |e| caddy.set(event_target_checked(&e))/>"Caddy with Cloudflare DNS"</label>
            <button disabled=move || ui.busy.get() || ui.snapshot.get().is_none() || (!tailscale.get() && !caddy.get())
                on:click=move |_| {
                    let Some(snapshot) = ui.snapshot.get_untracked() else { return; };
                    let request = UpgradeRequest { snapshot: snapshot.id, tailscale: tailscale.get_untracked(), caddy: caddy.get_untracked() };
                    ui.busy.set(true); ui.auto.set(false); ui.plan.set(None);
                    spawn_local(async move {
                        match api::post("/api/upgrades/plan", &request).await {
                            Ok(plan) => {
                                ui.plan.set(Some(plan)); ui.error.set(None);
                                ui.notice.set("Upgrade plan ready. Review exact versions and blockers in Change plan above.".into());
                            }
                            Err(error) => ui.error.set(Some(error)),
                        }
                        ui.busy.set(false);
                    });
                }>"Review upgrade plan"</button>
        </section>
    }
}

#[derive(Clone, Copy)]
struct HealthView {
    ui: Dashboard,
    days: RwSignal<u16>,
    history: RwSignal<HealthHistory>,
    profile: RwSignal<String>,
    notifications: RwSignal<bool>,
    seen: RwSignal<BTreeSet<String>>,
    loading: RwSignal<bool>,
    error: RwSignal<String>,
}

impl HealthView {
    async fn load(self) {
        let profile = self.ui.selected.get_untracked();
        if profile.is_empty() || self.loading.get_untracked() {
            return;
        }
        self.loading.set(true);
        let days = self.days.get_untracked();
        let result = api::post::<HealthHistory>(
            "/api/health",
            &serde_json::json!({"profile":profile,"days":days}),
        )
        .await;
        if self.ui.selected.get_untracked() == profile && self.days.get_untracked() == days {
            match result {
                Ok(history) => {
                    let active: BTreeSet<_> = history
                        .alerts
                        .iter()
                        .filter(|a| a.resolved_at.is_none())
                        .map(|a| a.id.clone())
                        .collect();
                    if self.notifications.get_untracked()
                        && self.profile.get_untracked() == profile
                        && active
                            .iter()
                            .any(|id| !self.seen.with_untracked(|seen| seen.contains(id)))
                    {
                        let options = web_sys::NotificationOptions::new();
                        options.set_body("New health alerts are available in the local dashboard.");
                        options.set_tag(&format!("homelab-{profile}"));
                        let _ = web_sys::Notification::new_with_options(
                            &format!("Homelab · {profile}"),
                            &options,
                        );
                    }
                    self.seen.set(active);
                    self.profile.set(profile);
                    self.history.set(history);
                    self.error.set(String::new());
                }
                Err(error) => self.error.set(error.message),
            }
        }
        self.loading.set(false);
    }
}

#[component]
pub fn HealthPanel(ui: Dashboard) -> impl IntoView {
    let state = HealthView {
        ui,
        days: RwSignal::new(1),
        history: RwSignal::new(HealthHistory::default()),
        profile: RwSignal::new(String::new()),
        notifications: RwSignal::new(false),
        seen: RwSignal::new(BTreeSet::new()),
        loading: RwSignal::new(false),
        error: RwSignal::new(String::new()),
    };
    Effect::new(move |_| {
        let _ = ui.selected.get();
        let _ = state.days.get();
        state.history.set(HealthHistory::default());
        spawn_local(state.load());
    });
    spawn_local(async move {
        loop {
            gloo_timers::future::TimeoutFuture::new(15000).await;
            state.load().await;
        }
    });
    view! {
        <section class="configuration">
            <h2>"Health history and troubleshooting"</h2>
            <p>"History stays on this controller for 30 days. Enable periodic monitoring in the profile editor. Collection pauses during operations and stops when the controller exits."</p>
            <p>{move || ui.profiles.get().iter().find(|p| p.name == ui.selected.get()).map(|p|
                if p.effective.monitoring.enabled { format!("Monitoring every {} seconds.", p.effective.monitoring.interval_seconds) }
                else { "Periodic monitoring is off. Manual inspections still record samples.".into() }).unwrap_or_default()}</p>
            <label>"History range"<select prop:value=move || state.days.get().to_string()
                on:change=move |e| state.days.set(event_target_value(&e).parse().unwrap_or(1))>
                <option value="1">"24 hours"</option><option value="7">"7 days"</option><option value="30">"30 days"</option>
            </select></label>
            <button disabled=move || state.loading.get() || ui.selected.get().is_empty()
                on:click=move |_| spawn_local(state.load())>"Refresh health history"</button>
            <button disabled=move || ui.busy.get() || ui.selected.get().is_empty() on:click=move |_| {
                let request = InspectRequest { profile: ui.selected.get_untracked(), access: ui.access() };
                ui.busy.set(true); ui.auto.set(false); ui.plan.set(None);
                spawn_local(async move {
                    match api::post::<HealthSample>("/api/diagnose", &request).await {
                        Ok(_) => { ui.error.set(None); state.load().await; }
                        Err(error) => ui.error.set(Some(error)),
                    }
                    ui.busy.set(false);
                });
            }>"Run diagnostics"</button>
            <button on:click=move |_| {
                if state.notifications.get_untracked() {
                    state.notifications.set(false);
                    return;
                }
                let supported = web_sys::window().is_some_and(|w|
                    js_sys::Reflect::has(&w, &"Notification".into()).unwrap_or(false));
                if !supported { state.error.set("This browser does not support notifications.".into()); return; }
                match web_sys::Notification::request_permission() {
                    Ok(promise) => spawn_local(async move {
                        match JsFuture::from(promise).await {
                            Ok(value) if value.as_string().as_deref() == Some("granted") => {
                                state.notifications.set(true); state.error.set(String::new());
                            }
                            _ => state.error.set("Notifications are not enabled. Check this site's browser permissions.".into()),
                        }
                    }),
                    Err(_) => state.error.set("The browser could not request notification permission.".into()),
                }
            }>{move || if state.notifications.get() { "Disable browser notifications" } else { "Enable browser notifications" }}</button>
            <p>"Notifications require this dashboard to stay open. Permission does not enable periodic monitoring."</p>
            <p class="warning">{move || state.error.get()}</p>
            {move || {
                let history = state.history.get();
                let latest = history.samples.last().cloned();
                view! {
                    {latest.map(|sample| view! {
                        <p>{format!("Latest sample: Unix {} · {}", sample.observed_at, if sample.connected { "Connected" } else { "Inspection unavailable" })}</p>
                        <p>{move || format!("Sample age: {} seconds. Gaps mean no measurement is available.", ui.now.get().saturating_sub(sample.observed_at))}</p>
                    })}
                    {(history.samples.is_empty()).then(|| view! { <p>"No samples for this target and time range."</p> })}
                    <div class="health-charts">
                        <Chart title="CPU (%)" samples=history.samples.clone() metric=0/>
                        <Chart title="Temperature (°C)" samples=history.samples.clone() metric=1/>
                        <Chart title="Memory free (%)" samples=history.samples.clone() metric=2/>
                        <Chart title="Disk free (%)" samples=history.samples metric=3/>
                    </div>
                    <h3>"Alerts and recovery guidance"</h3>
                    {(history.alerts.is_empty()).then(|| view! { <p>"No recorded alerts."</p> })}
                    {history.alerts.into_iter().map(|alert| view! {
                        <article class="health-alert">
                            <h4>{format!("{} · {:?} · {}", if alert.resolved_at.is_some() { "Resolved" } else { "Open" }, alert.diagnostic.severity, alert.diagnostic.title)}</h4>
                            <p>{alert.diagnostic.detail}</p>
                            <p>{format!("First observed: Unix {} · Last observed: Unix {}", alert.first_seen, alert.last_seen)}</p>
                            <ul>{alert.diagnostic.actions.into_iter().map(|action| view! { <li>{action}</li> }).collect_view()}</ul>
                            {alert.resolved_at.map(|at| view! { <small>{format!("Resolved at Unix {at}")}</small> })}
                        </article>
                    }).collect_view()}
                }
            }}
            <details><summary>"Clear target health history"</summary>
                <p>"This removes this target's samples and alerts. Enabled monitoring will create new samples."</p>
                <button disabled=move || ui.busy.get() || ui.selected.get().is_empty() on:click=move |_| {
                    let profile = ui.selected.get_untracked();
                    spawn_local(async move {
                        match api::post::<bool>("/api/health/clear", &serde_json::json!({"profile":profile})).await {
                            Ok(_) => state.load().await,
                            Err(error) => state.error.set(error.message),
                        }
                    });
                }>"Confirm clear health history"</button>
            </details>
        </section>
    }
}

#[component]
fn Chart(title: &'static str, samples: Vec<HealthSample>, metric: u8) -> impl IntoView {
    let first = samples.first().map(|s| s.observed_at).unwrap_or(0);
    let last = samples.last().map(|s| s.observed_at).unwrap_or(first);
    let span = last.saturating_sub(first).max(1) as f64;
    let values: Vec<_> = samples
        .iter()
        .filter_map(|s| {
            let value = match metric {
                0 => s.cpu_percent,
                1 => s.temperature_c,
                2 => s.memory_free_percent,
                _ => s.disk_free_percent,
            }?;
            Some((
                (s.observed_at.saturating_sub(first) as f64 / span) * 300.0 + 5.0,
                105.0 - value.clamp(0.0, 100.0),
                value,
            ))
        })
        .collect();
    let summary = values
        .last()
        .map(|(_, _, value)| format!("{value:.1}"))
        .unwrap_or("Unavailable".into());
    view! {
        <figure><figcaption>{title}" · "{summary}</figcaption>
            <svg viewBox="0 0 310 110" role="img" aria-label=title>
                <path d="M5 5V105H305" fill="none" stroke="currentColor"/>
                {values.into_iter().map(|(x,y,_)| view! { <circle cx=x cy=y r="2" fill="currentColor"/> }).collect_view()}
            </svg>
            <small>"Time → · Scale 0–100 · Each point is a sampled measurement"</small>
        </figure>
    }
}
