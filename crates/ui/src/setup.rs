use homelab_model::*;
use leptos::{prelude::*, task::spawn_local};
use wasm_bindgen_futures::JsFuture;

use crate::{Dashboard, api};

#[derive(Clone)]
struct Draft {
    name: String,
    host: String,
    user: String,
    port: String,
    identity_file: String,
    known_hosts_file: String,
    tailscale: bool,
    subnets: String,
    exit_node: bool,
    include_caddy: bool,
    caddy: CaddyConfig,
    baseline: Option<String>,
    monitoring: MonitoringConfig,
}

impl Draft {
    fn new(name: String, profile: Option<Profile>) -> Self {
        let profile = profile.unwrap_or(Profile {
            monitoring: Default::default(),
            host: String::new(),
            user: String::new(),
            port: 22,
            identity_file: None,
            known_hosts_file: None,
            tailscale: TailscaleConfig::default(),
            caddy: None,
            baseline: None,
        });
        Self {
            name,
            host: profile.host,
            user: profile.user,
            port: profile.port.to_string(),
            identity_file: profile.identity_file.unwrap_or_default(),
            known_hosts_file: profile.known_hosts_file.unwrap_or_default(),
            tailscale: profile.tailscale.enabled,
            subnets: profile.tailscale.advertise_routes.join(", "),
            exit_node: profile.tailscale.advertise_exit_node,
            include_caddy: profile.caddy.is_some(),
            caddy: profile.caddy.unwrap_or(CaddyConfig {
                not_found_body: homelab_model::not_found(),
                enabled: true,
                service_domain: String::new(),
                routes: vec![],
            }),
            baseline: profile.baseline,
            monitoring: profile.monitoring,
        }
    }

    fn profile(&self) -> Result<Profile, &'static str> {
        let optional = |text: &str| (!text.trim().is_empty()).then(|| text.trim().to_owned());
        Ok(Profile {
            monitoring: self.monitoring.clone(),
            host: self.host.trim().into(),
            user: self.user.trim().into(),
            port: self
                .port
                .parse::<u16>()
                .ok()
                .filter(|port| *port > 0)
                .ok_or("SSH port must be between 1 and 65535.")?,
            identity_file: optional(&self.identity_file),
            known_hosts_file: optional(&self.known_hosts_file),
            tailscale: TailscaleConfig {
                enabled: self.tailscale,
                advertise_exit_node: self.exit_node,
                advertise_routes: self
                    .subnets
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect(),
            },
            caddy: self.include_caddy.then(|| self.caddy.clone()),
            baseline: self.baseline.clone(),
        })
    }
}

fn error(ui: Dashboard, message: &str) {
    ui.error.set(Some(ApiError {
        message: message.into(),
        kind: "error".into(),
        fingerprint: None,
    }));
}

#[component]
fn Fields(
    ui: Dashboard,
    draft: RwSignal<Draft>,
    create: bool,
    services: bool,
    overrides: Vec<String>,
) -> impl IntoView {
    let overrides = StoredValue::new(overrides);
    let locked = move |field: &str| {
        ui.busy.get() || overrides.with_value(|items| items.iter().any(|item| item == field))
    };
    view! {
        <div class="profile-form">
            <label>"Profile name"<input prop:value=move || draft.get().name disabled=move || !create || ui.busy.get()
                on:input=move |e| draft.update(|d| d.name = event_target_value(&e))/></label>
            <label>"SSH host"<input placeholder="raspberrypi.local" prop:value=move || draft.get().host disabled=move || locked("host")
                on:input=move |e| draft.update(|d| d.host = event_target_value(&e))/></label>
            <label>"SSH username"<input prop:value=move || draft.get().user disabled=move || locked("user")
                on:input=move |e| draft.update(|d| d.user = event_target_value(&e))/></label>
            <label>"SSH port"<input type="number" min="1" max="65535" prop:value=move || draft.get().port disabled=move || ui.busy.get()
                on:input=move |e| draft.update(|d| d.port = event_target_value(&e))/></label>
            <label>"SSH key path (optional)"<input placeholder="~/.ssh/id_ed25519_raspberrypi" prop:value=move || draft.get().identity_file disabled=move || locked("identity_file")
                on:input=move |e| draft.update(|d| d.identity_file = event_target_value(&e))/></label>
            <label>"Known hosts path (optional)"<input placeholder="~/.ssh/known_hosts" prop:value=move || draft.get().known_hosts_file disabled=move || ui.busy.get()
                on:input=move |e| draft.update(|d| d.known_hosts_file = event_target_value(&e))/></label>
        </div>
        <p>"Paths refer to this controller. Leave the key path empty to use its SSH agent. Do not enter private-key contents."</p>
        <fieldset disabled=move || ui.busy.get()>
            <legend>"Local health monitoring"</legend>
            <label class="check"><input type="checkbox" prop:checked=move || draft.get().monitoring.enabled
                on:change=move |e| draft.update(|d| d.monitoring.enabled = event_target_checked(&e))/>"Monitor while the controller is running"</label>
            <p>"Uses the saved SSH key or SSH agent. Prompted credentials are not retained. Samples and alerts stay on this controller for 30 days."</p>
            <div class="profile-form">
                {[
                    ("interval", "Interval (seconds, 60–86400)", 60, 86400),
                    ("temperature", "Temperature alert (°C)", 1, 150),
                    ("disk", "Disk free alert (%)", 1, 99),
                    ("memory", "Memory free alert (%)", 1, 99),
                    ("certificate", "Certificate expiry alert (days)", 1, 365),
                ].into_iter().map(move |(field, label, min, max)| view! {
                    <label>{label}<input type="number" min=min max=max prop:value=move || draft.with(|d| match field {
                        "interval" => d.monitoring.interval_seconds,
                        "temperature" => u64::from(d.monitoring.temperature_c),
                        "disk" => u64::from(d.monitoring.disk_free_percent),
                        "memory" => u64::from(d.monitoring.memory_free_percent),
                        _ => u64::from(d.monitoring.certificate_days),
                    }) on:input=move |e| {
                        let value = event_target_value(&e).parse::<u64>().unwrap_or(0);
                        draft.update(|d| match field {
                            "interval" => d.monitoring.interval_seconds = value,
                            "temperature" => d.monitoring.temperature_c = u16::try_from(value).unwrap_or(0),
                            "disk" => d.monitoring.disk_free_percent = u8::try_from(value).unwrap_or(0),
                            "memory" => d.monitoring.memory_free_percent = u8::try_from(value).unwrap_or(0),
                            _ => d.monitoring.certificate_days = u16::try_from(value).unwrap_or(0),
                        });
                    }/></label>
                }).collect_view()}
            </div>
        </fieldset>
        {(!overrides.get_value().is_empty()).then(move || view! {
            <p class="warning">{format!("Environment-controlled fields are read-only: {}. Remove overrides before changing these saved fields.", overrides.get_value().join(", "))}</p>
        })}
        {services.then(move || view! {
            <fieldset disabled=move || ui.busy.get()>
                <legend>"Tailscale desired settings"</legend>
                <label class="check"><input type="checkbox" prop:checked=move || draft.get().tailscale
                    on:change=move |e| draft.update(|d| d.tailscale = event_target_checked(&e))/>"Enable Tailscale"</label>
                <label>"Advertised IPv4 subnets (comma-separated)"<input placeholder="192.168.1.0/24"
                    prop:value=move || draft.get().subnets disabled=move || locked("tailscale.advertise_routes")
                    on:input=move |e| draft.update(|d| d.subnets = event_target_value(&e))/></label>
                <label class="check"><input type="checkbox" prop:checked=move || draft.get().exit_node
                    disabled=move || locked("tailscale.advertise_exit_node")
                    on:change=move |e| draft.update(|d| d.exit_node = event_target_checked(&e))/>"Advertise as an exit node"</label>
                <p>"Route approval and selecting an exit node happen separately in Tailscale."</p>
            </fieldset>
            <fieldset disabled=move || ui.busy.get()>
                <legend>"Private web services"</legend>
                <label class="check"><input type="checkbox" prop:checked=move || draft.get().include_caddy
                    on:change=move |e| draft.update(|d| d.include_caddy = event_target_checked(&e))/>"Include Caddy settings"</label>
                <p>"Removing these settings leaves Caddy unmanaged. To stop Caddy, keep the settings and clear Enable Caddy."</p>
                <Show when=move || draft.get().include_caddy>
                    <label class="check"><input type="checkbox" prop:checked=move || draft.get().caddy.enabled
                        on:change=move |e| draft.update(|d| d.caddy.enabled = event_target_checked(&e))/>"Enable Caddy"</label>
                    <label>"Service domain"<input placeholder="home.example.com" prop:value=move || draft.get().caddy.service_domain
                        on:input=move |e| draft.update(|d| d.caddy.service_domain = event_target_value(&e))/></label>
                    <label>"Unmatched-host response"<input prop:value=move || draft.get().caddy.not_found_body
                        on:input=move |e| draft.update(|d| d.caddy.not_found_body = event_target_value(&e))/></label>
                    <For each={move || (0..draft.get().caddy.routes.len()).collect::<Vec<_>>()} key=|index| *index children=move |index| view! {
                        <div class="service-route-form">
                            <label>{format!("Route {} name", index + 1)}<input placeholder="media"
                                prop:value=move || draft.with(|d| d.caddy.routes.get(index).map(|r| r.name.clone()).unwrap_or_default())
                                on:input=move |e| draft.update(|d| { if let Some(route) = d.caddy.routes.get_mut(index) { route.name = event_target_value(&e); } })/></label>
                            <label>{format!("Route {} type", index + 1)}<select
                                prop:value=move || draft.with(|d| if d.caddy.routes.get(index).is_some_and(|r| r.response.is_some()) { "response" } else { "proxy" })
                                on:change=move |e| draft.update(|d| { if let Some(route) = d.caddy.routes.get_mut(index) {
                                    if event_target_value(&e) == "response" {
                                        route.upstream.clear(); route.response = Some(StaticResponse { body: String::new(), status: 200 });
                                    } else { route.response = None; }
                                } })>
                                <option value="proxy">"Reverse proxy"</option><option value="response">"Static response"</option>
                            </select></label>
                            <label hidden=move || draft.with(|d| d.caddy.routes.get(index).is_some_and(|r| r.response.is_some()))>{format!("Route {} upstream", index + 1)}<input placeholder="http://127.0.0.1:8080"
                                prop:value=move || draft.with(|d| d.caddy.routes.get(index).map(|r| r.upstream.clone()).unwrap_or_default())
                                on:input=move |e| draft.update(|d| { if let Some(route) = d.caddy.routes.get_mut(index) { route.upstream = event_target_value(&e); } })/></label>
                            <div hidden=move || draft.with(|d| d.caddy.routes.get(index).is_none_or(|r| r.response.is_none()))>
                                <label>{format!("Route {} response body", index + 1)}<textarea
                                    prop:value=move || draft.with(|d| d.caddy.routes.get(index).and_then(|r| r.response.as_ref()).map(|r| r.body.clone()).unwrap_or_default())
                                    on:input=move |e| draft.update(|d| { if let Some(response) = d.caddy.routes.get_mut(index).and_then(|r| r.response.as_mut()) { response.body = event_target_value(&e); } })/></label>
                                <label>{format!("Route {} response status", index + 1)}<input type="number" min="200" max="599"
                                    prop:value=move || draft.with(|d| d.caddy.routes.get(index).and_then(|r| r.response.as_ref()).map(|r| r.status).unwrap_or(200))
                                    on:input=move |e| draft.update(|d| { if let Some(response) = d.caddy.routes.get_mut(index).and_then(|r| r.response.as_mut()) { response.status = event_target_value(&e).parse().unwrap_or(0); } })/></label>
                            </div>
                            <button on:click=move |_| draft.update(|d| { d.caddy.routes.remove(index); })>{format!("Remove route {}", index + 1)}</button>
                        </div>
                    }/>
                    <button on:click=move |_| draft.update(|d| d.caddy.routes.push(ServiceRoute { name: String::new(), upstream: String::new(), response: None }))>"Add service route"</button>
                    <p>"Create DNS-only wildcard records for the Pi's Tailscale address. Supply the Cloudflare token only when applying the reviewed plan."</p>
                </Show>
            </fieldset>
        })}
    }
}

#[component]
fn Review(
    ui: Dashboard,
    reviewed: RwSignal<Option<SaveProfile>>,
    on_saved: Callback<()>,
) -> impl IntoView {
    view! {
        {move || reviewed.get().map(|request| {
            let mut displayed = request.profile.clone();
            displayed.baseline = None;
            let summary = serde_json::to_string_pretty(&displayed).unwrap_or_default();
            view! {
                <div class="review">
                    <h3>{format!("Review local profile: {}", request.name)}</h3>
                    <pre>{summary}</pre>
                    <p>"Check the target, network ranges, domain, and upstreams. Saving changes local desired settings only. Inspect and review a new plan before applying."</p>
                    <button class="primary" disabled=move || ui.busy.get() on:click=move |_| {
                        let request = request.clone();
                        ui.busy.set(true);
                        spawn_local(async move {
                            match api::post::<bool>("/api/profiles/save", &request).await {
                                Ok(_) => {
                                    reviewed.set(None);
                                    ui.configuration_saved(request.name).await;
                                    on_saved.run(());
                                }
                                Err(err) => ui.error.set(Some(err)),
                            }
                            ui.busy.set(false);
                        });
                    }>"Confirm save profile"</button>
                    <button disabled=move || ui.busy.get() on:click=move |_| reviewed.set(None)>"Cancel review"</button>
                </div>
            }
        })}
    }
}

#[component]
pub fn ProfilesPanel(ui: Dashboard) -> impl IntoView {
    let editor = RwSignal::new(None::<(ConfigurationView, bool)>);
    let draft = RwSignal::new(Draft::new(String::new(), None));
    let reviewed = RwSignal::new(None::<SaveProfile>);
    Effect::new(move |_| {
        draft.track();
        reviewed.set(None);
    });
    let open = move |create: bool| {
        ui.busy.set(true);
        ui.auto.set(false);
        spawn_local(async move {
            match api::get::<ConfigurationView>("/api/configuration").await {
                Ok(config) => {
                    let name = if create {
                        String::new()
                    } else {
                        ui.selected.get_untracked()
                    };
                    let profile = config.settings.profiles.get(&name).cloned();
                    if !create && profile.is_none() {
                        error(ui, "The selected profile was removed. Reload profiles.");
                    } else {
                        draft.set(Draft::new(name, profile));
                        editor.set(Some((config, create)));
                    }
                }
                Err(err) => ui.error.set(Some(err)),
            }
            ui.busy.set(false);
        });
    };
    view! {
        <section class="configuration">
            <h2>"Pi profiles"</h2>
            <p>"Add a Pi or edit saved connection, Tailscale, and private web settings."</p>
            <div class="form-actions">
                <button disabled=move || ui.busy.get() on:click=move |_| open(true)>"Add Pi profile"</button>
                <button disabled=move || ui.busy.get() || ui.selected.get().is_empty() on:click=move |_| open(false)>"Edit selected profile"</button>
            </div>
            {move || editor.get().map(|(config, create)| {
                let overrides = config.overrides.get(&draft.get_untracked().name).cloned().unwrap_or_default();
                view! {
                    <Fields ui draft create services=true overrides/>
                    <div class="form-actions">
                        <button disabled=move || ui.busy.get() on:click=move |_| {
                            match draft.get_untracked().profile() {
                                Ok(profile) => reviewed.set(Some(SaveProfile {
                                    revision: config.revision.clone(), name: draft.get_untracked().name.trim().into(), profile, create,
                                })),
                                Err(message) => error(ui, message),
                            }
                        }>"Review profile"</button>
                        <button disabled=move || ui.busy.get() on:click=move |_| { editor.set(None); reviewed.set(None); }>"Cancel profile edit"</button>
                    </div>
                }
            })}
            <Review ui reviewed on_saved=Callback::new(move |_| editor.set(None))/>
        </section>
    }
}

#[component]
pub fn RecipesPanel(ui: Dashboard) -> impl IntoView {
    let source = RwSignal::new(String::new());
    let draft = RwSignal::new(Draft::new(String::new(), None));
    let importing = RwSignal::new(
        web_sys::window()
            .and_then(|window| window.location().hash().ok())
            .as_deref()
            == Some("#recipes"),
    );
    let reviewed = RwSignal::new(None::<SaveProfile>);
    let exported = RwSignal::new(None::<(String, String)>);
    Effect::new(move |_| {
        source.track();
        draft.track();
        reviewed.set(None);
    });
    Effect::new(move |_| {
        ui.selected.track();
        exported.set(None);
    });
    view! {
        <section class="configuration">
            <h2>"Setup recipes"</h2>
            <p>"Export saved desired settings or import a recipe for a replacement Pi. Recipes exclude SSH connection details, credentials, and device identity; they can contain private network names and addresses."</p>
            <div class="form-actions">
                <button disabled=move || ui.busy.get() || ui.selected.get().is_empty() on:click=move |_| {
                    let name = ui.selected.get_untracked();
                    ui.busy.set(true);
                    spawn_local(async move {
                        match api::post::<SetupText>("/api/recipes/export", &ExportSetup { profile: name.clone() }).await {
                            Ok(recipe) => exported.set(Some((name, recipe.text))),
                            Err(err) => ui.error.set(Some(err)),
                        }
                        ui.busy.set(false);
                    });
                }>"Export setup"</button>
                <button id="import" disabled=move || ui.busy.get() on:click=move |_| { importing.set(true); ui.auto.set(false); }>"Import setup"</button>
            </div>
            {move || exported.get().map(|(name, text)| {
                let href = format!("data:text/plain;charset=utf-8,{}", js_sys::encode_uri_component(&text));
                view! { <div class="review"><pre>{text}</pre><a href=href download=format!("{name}-setup.toml")>"Download setup recipe"</a></div> }
            })}
            <Show when=move || importing.get()>
                <label>"Upload setup recipe"<input type="file" accept=".toml,text/plain" disabled=move || ui.busy.get()
                    on:change=move |event| {
                        let input = event_target::<web_sys::HtmlInputElement>(&event);
                        let Some(file) = input.files().and_then(|files| files.get(0)) else { return };
                        input.set_value("");
                        reviewed.set(None);
                        if file.size() > 8192.0 { error(ui, "The setup recipe exceeds the 8 KiB upload limit."); return; }
                        ui.busy.set(true);
                        spawn_local(async move {
                            match JsFuture::from(file.text()).await.ok().and_then(|value| value.as_string()) {
                                Some(text) => source.set(text),
                                None => error(ui, "Cannot read the selected recipe."),
                            }
                            ui.busy.set(false);
                        });
                    }/></label>
                <label>"Setup recipe TOML"<textarea rows="8" spellcheck="false" prop:value=move || source.get() disabled=move || ui.busy.get()
                    on:input=move |e| source.set(event_target_value(&e))/></label>
                <Fields ui draft create=true services=false overrides=vec![]/>
                <p>"Choose a new profile name. Existing profiles are never overwritten. Environment overrides, if present, still affect inspection and apply."</p>
                <div class="form-actions">
                    <button disabled=move || ui.busy.get() on:click=move |_| {
                        let connection = match draft.get_untracked().profile() {
                            Ok(profile) => profile,
                            Err(message) => { error(ui, message); return; }
                        };
                        let request = ReviewSetup { text: source.get_untracked(), connection };
                        let name = draft.get_untracked().name.trim().to_owned();
                        ui.busy.set(true);
                        spawn_local(async move {
                            let result = async {
                                let config: ConfigurationView = api::get("/api/configuration").await?;
                                let profile: Profile = api::post("/api/recipes/review", &request).await?;
                                Ok::<_, ApiError>(SaveProfile { revision: config.revision, name, profile, create: true })
                            }.await;
                            match result {
                                Ok(request) => { reviewed.set(Some(request)); ui.error.set(None); }
                                Err(err) => ui.error.set(Some(err)),
                            }
                            ui.busy.set(false);
                        });
                    }>"Review imported setup"</button>
                    <button disabled=move || ui.busy.get() on:click=move |_| { importing.set(false); reviewed.set(None); source.set(String::new()); }>"Cancel import"</button>
                </div>
                <Review ui reviewed on_saved=Callback::new(move |_| { importing.set(false); source.set(String::new()); })/>
            </Show>
        </section>
    }
}
