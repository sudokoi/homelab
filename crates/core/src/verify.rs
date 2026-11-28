use std::{
    net::{IpAddr, SocketAddr},
    time::Duration,
};

use anyhow::Result;
use homelab_model::{CheckStatus, HealthCheck, Profile, Verification};
use tokio::{
    net::{TcpStream, lookup_host},
    time::timeout,
};

use crate::{
    caddy, inspect,
    ssh::{Credentials, HostTrust, Session},
};

/// Separate checks: neither a running process nor a successful proxy response is
/// treated as proof of DNS, listener isolation, or upstream health.
pub async fn verify(
    profile: &Profile,
    credentials: &Credentials,
    trust: HostTrust,
) -> Result<Verification> {
    let report = inspect::inspect(profile, credentials, trust.clone()).await?;
    from_report(profile, &report, credentials, trust).await
}

pub async fn from_report(
    profile: &Profile,
    report: &homelab_model::Inspection,
    credentials: &Credentials,
    trust: HostTrust,
) -> Result<Verification> {
    let mut checks = Vec::new();
    let observed = &report.services.caddy;
    let disabled = profile.caddy.as_ref().is_some_and(|config| !config.enabled);
    let service_ok = if disabled {
        !observed.service.installed
            || (observed.service.active == Some(false) && observed.service.enabled == Some(false))
    } else {
        observed.service.active == Some(true) && observed.service.enabled == Some(true)
    };
    let mut add = |category: &str, target: &str, status, detail: String| {
        checks.push(HealthCheck {
            expires_at: None,
            category: category.into(),
            target: target.into(),
            status,
            detail,
        })
    };
    add(
        "service",
        "Caddy",
        if service_ok {
            CheckStatus::Passed
        } else {
            CheckStatus::Failed
        },
        format!(
            "Expected service and boot startup: {}. Installed: {}; active: {:?}; boot startup: {:?}.",
            if disabled { "disabled" } else { "enabled" },
            observed.service.installed,
            observed.service.active,
            observed.service.enabled
        ),
    );
    if disabled {
        return Ok(Verification {
            observed_at: crate::now(),
            checks,
        });
    }
    add("configuration", "Caddyfile", if observed.configured.is_some() { CheckStatus::Passed } else { CheckStatus::Unavailable },
        "Checks whether the observed private configuration is representable. Apply also runs Caddy's validator before activation.".into());
    let address = caddy::address(&report.services.tailscale.addresses).ok();
    let listener_ok = address.is_some_and(|ip| private_listeners(&observed.web_listeners, ip));
    add(
        "listeners",
        "Pi web ports",
        if listener_ok {
            CheckStatus::Passed
        } else {
            CheckStatus::Failed
        },
        format!(
            "Port inventory (not process ownership): {}",
            observed.web_listeners.join(", ")
        ),
    );
    for ip in &report.services.lan_addresses {
        for port in [80, 443] {
            let address = format!("{ip}:{port}");
            let (status, detail) = match timeout(
                Duration::from_secs(3),
                TcpStream::connect(&address),
            )
            .await
            {
                Ok(Ok(_)) => (CheckStatus::Failed, "The LAN port accepted a connection."),
                Ok(Err(error)) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
                    (CheckStatus::Passed, "The LAN port refused the connection.")
                }
                _ => (
                    CheckStatus::Unavailable,
                    "The LAN address could not be checked from this controller. A timeout is not proof of isolation.",
                ),
            };
            add("lan_isolation", &address, status, detail.into());
        }
    }
    let Some(config) = &profile.caddy else {
        return Ok(Verification {
            observed_at: crate::now(),
            checks,
        });
    };
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(10))
        .connect_timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .tls_info(true)
        .build()?;
    let mut session = Session::connect(profile, credentials, trust).await?;
    for route in &config.routes {
        let host = format!("{}.{}", route.name, config.service_domain);
        let dns = timeout(Duration::from_secs(5), lookup_host((host.as_str(), 443))).await;
        let expected: Option<IpAddr> = address.and_then(|value| value.parse().ok());
        let resolved: Vec<IpAddr> = match dns {
            Ok(Ok(addresses)) => addresses.map(|address| address.ip()).collect(),
            _ => vec![],
        };
        let correct =
            !resolved.is_empty() && resolved.iter().all(|address| Some(*address) == expected);
        checks.push(HealthCheck {
            expires_at: None,
            category: "dns".into(),
            target: host.clone(),
            status: if correct {
                CheckStatus::Passed
            } else {
                CheckStatus::Failed
            },
            detail: format!(
                "Expected {}; resolved {:?}.",
                address.unwrap_or("an authenticated Tailscale address"),
                resolved
            ),
        });
        if correct {
            match client.get(format!("https://{host}/")).send().await {
                Ok(mut response) => {
                    checks.push(HealthCheck { expires_at: None, category:"controller_https".into(), target:host.clone(), status:CheckStatus::Passed,
                        detail:format!("Trusted HTTPS connection; HTTP {}. Upstream health is a separate check.", response.status().as_u16()) });
                    let expiry = response
                        .extensions()
                        .get::<reqwest::tls::TlsInfo>()
                        .and_then(|info| info.peer_certificate())
                        .and_then(|der| x509_parser::parse_x509_certificate(der).ok())
                        .map(|(_, certificate)| {
                            (
                                certificate.validity().not_after.to_string(),
                                certificate.validity().not_after.timestamp(),
                            )
                        });
                    checks.push(HealthCheck {
                        expires_at: expiry.as_ref().and_then(|(_, at)| u64::try_from(*at).ok()),
                        category: "certificate".into(),
                        target: host.clone(),
                        status: CheckStatus::Passed,
                        detail: format!(
                            "Trusted CA, hostname, and validity verified. Expires: {}.",
                            expiry.map(|(text, _)| text).unwrap_or("unavailable".into())
                        ),
                    });
                    if let Some(expected) = &route.response {
                        let status_matches = response.status().as_u16() == expected.status;
                        let mut body = Vec::new();
                        let mut readable = true;
                        loop {
                            match response.chunk().await {
                                Ok(Some(chunk)) if body.len() + chunk.len() <= 4096 => {
                                    body.extend_from_slice(&chunk)
                                }
                                Ok(None) => break,
                                _ => {
                                    readable = false;
                                    break;
                                }
                            }
                        }
                        checks.push(HealthCheck {
                            expires_at: None,
                            category: "static_response".into(), target: host.clone(),
                            status: if status_matches && readable && body == expected.body.as_bytes() { CheckStatus::Passed } else { CheckStatus::Failed },
                            detail: "Compared the response status and body with the saved static response.".into(),
                        });
                    }
                }
                Err(_) => {
                    checks.push(HealthCheck {
                        expires_at: None,
                        category: "controller_https".into(),
                        target: host.clone(),
                        status: CheckStatus::Failed,
                        detail: "Trusted HTTPS was not reachable from this controller.".into(),
                    });
                    checks.push(HealthCheck { expires_at: None, category:"certificate".into(), target:host.clone(), status:CheckStatus::Pending,
                        detail:"Certificate issuance may still be pending, or TLS/network access failed. No valid certificate was observed.".into() });
                }
            }
        } else {
            for category in ["controller_https", "certificate"] {
                checks.push(HealthCheck { expires_at: None, category:category.into(), target:host.clone(), status:CheckStatus::Unavailable,
                    detail:"Correct DNS resolution and Tailscale connectivity are required before this check.".into() });
            }
        }
        if route.response.is_some() {
            continue;
        }
        let command = format!(
            "command -v curl >/dev/null || exit 127\ncurl --silent --output /dev/null --write-out '%{{http_code}}' --max-time 8 --proto '=http,https' {}",
            shell_words::quote(&route.upstream)
        );
        let result = session.execute(&command, Duration::from_secs(12)).await;
        let (status, detail) = match result {
            Ok(output) if output.exit_code == 0 => {
                let code = String::from_utf8_lossy(&output.stdout).trim().parse::<u16>().unwrap_or(0);
                (if (200..500).contains(&code) { CheckStatus::Passed } else { CheckStatus::Failed },
                    format!("Upstream returned HTTP {code}. HTTPS certificate verification remains enabled."))
            }
            Ok(output) if output.exit_code == 127 => (CheckStatus::Unavailable, "curl is unavailable on the Pi.".into()),
            _ => (CheckStatus::Failed, "The upstream could not be reached from the Pi with normal certificate verification.".into()),
        };
        checks.push(HealthCheck {
            expires_at: None,
            category: "upstream".into(),
            target: route.name.clone(),
            status,
            detail,
        });
    }
    let _ = session.close().await;
    Ok(Verification {
        observed_at: crate::now(),
        checks,
    })
}

fn private_listeners(listeners: &[String], address: &str) -> bool {
    let mut http = false;
    let mut https = false;
    for listener in listeners {
        let Some((protocol, local)) = listener.split_once(' ') else {
            return false;
        };
        let Ok(socket) = local.parse::<SocketAddr>() else {
            return false;
        };
        match socket.port() {
            80 | 443 => {
                if socket.ip().to_string() != address {
                    return false;
                }
                http |= protocol == "tcp" && socket.port() == 80;
                https |= protocol == "tcp" && socket.port() == 443;
            }
            2019 if !socket.ip().is_loopback() => return false,
            _ => {}
        }
    }
    http && https
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listener_check_requires_private_http_https_and_local_admin() {
        let valid = [
            "tcp 100.64.0.10:80",
            "tcp 100.64.0.10:443",
            "udp 100.64.0.10:443",
            "tcp 127.0.0.1:2019",
        ]
        .map(String::from);
        assert!(private_listeners(&valid, "100.64.0.10"));
        assert!(!private_listeners(&[], "100.64.0.10"));
        for public in [
            "tcp 0.0.0.0:80",
            "udp [::]:443",
            "tcp 192.0.2.1:443",
            "tcp 0.0.0.0:2019",
        ] {
            let mut changed = valid.to_vec();
            changed.push(public.into());
            assert!(!private_listeners(&changed, "100.64.0.10"));
        }
    }
}
