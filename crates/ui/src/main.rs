mod api;
mod panels;

use gloo_timers::future::TimeoutFuture;
use homelab_model::*;
use leptos::{prelude::*, task::spawn_local};

#[derive(Clone, Copy)]
struct Dashboard {
    profiles: RwSignal<Vec<ProfileView>>,
    selected: RwSignal<String>,
    snapshot: RwSignal<Option<SnapshotView>>,
    error: RwSignal<Option<ApiError>>,
    busy: RwSignal<bool>,
    auto: RwSignal<bool>,
    now: RwSignal<u64>,
    password: RwSignal<String>,
    passphrase: RwSignal<String>,
    approved: RwSignal<Option<String>>,
    tailscale: RwSignal<bool>,
    caddy: RwSignal<bool>,
    review: RwSignal<bool>,
    notice: RwSignal<String>,
}

impl Dashboard {
    fn access(self) -> AccessRequest {
        let password = self.password.get_untracked();
        let key_passphrase = self.passphrase.get_untracked();
        self.password.set(String::new());
        self.passphrase.set(String::new());
        if !password.is_empty() || !key_passphrase.is_empty() {
            self.auto.set(false);
        }
        AccessRequest {
            password: (!password.is_empty()).then_some(password),
            key_passphrase: (!key_passphrase.is_empty()).then_some(key_passphrase),
            approved_fingerprint: self.approved.get_untracked(),
        }
    }

    fn refresh(self) {
        if self.busy.get_untracked() || self.selected.get_untracked().is_empty() {
            return;
        }
        self.busy.set(true);
        self.notice.set(String::new());
        self.review.set(false);
        let request = InspectRequest {
            profile: self.selected.get_untracked(),
            access: self.access(),
        };
        spawn_local(async move {
            match api::post::<SnapshotView>("/api/inspect", &request).await {
                Ok(snapshot) => {
                    self.tailscale
                        .set(snapshot.report.services.tailscale.desired.is_some());
                    self.caddy
                        .set(snapshot.report.services.caddy.desired.is_some());
                    self.snapshot.set(Some(snapshot));
                    self.error.set(None);
                    self.approved.set(None);
                }
                Err(error) => self.error.set(Some(error)),
            }
            self.busy.set(false);
        });
    }

    fn adopt(self) {
        if self.busy.get_untracked() {
            return;
        }
        let Some(snapshot) = self.snapshot.get_untracked() else {
            return;
        };
        self.busy.set(true);
        let request = AdoptRequest {
            snapshot: snapshot.id,
            selection: AdoptionSelection {
                tailscale: self.tailscale.get_untracked(),
                caddy: self.caddy.get_untracked(),
            },
            access: self.access(),
        };
        spawn_local(async move {
            match api::post::<bool>("/api/adopt", &request).await {
                Ok(_) => {
                    self.error.set(None);
                    self.review.set(false);
                    self.snapshot.set(None);
                    self.notice
                        .set("Observed settings saved to the local profile.".into());
                    if let Ok(profiles) = api::get("/api/profiles").await {
                        self.profiles.set(profiles);
                    }
                }
                Err(error) => self.error.set(Some(error)),
            }
            self.busy.set(false);
        });
    }

    async fn load_profiles(self) {
        match api::get::<Vec<ProfileView>>("/api/profiles").await {
            Ok(profiles) => {
                let selected = self.selected.get_untracked();
                if !profiles.iter().any(|profile| profile.name == selected) {
                    self.selected
                        .set(profiles.first().map(|p| p.name.clone()).unwrap_or_default());
                }
                self.profiles.set(profiles);
                self.snapshot.set(None);
                self.error.set(None);
                self.refresh();
            }
            Err(error) => self.error.set(Some(error)),
        }
    }
}

fn now() -> u64 {
    (js_sys::Date::now() / 1000.0) as u64
}

#[component]
fn App() -> impl IntoView {
    let ui = Dashboard {
        profiles: RwSignal::new(vec![]),
        selected: RwSignal::new(String::new()),
        snapshot: RwSignal::new(None),
        error: RwSignal::new(None),
        busy: RwSignal::new(false),
        auto: RwSignal::new(true),
        now: RwSignal::new(now()),
        password: RwSignal::new(String::new()),
        passphrase: RwSignal::new(String::new()),
        approved: RwSignal::new(None),
        tailscale: RwSignal::new(false),
        caddy: RwSignal::new(false),
        review: RwSignal::new(false),
        notice: RwSignal::new(String::new()),
    };
    spawn_local(async move {
        let window = web_sys::window().unwrap();
        let hash = window.location().hash().unwrap_or_default();
        if let Some(token) = hash.strip_prefix("#token=") {
            let _ = window.history().and_then(|history| {
                history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some("/"))
            });
            if let Err(error) =
                api::post::<bool>("/api/session", &serde_json::json!({ "token": token })).await
            {
                ui.error.set(Some(error));
                return;
            }
        }
        ui.load_profiles().await;
    });
    spawn_local(async move {
        let mut ticks = 0;
        loop {
            TimeoutFuture::new(1000).await;
            ui.now.set(now());
            ticks += 1;
            if ticks % 15 == 0
                && ui.auto.get_untracked()
                && !ui.review.get_untracked()
                && ui.error.get_untracked().is_none()
            {
                ui.refresh();
            }
        }
    });
    view! {
        <header class="topbar">
            <a class="brand" href="/">"Homelab"<span>"Raspberry Pi management"</span></a>
            <span class="local">"Local controller"</span>
        </header>
        <main>
            <div class="toolbar">
                <div class="profile-field"><label for="profile">"Selected profile"</label>
                    <select id="profile" prop:value=move || ui.selected.get() disabled=move || ui.busy.get()
                        on:change=move |event| {
                            ui.selected.set(event_target_value(&event));
                            ui.snapshot.set(None); ui.error.set(None); ui.review.set(false);
                            ui.password.set(String::new()); ui.passphrase.set(String::new()); ui.approved.set(None);
                            ui.refresh();
                        }>
                        {move || ui.profiles.get().into_iter().map(|profile| view! {
                            <option value=profile.name.clone()>{profile.name.clone()}</option>
                        }).collect_view()}
                    </select>
                </div>
                <div class="toolbar-actions">
                    <label class="check"><input type="checkbox" prop:checked=move || ui.auto.get()
                        on:change=move |event| ui.auto.set(event_target_checked(&event))/>"Refresh every 15 seconds"</label>
                    <button disabled=move || ui.busy.get() || ui.selected.get().is_empty() on:click=move |_| ui.refresh()>
                        {move || if ui.busy.get() { "Inspecting…" } else { "Refresh" }}
                    </button>
                </div>
            </div>
            <div aria-live="polite" class="notice">{move || ui.notice.get()}</div>
            <ErrorPanel ui/>
            {move || if ui.profiles.get().is_empty() && ui.error.get().is_none() {
                view! { <section class="empty"><h1>"Add your first Pi"</h1>
                    <p>"Create a profile in your local configuration, then reload the profile list."</p>
                    <pre>"mkdir -p ~/.config/homelab\ncp examples/homelab.toml ~/.config/homelab/config.toml"</pre>
                    <p>"Edit the host, SSH user, and key path for your Pi."</p>
                    <button on:click=move |_| spawn_local(ui.load_profiles())>"Reload profiles"</button>
                </section> }.into_any()
            } else { ().into_any() }}
            {move || ui.snapshot.get().map(|snapshot| {
                let observed_at = snapshot.report.observed_at;
                view! {
                    <section class="device-heading">
                        <div><h1>{snapshot.report.hostname.clone()}</h1>
                            <p>{snapshot.report.model.clone().unwrap_or("Unknown hardware".into())}" · "{snapshot.report.architecture.clone()}</p></div>
                        <div class="observation"><span class:stale=move || { ui.now.get().saturating_sub(observed_at) > 45 || ui.error.get().is_some() } class="badge">
                            {move || if ui.now.get().saturating_sub(observed_at) > 45 || ui.error.get().is_some() { "Stale observation" } else { "Current observation" }}
                            </span>
                            <small>{move || format!("Observed {}s ago · Unix {observed_at}", ui.now.get().saturating_sub(observed_at))}</small></div>
                    </section>
                    <panels::Health report=snapshot.report.clone()/>
                    <div class="workspace">
                        <panels::ServicesPanel services=snapshot.report.services.clone()/>
                        <AdoptionPanel ui snapshot=snapshot.clone()/>
                    </div>
                    <details class="configuration"><summary>"Effective profile and environment overrides"</summary>
                        <p>{if snapshot.profile.overrides.is_empty() { "No environment overrides.".into() }
                            else { format!("Read-only overrides: {}", snapshot.profile.overrides.join(", ")) }}</p>
                        <pre>{serde_json::to_string_pretty(&snapshot.profile.effective).unwrap_or_default()}</pre>
                    </details>
                }
            })}
            {move || (ui.busy.get() && ui.snapshot.get().is_none()).then(|| view! {
                <section class="empty" role="status"><h1>"Inspecting your Pi"</h1><p>"Reading hardware and service state through SSH…"</p></section>
            })}
        </main>
        <footer>"Homelab 0.1 · Inspection and adoption"<span>"SSH connects your controller to your Pi."</span></footer>
    }
}

#[component]
fn ErrorPanel(ui: Dashboard) -> impl IntoView {
    view! { {move || ui.error.get().map(|error| {
        let unknown = error.kind == "unknown_host";
        let fingerprint = error.fingerprint.clone();
        view! {
            <section class="error" role="alert">
                <h2>"Action needed"</h2><p>{error.message}</p>
                {unknown.then(|| view! { <p>"Compare this fingerprint with the Pi through a trusted connection before approval."</p> })}
                {fingerprint.clone().map(|value| view! { <code>{value}</code> })}
                {(error.kind == "password" || error.kind == "passphrase").then(|| view! {
                    <div class="credentials">
                        <label for="password">"SSH password (if needed)"</label>
                        <input id="password" type="password" autocomplete="off" prop:value=move || ui.password.get()
                            on:input=move |event| ui.password.set(event_target_value(&event))/>
                        <label for="passphrase">"Key passphrase (if needed)"</label>
                        <input id="passphrase" type="password" autocomplete="off" prop:value=move || ui.passphrase.get()
                            on:input=move |event| ui.passphrase.set(event_target_value(&event))/>
                        <small>"Used for this action only. Automatic refresh pauses when you supply a credential."</small>
                    </div>
                })}
                <button disabled=move || ui.busy.get() on:click=move |_| {
                    if unknown { ui.approved.set(fingerprint.clone()); }
                    if ui.selected.get_untracked().is_empty() { spawn_local(ui.load_profiles()); }
                    else if ui.review.get_untracked() { ui.adopt(); } else { ui.refresh(); }
                }>{if unknown { "Trust this fingerprint" } else { "Retry action" }}</button>
            </section>
        }
    })} }
}

#[component]
fn AdoptionPanel(ui: Dashboard, snapshot: SnapshotView) -> impl IntoView {
    let ts_available = snapshot.report.services.tailscale.desired.is_some();
    let caddy_available = snapshot.report.services.caddy.conflict.is_none();
    let blocked = !snapshot.report.compatible || !snapshot.profile.overrides.is_empty();
    let ts = snapshot.report.services.tailscale.desired.clone();
    let caddy = snapshot.report.services.caddy.desired.clone();
    view! {
        <aside class="adoption">
            <h2>"Adopt this setup"</h2>
            <p>"Save existing Pi settings as the desired configuration for this profile."</p>
            <label class="check"><input type="checkbox" disabled=blocked || !ts_available
                prop:checked=move || ui.tailscale.get()
                on:change=move |event| { ui.tailscale.set(event_target_checked(&event)); ui.review.set(false); }/>"Tailscale settings"</label>
            <label class="check"><input type="checkbox" disabled=blocked || !caddy_available
                prop:checked=move || ui.caddy.get()
                on:change=move |event| { ui.caddy.set(event_target_checked(&event)); ui.review.set(false); }/>"Caddy settings"</label>
            {blocked.then(|| view! { <p class="warning">"Adoption requires a supported Pi and no environment overrides."</p> })}
            {move || if ui.review.get() {
                let mut proposal = serde_json::Map::new();
                if ui.tailscale.get() {
                    proposal.insert("tailscale".into(), serde_json::to_value(&ts).unwrap_or_default());
                }
                if ui.caddy.get() {
                    proposal.insert("caddy".into(), serde_json::to_value(&caddy).unwrap_or_default());
                }
                view! { <div class="review">
                    <h3>"Review selected settings"</h3>
                    <pre>{serde_json::to_string_pretty(&proposal).unwrap_or_default()}</pre>
                    <p>"Homelab will inspect again before saving. Unselected settings stay as saved."</p>
                    <button class="primary" disabled=move || ui.busy.get() on:click=move |_| ui.adopt()>"Confirm adoption"</button>
                    <button disabled=move || ui.busy.get() on:click=move |_| ui.review.set(false)>"Cancel"</button>
                </div> }.into_any()
            } else {
                view! { <button class="primary" disabled=move || blocked || ui.busy.get() || (!ui.tailscale.get() && !ui.caddy.get())
                    on:click=move |_| ui.review.set(true)>"Review adoption"</button> }.into_any()
            }}
            <p class="fine">"Adoption writes your local profile. It does not change settings on the Pi."</p>
        </aside>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
