mod api;
mod maintenance;
mod panels;
mod setup;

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
    plan: RwSignal<Option<PlanView>>,
    reconcile: RwSignal<bool>,
    sudo_password: RwSignal<String>,
    operations: RwSignal<Vec<OperationRecord>>,
    certificate_token: RwSignal<String>,
    verification: RwSignal<Option<Verification>>,
    configuration: RwSignal<Option<ConfigurationView>>,
    configuration_text: RwSignal<String>,
    active: RwSignal<Option<ActiveOperationView>>,
}

impl Dashboard {
    async fn configuration_saved(self, name: String) {
        self.selected.set(name);
        self.plan.set(None);
        self.snapshot.set(None);
        self.verification.set(None);
        self.configuration.set(None);
        self.review.set(false);
        self.reconcile.set(false);
        self.approved.set(None);
        self.password.set(String::new());
        self.passphrase.set(String::new());
        self.sudo_password.set(String::new());
        self.certificate_token.set(String::new());
        self.auto.set(false);
        self.error.set(None);
        match api::get("/api/profiles").await {
            Ok(profiles) => self.profiles.set(profiles),
            Err(error) => self.error.set(Some(error)),
        }
        self.notice.set(
            "Local profile saved. Refresh to inspect the Pi, then review a new change plan.".into(),
        );
    }

    fn access(self) -> AccessRequest {
        let password = self.password.get_untracked();
        let key_passphrase = self.passphrase.get_untracked();
        let sudo_password = self.sudo_password.get_untracked();
        self.password.set(String::new());
        self.passphrase.set(String::new());
        self.sudo_password.set(String::new());
        if !password.is_empty() || !key_passphrase.is_empty() {
            self.auto.set(false);
        }
        AccessRequest {
            password: (!password.is_empty()).then_some(password),
            key_passphrase: (!key_passphrase.is_empty()).then_some(key_passphrase),
            approved_fingerprint: self.approved.get_untracked(),
            sudo_password: (!sudo_password.is_empty()).then_some(sudo_password),
        }
    }

    fn refresh(self) {
        if self.busy.get_untracked() || self.selected.get_untracked().is_empty() {
            return;
        }
        self.busy.set(true);
        self.notice.set(String::new());
        self.review.set(false);
        self.plan.set(None);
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

    fn plan(self) {
        let Some(snapshot) = self.snapshot.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.auto.set(false);
        self.review.set(false);
        self.busy.set(true);
        let request = PlanRequest {
            snapshot: snapshot.id,
            reconcile: self.reconcile.get_untracked(),
        };
        spawn_local(async move {
            match api::post("/api/plan", &request).await {
                Ok(plan) => {
                    self.plan.set(Some(plan));
                    self.error.set(None);
                }
                Err(error) => self.error.set(Some(error)),
            }
            self.busy.set(false);
        });
    }

    fn apply(self) {
        let Some(plan) = self.plan.get_untracked() else {
            return;
        };
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.auto.set(false);
        let request = ApplyRequest {
            plan: plan.id,
            access: self.access(),
            certificate_token: {
                let token = self.certificate_token.get_untracked();
                self.certificate_token.set(String::new());
                (!token.is_empty()).then_some(token)
            },
        };
        spawn_local(async move {
            match api::post::<OperationRecord>("/api/apply", &request).await {
                Ok(record) => {
                    self.notice.set(record.message.clone());
                    self.operations.update(|records| {
                        records.retain(|existing| existing.id != record.id);
                        records.insert(0, record);
                    });
                    self.plan.set(None);
                    self.snapshot.set(None);
                    self.error.set(None);
                }
                Err(error) => self.error.set(Some(error)),
            }
            self.busy.set(false);
        });
    }

    fn verify(self) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.auto.set(false);
        let request = InspectRequest {
            profile: self.selected.get_untracked(),
            access: self.access(),
        };
        spawn_local(async move {
            match api::post("/api/verify", &request).await {
                Ok(report) => {
                    self.verification.set(Some(report));
                    self.error.set(None);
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
        selected: RwSignal::new(
            web_sys::window()
                .and_then(|window| window.location().search().ok())
                .and_then(|query| query.strip_prefix("?profile=").map(String::from))
                .and_then(|name| js_sys::decode_uri_component(&name).ok())
                .and_then(|name| name.as_string())
                .unwrap_or_default(),
        ),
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
        plan: RwSignal::new(None),
        reconcile: RwSignal::new(false),
        sudo_password: RwSignal::new(String::new()),
        operations: RwSignal::new(vec![]),
        certificate_token: RwSignal::new(String::new()),
        verification: RwSignal::new(None),
        configuration: RwSignal::new(None),
        configuration_text: RwSignal::new(String::new()),
        active: RwSignal::new(None),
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
        if hash == "#recipes" {
            ui.auto.set(false);
            if let Some(button) = window
                .document()
                .and_then(|doc| doc.get_element_by_id("import"))
            {
                button.scroll_into_view();
            }
        }
        if let Ok(records) = api::get("/api/history").await {
            ui.operations.set(records);
        }
    });
    spawn_local(async move {
        let mut ticks = 0;
        loop {
            TimeoutFuture::new(1000).await;
            ui.now.set(now());
            ticks += 1;
            if ticks % 3 == 0 {
                let was_active = ui.active.get_untracked().is_some();
                if let Ok(active) = api::get("/api/operation").await {
                    ui.active.set(active);
                }
                if (ui.busy.get_untracked() || was_active || ui.active.get_untracked().is_some())
                    && let Ok(records) = api::get("/api/history").await
                {
                    ui.operations.set(records);
                }
            }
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
            <a class="local" href="/">"Back to overview"</a>
        </header>
        <main>
            <div class="toolbar">
                <div class="profile-field"><label for="profile">"Selected profile"</label>
                    <select id="profile" prop:value=move || ui.selected.get() disabled=move || ui.busy.get()
                        on:change=move |event| {
                            ui.selected.set(event_target_value(&event));
                            ui.snapshot.set(None); ui.error.set(None); ui.review.set(false);
                            ui.password.set(String::new()); ui.passphrase.set(String::new()); ui.approved.set(None);
                            ui.sudo_password.set(String::new()); ui.plan.set(None); ui.reconcile.set(false);
                            ui.verification.set(None); ui.certificate_token.set(String::new());
                            ui.refresh();
                        }>
                        {move || ui.profiles.get().into_iter().map(|profile| view! {
                            <option value=profile.name.clone() selected=profile.name == ui.selected.get()>{profile.name.clone()}</option>
                        }).collect_view()}
                    </select>
                </div>
                <div class="toolbar-actions">
                    <label class="check"><input type="checkbox" prop:checked=move || ui.auto.get()
                        on:change=move |event| ui.auto.set(event_target_checked(&event))/>"Refresh every 15 seconds"</label>
                    <button disabled=move || ui.busy.get() || ui.selected.get().is_empty() on:click=move |_| ui.refresh()>
                        {move || if ui.busy.get() { "Working…" } else { "Refresh" }}
                    </button>
                </div>
            </div>
            <div aria-live="polite" class="notice">{move || ui.notice.get()}</div>
            <ErrorPanel ui/>
            {move || if ui.profiles.get().is_empty() && ui.error.get().is_none() {
                view! { <section class="empty"><h1>"Add your first Pi"</h1>
                    <p>"Use Add Pi profile below, or import a setup recipe. Saving a profile does not connect to the Pi."</p>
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
                    <ChangePanel ui/>
                    <section class="configuration">
                        <h2>"Private web service checks"</h2>
                        <p>"Check DNS, certificates, controller HTTPS, listeners, LAN isolation, and each upstream separately."</p>
                        <button disabled=move || ui.busy.get() on:click=move |_| ui.verify()>"Run service checks"</button>
                        {move || ui.verification.get().map(|report| view! {
                            <ul>{report.checks.into_iter().map(|check| view! {
                                <li><strong>{format!("{} · {} · {:?}", check.category, check.target, check.status)}</strong><p>{check.detail}</p></li>
                            }).collect_view()}</ul>
                        })}
                    </section>
                }
            })}
            {move || (ui.busy.get() && ui.snapshot.get().is_none()).then(|| view! {
                <section class="empty" role="status"><h2>"Working"</h2><p>"Completing the current action…"</p></section>
            })}
            <HistoryPanel ui/>
            <maintenance::UpdatesPanel ui/>
            <maintenance::HealthPanel ui/>
            <setup::ProfilesPanel ui/>
            <setup::RecipesPanel ui/>
            <ConfigurationPanel ui/>
        </main>
        <footer>{format!("Homelab {} · Raspberry Pi management", env!("CARGO_PKG_VERSION"))}<span>"SSH connects your controller to your Pi."</span></footer>
    }
}

#[component]
fn ConfigurationPanel(ui: Dashboard) -> impl IntoView {
    view! {
        <section class="configuration">
            <h2>"Saved configuration"</h2>
            <p>"Edit local desired settings in TOML. Review host details, subnet routes, service domains, and upstream addresses before saving. Baselines are managed by Homelab; environment-controlled fields are read-only."</p>
            <button disabled=move || ui.busy.get() on:click=move |_| spawn_local(async move {
                match api::get::<ConfigurationView>("/api/configuration").await {
                    Ok(config) => {
                        ui.auto.set(false);
                        ui.configuration_text.set(config.text.clone());
                        ui.configuration.set(Some(config));
                    }
                    Err(error) => ui.error.set(Some(error)),
                }
            })>"Load configuration editor"</button>
            {move || ui.configuration.get().map(|config| view! {
                <label for="configuration-text">"Configuration TOML"</label>
                <textarea id="configuration-text" rows="18" spellcheck="false"
                    prop:value=move || ui.configuration_text.get()
                    on:input=move |event| ui.configuration_text.set(event_target_value(&event))/>
                <p>"Saving changes the local file. Apply remains a separate reviewed action."</p>
                <button disabled=move || ui.busy.get() on:click=move |_| {
                    let request = SaveConfiguration { revision:config.revision.clone(), text:ui.configuration_text.get_untracked() };
                    ui.busy.set(true);
                    spawn_local(async move {
                        match api::post::<bool>("/api/configuration", &request).await {
                            Ok(_) => {
                                ui.configuration.set(None);
                                ui.plan.set(None);
                                ui.busy.set(false);
                                ui.load_profiles().await;
                                ui.notice.set("Local configuration saved. Review a fresh plan before applying.".into());
                            }
                            Err(error) => { ui.error.set(Some(error)); ui.busy.set(false); }
                        }
                    });
                }>"Save reviewed configuration"</button>
                <button disabled=move || ui.busy.get() on:click=move |_| ui.configuration.set(None)>"Cancel edit"</button>
            })}
        </section>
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
                {(error.kind == "password" || error.kind == "passphrase" || error.kind == "sudo").then(|| view! {
                    <div class="credentials">
                        <label for="password">"SSH password (if needed)"</label>
                        <input id="password" type="password" autocomplete="off" prop:value=move || ui.password.get()
                            on:input=move |event| ui.password.set(event_target_value(&event))/>
                        <label for="passphrase">"Key passphrase (if needed)"</label>
                        <input id="passphrase" type="password" autocomplete="off" prop:value=move || ui.passphrase.get()
                            on:input=move |event| ui.passphrase.set(event_target_value(&event))/>
                        <label for="sudo-password">"Sudo password (if needed)"</label>
                        <input id="sudo-password" type="password" autocomplete="off" prop:value=move || ui.sudo_password.get()
                            on:input=move |event| ui.sudo_password.set(event_target_value(&event))/>
                        <small>"Used for this action only. Automatic refresh pauses when you supply a credential."</small>
                    </div>
                })}
                <button disabled=move || ui.busy.get() on:click=move |_| {
                    if unknown { ui.approved.set(fingerprint.clone()); }
                    if ui.selected.get_untracked().is_empty() { spawn_local(ui.load_profiles()); }
                    else if ui.plan.get_untracked().is_some() { ui.apply(); }
                    else if ui.review.get_untracked() { ui.adopt(); } else { ui.refresh(); }
                }>{if unknown { "Trust this fingerprint" } else { "Retry action" }}</button>
            </section>
        }
    })} }
}

#[component]
fn ChangePanel(ui: Dashboard) -> impl IntoView {
    view! {
        <section class="configuration">
            <h2>"Change plan"</h2>
            <p>"Compare desired settings with this observation. Review every step before applying changes to the Pi."</p>
            <label class="check"><input type="checkbox" prop:checked=move || ui.reconcile.get()
                disabled=move || ui.busy.get()
                on:change=move |event| { ui.reconcile.set(event_target_checked(&event)); ui.plan.set(None); }/>
                "Acknowledge existing settings or baseline drift for recovery"</label>
            <button disabled=move || ui.busy.get() on:click=move |_| ui.plan()>"Review change plan"</button>
            {move || ui.plan.get().map(|view| {
                let blocked = !view.plan.blockers.is_empty();
                let expires = view.plan.observed_at + 120;
                let credential = view.plan.steps.iter().any(|step| step.kind == StepKind::StoreCertificateCredential);
                let unchanged = view.plan.steps.is_empty();
                view! {
                    {(unchanged && !blocked).then(|| view! { <p>"No remote changes required. Confirming will recheck the Pi and record the result."</p> })}
                    <ol>{view.plan.steps.into_iter().map(|step| view! { <li>{step.description}</li> }).collect_view()}</ol>
                    {view.plan.blockers.into_iter().map(|blocker| view! { <p class="warning">{blocker}</p> }).collect_view()}
                    {view.plan.guidance.into_iter().map(|item| view! { <p>{item}</p> }).collect_view()}
                    <p>"Remote changes use sudo. Closing this browser does not stop an operation."</p>
                    {credential.then(|| view! {
                        <label for="certificate-token">"Cloudflare API token"</label>
                        <input id="certificate-token" type="password" autocomplete="off"
                            prop:value=move || ui.certificate_token.get()
                            on:input=move |event| ui.certificate_token.set(event_target_value(&event))/>
                        <p>"Use DNS Edit and Zone Read for the selected zone. The token stays in a root-only file on the Pi for renewal."</p>
                    })}
                    <button class="primary" disabled=move || { blocked || ui.busy.get() || ui.now.get() > expires }
                        on:click=move |_| ui.apply()>"Confirm and apply"</button>
                    <button disabled=move || ui.busy.get() on:click=move |_| ui.plan.set(None)>"Cancel plan"</button>
                    {move || (ui.now.get() > expires).then(|| view! { <p class="warning">"Plan expired. Refresh and review again."</p> })}
                }
            })}
        </section>
    }
}

#[component]
fn HistoryPanel(ui: Dashboard) -> impl IntoView {
    let stopping = RwSignal::new(false);
    view! {
        <section class="configuration" aria-live="polite">
            <h2>"Operation history"</h2>
            <p>"Redacted records are retained for 30 days. After an interruption, inspect actual state and review a new plan."</p>
            {move || ui.active.get().map(|active| {
                let requested = active.stop_requested;
                view! {
                    <div class="warning">
                        <h3>{format!("Running operation: {}", active.profile)}</h3>
                        <p>"Stopping lets the current bounded step finish, then skips remaining steps. It does not undo completed changes."</p>
                        <button disabled=move || requested || stopping.get() on:click=move |_| {
                            stopping.set(true);
                            let request = StopOperation { id: active.id.clone() };
                            spawn_local(async move {
                                match api::post::<bool>("/api/operation/stop", &request).await {
                                    Ok(_) => ui.active.update(|active| {
                                        if let Some(active) = active.as_mut().filter(|active| active.id == request.id) {
                                            active.stop_requested = true;
                                        }
                                    }),
                                    Err(error) => ui.error.set(Some(error)),
                                }
                                stopping.set(false);
                            });
                        }>{if requested { "Stop requested" } else { "Stop after current step" }}</button>
                    </div>
                }
            })}
            <button disabled=move || ui.busy.get() on:click=move |_| spawn_local(async move {
                match api::get("/api/history").await {
                    Ok(records) => ui.operations.set(records),
                    Err(error) => ui.error.set(Some(error)),
                }
            })>"Refresh history"</button>
            <details><summary>"Clear history"</summary>
                <p>"This permanently removes the controller's operation records."</p>
                <button disabled=move || ui.busy.get() on:click=move |_| spawn_local(async move {
                    match api::post::<bool>("/api/history/clear", &serde_json::json!({})).await {
                        Ok(_) => ui.operations.set(vec![]),
                        Err(error) => ui.error.set(Some(error)),
                    }
                })>"Confirm clear history"</button>
            </details>
            {move || ui.operations.get().into_iter().map(|record| view! {
                <article>
                    <h3>{format!("{} · {:?}", record.profile, record.status)}</h3>
                    <p>{record.message}</p>
                    <p>{format!("Started at Unix {} · Updated at Unix {}", record.started_at, record.updated_at)}</p>
                    <ol>{record.steps.into_iter().map(|step| view! {
                        <li>{format!("{:?}: {}", step.status, step.step.description)}</li>
                    }).collect_view()}</ol>
                    <h4>"Operation log"</h4>
                    <p>"Controller events and exit statuses. Remote command output is excluded because it may contain credentials."</p>
                    <ol>{record.events.into_iter().map(|event| view! {
                        <li><time>{event.at}</time>" · "{event.message}</li>
                    }).collect_view()}</ol>
                </article>
            }).collect_view()}
        </section>
    }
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
