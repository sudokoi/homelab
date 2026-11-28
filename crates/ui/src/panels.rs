use homelab_model::*;
use leptos::prelude::*;

fn flag(value: Option<bool>) -> String {
    match value {
        Some(true) => "Yes",
        Some(false) => "No",
        None => "Unavailable",
    }
    .into()
}

#[component]
fn Row(label: &'static str, value: String) -> impl IntoView {
    view! { <div class="row"><dt>{label}</dt><dd>{value}</dd></div> }
}

#[component]
fn Metric(label: &'static str, value: String, detail: String) -> impl IntoView {
    view! { <div class="metric"><h2>{label}</h2><strong>{value}</strong><p>{detail}</p></div> }
}

#[component]
pub fn Health(report: Inspection) -> impl IntoView {
    let memory = report
        .memory
        .as_ref()
        .map(|memory| {
            format!(
                "{:.0} MiB",
                (memory.total_bytes - memory.available_bytes) as f64 / 1048576.0
            )
        })
        .unwrap_or("Unavailable".into());
    let memory_detail = report
        .memory
        .map(|memory| format!("{:.0} MiB total", memory.total_bytes as f64 / 1048576.0))
        .unwrap_or_default();
    let disk = report
        .disk
        .map(|disk| {
            format!(
                "{:.1} GiB available of {:.1} GiB",
                disk.available_bytes as f64 / 1073741824.0,
                disk.total_bytes as f64 / 1073741824.0
            )
        })
        .unwrap_or("Unavailable".into());
    view! {
        <section class="metrics" aria-label="Hardware health">
            <Metric label="CPU use" value=report.cpu_percent.map(|cpu| format!("{cpu:.1}%")).unwrap_or("Unavailable".into())
                detail=report.load.map(|load| format!("Load {:.2} / {:.2} / {:.2}", load[0], load[1], load[2])).unwrap_or_default()/>
            <Metric label="Memory used" value=memory detail=memory_detail/>
            <Metric label="Temperature" value=report.temperature_c.map(|temp| format!("{temp:.1} °C")).unwrap_or("Unavailable".into())
                detail=report.throttled.map(|value| format!("Throttling flags 0x{value:x}")).unwrap_or("Throttling unavailable".into())/>
            <Metric label="Uptime" value=report.uptime_seconds.map(|seconds| format!("{:.1} hours", seconds / 3600.0)).unwrap_or("Unavailable".into())
                detail=if report.compatible { "Compatible Pi OS".into() } else { "Unsupported system".into() }/>
        </section>
        <p class="disk"><strong>"Root disk"</strong>{disk}</p>
        {(!report.incompatible.is_empty() || !report.warnings.is_empty()).then(|| view! {
            <ul class="warning">{report.incompatible.into_iter().chain(report.warnings).map(|warning| view! { <li>{warning}</li> }).collect_view()}</ul>
        })}
    }
}

#[component]
pub fn ServicesPanel(services: Services) -> impl IntoView {
    let ts = services.tailscale;
    let caddy = services.caddy;
    let connect = services.connect;
    let advertised = ts
        .desired
        .as_ref()
        .map(|config| {
            if config.advertise_routes.is_empty() {
                "None".into()
            } else {
                config.advertise_routes.join(", ")
            }
        })
        .unwrap_or("Unavailable".into());
    view! {
        <section class="services" aria-label="Services">
            <article>
                <div class="service-title"><h2>"Tailscale"</h2><span class="badge">{ts.backend.unwrap_or(if ts.service.installed { "Status unavailable".into() } else { "Not installed".into() })}</span></div>
                <dl>
                    <Row label="Version" value=ts.service.version.unwrap_or("Unavailable".into())/>
                    <Row label="Service active / starts at boot" value=format!("{} / {}", flag(ts.service.active), flag(ts.service.enabled))/>
                    <Row label="Tailscale addresses" value=if ts.addresses.is_empty() { "Unavailable".into() } else { ts.addresses.join(", ") }/>
                    <Row label="Advertised subnets" value=advertised/>
                    <Row label="Exit-node advertising" value=flag(ts.desired.as_ref().map(|config| config.advertise_exit_node))/>
                    <Row label="Reported primary routes" value=ts.approved_routes.map(|routes| if routes.is_empty() { "None".into() } else { routes.join(", ") }).unwrap_or("Unavailable".into())/>
                    <Row label="Key expiry" value=ts.key_expiry.unwrap_or("Unavailable".into())/>
                    <Row label="IPv4 / IPv6 forwarding" value=format!("{} / {}", flag(services.ipv4_forwarding), flag(services.ipv6_forwarding))/>
                    <Row label="Connected LAN subnets" value=if services.subnets.is_empty() { "None detected".into() } else { services.subnets.join(", ") }/>
                </dl>
                {ts.conflict.map(|conflict| view! { <p class="warning">{conflict}</p> })}
                {ts.health.into_iter().map(|health| view! { <p class="warning">{health}</p> }).collect_view()}
                {ts.auth_url.map(|url| view! { <a href=url target="_blank" rel="noreferrer">"Authenticate Tailscale"</a> })}
                <a href="https://login.tailscale.com/admin/machines" target="_blank" rel="noreferrer">"Open Tailscale admin console ↗"</a>
                <p class="fine">"Approve advertised routes and exit-node use in Tailscale. Reported routes do not prove end-to-end connectivity."</p>
            </article>
            <article>
                <div class="service-title"><h2>"Caddy"</h2><span class="badge">{if caddy.service.installed { "Installed" } else { "Not installed" }}</span></div>
                <dl>
                    <Row label="Version" value=caddy.service.version.unwrap_or("Unavailable".into())/>
                    <Row label="Service active / starts at boot" value=format!("{} / {}", flag(caddy.service.active), flag(caddy.service.enabled))/>
                    <Row label="Cloudflare module" value=if caddy.cloudflare_module { "Present".into() } else { "Not detected".into() }/>
                    <Row label="Credential file present" value=flag(caddy.credential_file_present)/>
                    <Row label="Web-port listeners" value=if caddy.web_listeners.is_empty() { "None detected".into() } else { caddy.web_listeners.join(", ") }/>
                    <Row label="Service domain" value=caddy.desired.as_ref().map(|config| config.service_domain.clone()).unwrap_or("Not adopted".into())/>
                </dl>
                {caddy.conflict.map(|conflict| view! { <p class="warning">{conflict}</p> })}
                {caddy.desired.map(|config| config.routes.into_iter().map(|route| view! { <p class="route"><code>{route.name}</code>" → "<code>{route.response.map(|r| format!("HTTP {}: {}", r.status, r.body)).unwrap_or(route.upstream)}</code></p> }).collect_view())}
                <p class="fine">"Listener inventory does not establish process ownership or certificate health."</p>
            </article>
            <article>
                <div class="service-title"><h2>"Raspberry Pi Connect"</h2><span class="badge">"Read-only"</span></div>
                <dl>
                    <Row label="Installed" value=flag(Some(connect.installed))/>
                    <Row label="Signed in" value=flag(connect.signed_in)/>
                    <Row label="Remote shell" value=connect.remote_shell.unwrap_or("Unavailable".into())/>
                    <Row label="Screen sharing" value=connect.screen_sharing.unwrap_or("Unavailable".into())/>
                    <Row label="User lingering" value=flag(connect.linger)/>
                </dl>
                <a href="https://connect.raspberrypi.com/" target="_blank" rel="noreferrer">"Open Connect portal ↗"</a>
                <p class="fine">"Lingering allows user services to run without a login session."</p>
            </article>
        </section>
    }
}
