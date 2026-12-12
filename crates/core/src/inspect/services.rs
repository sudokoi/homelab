use std::collections::BTreeMap;

use homelab_model::{ServiceState, Services, TailscaleConfig};
use serde_json::Value;

use crate::{caddy, controller::digest};

fn boolean(value: &str) -> Option<bool> {
    match value {
        "yes" | "1" => Some(true),
        "no" | "0" => Some(false),
        _ => None,
    }
}

fn service(installed: bool, text: &str, version: &str) -> ServiceState {
    let active = super::value(text, "ActiveState").and_then(|value| match value.as_str() {
        "active" => Some(true),
        "inactive" | "failed" => Some(false),
        _ => None,
    });
    let enabled = super::value(text, "UnitFileState").and_then(|value| match value.as_str() {
        "enabled" => Some(true),
        "disabled" | "masked" => Some(false),
        _ => None,
    });
    ServiceState {
        installed,
        active,
        enabled,
        version: (!version.is_empty()).then(|| version.chars().take(120).collect()),
    }
}

fn strings(value: &Value) -> Option<Vec<String>> {
    value
        .as_array()?
        .iter()
        .map(|value| value.as_str().map(str::to_owned))
        .collect()
}

pub fn parse(sections: &BTreeMap<&str, &str>) -> Services {
    let get = |name| sections.get(name).copied().unwrap_or("");
    let mut result = Services {
        monitor: super::value(get("monitor_service"), "LoadState")
            .map(|state| service(state != "not-found", get("monitor_service"), "")),
        ipv4_forwarding: boolean(get("ipv4_forwarding")),
        ipv6_forwarding: boolean(get("ipv6_forwarding")),
        persistent_forwarding: boolean(get("persistent_forwarding")),
        ..Default::default()
    };
    result.tailscale.service = service(
        get("tailscale_installed") == "yes",
        get("tailscale_service"),
        get("tailscale_version"),
    );
    if let Ok(status) = serde_json::from_str::<Value>(get("tailscale_status")) {
        let ts = &mut result.tailscale;
        ts.backend = status["BackendState"].as_str().map(str::to_owned);
        ts.addresses = strings(&status["TailscaleIPs"]).unwrap_or_default();
        ts.key_expiry = status["Self"]["KeyExpiry"].as_str().map(str::to_owned);
        // Only Tailscale's HTTPS login URL can become a link in the dashboard.
        ts.auth_url = status["AuthURL"]
            .as_str()
            .filter(|value| value.starts_with("https://login.tailscale.com/"))
            .map(str::to_owned);
        ts.health = strings(&status["Health"]).unwrap_or_default();
        ts.approved_routes = strings(&status["Self"]["PrimaryRoutes"]);
    }
    if result.tailscale.service.installed {
        result.tailscale.conflict = Some("Cannot read Tailscale preferences or service startup state. Adoption requires readable preferences.".into());
        if let (Ok(prefs), Some(enabled)) = (
            serde_json::from_str::<Value>(get("tailscale_prefs")),
            result.tailscale.service.enabled,
        ) {
            let routes = if prefs.get("AdvertiseRoutes").is_some_and(Value::is_null) {
                Some(vec![])
            } else {
                strings(&prefs["AdvertiseRoutes"])
            };
            if let (Some(routes), Some(want_running)) = (routes, prefs["WantRunning"].as_bool()) {
                let exit_v4 = routes.iter().any(|route| route == "0.0.0.0/0");
                let exit_v6 = routes.iter().any(|route| route == "::/0");
                let subnets: Vec<_> = routes
                    .into_iter()
                    .filter(|route| route != "0.0.0.0/0" && route != "::/0")
                    .collect();
                if exit_v4 != exit_v6
                    || subnets
                        .iter()
                        .any(|route| route.parse::<ipnet::Ipv4Net>().is_err())
                {
                    result.tailscale.conflict = Some("The advertised routes contain an unsupported IPv6 subnet or an incomplete exit-node route pair.".into());
                } else {
                    let config = TailscaleConfig {
                        enabled: want_running,
                        advertise_routes: subnets,
                        advertise_exit_node: exit_v4,
                    };
                    result.tailscale.configured = Some(config.clone());
                    if enabled == want_running
                        && result.tailscale.service.active == Some(want_running)
                    {
                        result.tailscale.desired = Some(config);
                        result.tailscale.conflict = None;
                    } else {
                        result.tailscale.conflict = Some("Tailscale running preferences, service state, and startup state differ. Review them before adoption.".into());
                    }
                }
            }
        }
    } else if get("tailscale_installed") == "no" {
        result.tailscale.desired = Some(TailscaleConfig {
            enabled: false,
            ..Default::default()
        });
    } else {
        result.tailscale.conflict = Some("Tailscale installation status is unavailable.".into());
    }
    result.caddy.service = service(
        get("caddy_installed") == "yes",
        get("caddy_service"),
        get("caddy_version"),
    );
    result.caddy.cloudflare_module = get("caddy_modules")
        .lines()
        .any(|line| line == "dns.providers.cloudflare");
    result.caddy.credential_file_present = boolean(get("caddy_credentials"));
    result.caddy.unit_hash =
        (!get("caddy_unit_hash").is_empty()).then(|| get("caddy_unit_hash").into());
    result.caddy.custom_dropins = !get("caddy_dropins").is_empty();
    result.caddy.incomplete_installation = get("caddy_incomplete") == "yes";
    let config = get("caddy_config");
    if !config.is_empty() {
        result.caddy.config_hash = Some(digest(config.as_bytes()));
    }
    if result.caddy.service.installed {
        let address = result
            .tailscale
            .addresses
            .iter()
            .find(|address| address.parse::<std::net::Ipv4Addr>().is_ok());
        result.caddy.conflict = Some("Caddy adoption requires a readable Caddyfile, the Cloudflare module, and an observed Tailscale IPv4 address.".into());
        if result.caddy.cloudflare_module
            && let (Some(address), Some(enabled)) = (address, result.caddy.service.enabled)
        {
            match caddy::adopt(config, address, enabled) {
                Ok(config) => {
                    result.caddy.configured = Some(config.clone());
                    if result.caddy.service.active == Some(enabled) {
                        result.caddy.desired = Some(config);
                        result.caddy.conflict = None;
                    } else {
                        result.caddy.conflict = Some("Caddy service state and startup state differ. Review them before adoption.".into());
                    }
                }
                Err(error) => result.caddy.conflict = Some(error.to_string()),
            }
        }
    } else if get("caddy_installed") != "no" {
        result.caddy.conflict = Some("Caddy installation status is unavailable.".into());
    }
    result.caddy.web_listeners = get("web_listeners")
        .lines()
        .filter_map(|line| {
            let fields = line.split_whitespace().collect::<Vec<_>>();
            let local = *fields.get(4)?;
            matches!(local.rsplit(':').next()?, "80" | "443" | "2019")
                .then(|| format!("{} {local}", fields[0]))
        })
        .collect();
    result.connect.installed = get("connect_installed") == "yes";
    result.connect.linger = boolean(get("linger"));
    for line in get("connect_status").lines() {
        if let Some((name, value)) = line.split_once(": ") {
            match name {
                "Signed in" => result.connect.signed_in = boolean(value),
                "Remote shell" => {
                    result.connect.remote_shell = Some(value.chars().take(100).collect())
                }
                "Screen sharing" => {
                    result.connect.screen_sharing = Some(value.chars().take(100).collect())
                }
                _ => {}
            }
        }
    }
    if let Ok(interfaces) = serde_json::from_str::<Vec<Value>>(get("interfaces")) {
        for interface in interfaces {
            if matches!(interface["ifname"].as_str(), Some("lo" | "tailscale0")) {
                continue;
            }
            if let Some(addresses) = interface["addr_info"].as_array() {
                for address in addresses {
                    if let (Some(ip), Some(prefix)) =
                        (address["local"].as_str(), address["prefixlen"].as_u64())
                        && let Ok(network) = format!("{ip}/{prefix}").parse::<ipnet::Ipv4Net>()
                    {
                        result.subnets.push(network.trunc().to_string());
                        result.lan_addresses.push(ip.into());
                    }
                }
            }
        }
    }
    result.subnets.sort();
    result.subnets.dedup();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_advertisements_without_copying_tailscale_identity() {
        let sections = BTreeMap::from([
            ("tailscale_installed", "yes"),
            (
                "tailscale_service",
                "ActiveState=active\nUnitFileState=enabled",
            ),
            (
                "tailscale_status",
                r#"{"BackendState":"Running","TailscaleIPs":["100.64.0.10"],"Self":{"PrimaryRoutes":["192.0.2.0/24"]}}"#,
            ),
            (
                "tailscale_prefs",
                r#"{"WantRunning":true,"AdvertiseRoutes":["192.0.2.0/24","0.0.0.0/0","::/0"],"Config":{"PrivateNodeKey":"do-not-copy"}}"#,
            ),
            ("caddy_installed", "no"),
            ("connect_installed", "yes"),
            (
                "connect_status",
                "Signed in: yes\nRemote shell: allowed (0 sessions active)\nScreen sharing: unavailable",
            ),
            ("linger", "no"),
        ]);
        let services = parse(&sections);
        let desired = services.tailscale.desired.as_ref().unwrap();
        assert!(desired.advertise_exit_node);
        assert_eq!(desired.advertise_routes, ["192.0.2.0/24"]);
        assert_eq!(services.connect.signed_in, Some(true));
        assert_eq!(services.connect.linger, Some(false));
        assert!(
            !serde_json::to_string(&services)
                .unwrap()
                .contains("do-not-copy")
        );
    }

    #[test]
    fn unreadable_prefs_and_partial_exit_routes_block_adoption() {
        for prefs in [
            "",
            "{}",
            r#"{"WantRunning":true,"AdvertiseRoutes":["0.0.0.0/0"]}"#,
        ] {
            let sections = BTreeMap::from([
                ("tailscale_installed", "yes"),
                (
                    "tailscale_service",
                    "ActiveState=active\nUnitFileState=enabled",
                ),
                ("tailscale_prefs", prefs),
            ]);
            let result = parse(&sections);
            assert!(result.tailscale.desired.is_none());
            assert!(result.tailscale.conflict.is_some());
        }
    }
}
