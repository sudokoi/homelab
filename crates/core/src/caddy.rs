//! A deliberately bounded Caddyfile reader. Unsupported directives prevent adoption.
use anyhow::{Result, bail, ensure};
use homelab_model::{CaddyConfig, ServiceRoute};

pub const UNIT: &str = include_str!("provision/caddy.service");

pub fn address(addresses: &[String]) -> Result<&str> {
    addresses
        .iter()
        .find(|value| {
            value.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| {
                ipnet::Ipv4Net::new(std::net::Ipv4Addr::new(100, 64, 0, 0), 10)
                    .unwrap()
                    .contains(&ip)
            })
        })
        .map(String::as_str)
        .ok_or_else(|| anyhow::anyhow!("An observed Tailscale IPv4 address is required."))
}

pub fn render(config: &CaddyConfig, address: &str) -> Result<String> {
    crate::config::validate_caddy(config)?;
    self::address(&[address.into()])?;
    let domain = &config.service_domain;
    let mut text = format!(
        "{{\n    default_bind {address}\n    auto_https disable_redirects\n}}\nhttp://*.{domain} {{\n    redir https://{{host}}{{uri}} permanent\n}}\n*.{domain} {{\n    tls {{\n        dns cloudflare {{env.CF_API_TOKEN}}\n        resolvers 1.1.1.1 1.0.0.1\n    }}\n"
    );
    for route in &config.routes {
        text.push_str(&format!(
            "    @{} host {}.{domain}\n    handle @{} {{\n        reverse_proxy {}\n    }}\n",
            route.name, route.name, route.name, route.upstream
        ));
    }
    text.push_str("    handle {\n        respond \"Not found\" 404\n    }\n}\n");
    Ok(text)
}

#[derive(Debug, PartialEq, Eq)]
struct Node {
    words: Vec<String>,
    children: Option<Vec<Node>>,
}

fn parse(text: &str) -> Result<Vec<Node>> {
    ensure!(text.len() <= 65536, "Caddyfile is too large for adoption.");
    let mut stack: Vec<Vec<Node>> = vec![vec![]];
    for line in text.lines() {
        let words = shell_words::split(line)
            .map_err(|_| anyhow::anyhow!("Unsupported Caddyfile quoting."))?;
        let words: Vec<_> = words
            .into_iter()
            .take_while(|word| !word.starts_with('#'))
            .collect();
        if words.is_empty() {
            continue;
        }
        if words == ["}"] {
            ensure!(stack.len() > 1, "Unbalanced Caddyfile block.");
            let children = stack.pop().unwrap();
            stack.last_mut().unwrap().last_mut().unwrap().children = Some(children);
        } else {
            let block = words.last().is_some_and(|word| word == "{");
            let mut words = words;
            if block {
                words.pop();
            }
            ensure!(
                !words.iter().any(|word| word == "{" || word == "}"),
                "Caddyfile blocks must use separate lines."
            );
            stack.last_mut().unwrap().push(Node {
                words,
                children: None,
            });
            if block {
                ensure!(
                    stack.len() < 8,
                    "Caddyfile nesting exceeds the adoption limit."
                );
                stack.push(vec![]);
            }
        }
    }
    ensure!(stack.len() == 1, "Unbalanced Caddyfile block.");
    Ok(stack.pop().unwrap())
}

fn directive(node: &Node, words: &[&str]) -> bool {
    node.children.is_none()
        && node
            .words
            .iter()
            .map(String::as_str)
            .eq(words.iter().copied())
}

/// Recognizes one private wildcard site, explicit host proxies, and a 404 fallback.
/// Tokens and unsupported Caddyfile text never appear in the returned model or errors.
pub fn adopt(text: &str, address: &str, enabled: bool) -> Result<CaddyConfig> {
    ensure!(!text.is_empty(), "Caddyfile is unavailable.");
    let ip: std::net::Ipv4Addr = address.parse()?;
    ensure!(
        ipnet::Ipv4Net::new(std::net::Ipv4Addr::new(100, 64, 0, 0), 10)?.contains(&ip),
        "Caddy requires a Tailscale IPv4 address."
    );
    let nodes = parse(text)?;
    ensure!(
        nodes.len() == 3,
        "Caddy adoption supports one global block, one HTTP redirect, and one wildcard site."
    );
    let global = &nodes[0];
    ensure!(
        global.words.is_empty(),
        "Caddyfile must start with the private listener configuration."
    );
    let globals = global.children.as_deref().unwrap_or_default();
    ensure!(
        globals.len() == 2
            && directive(&globals[0], &["default_bind", address])
            && directive(&globals[1], &["auto_https", "disable_redirects"]),
        "Caddy listeners or global options cannot be represented by V1."
    );
    let site = &nodes[2];
    ensure!(
        site.words.len() == 1,
        "Caddy supports one service domain per profile."
    );
    let domain = site.words[0]
        .strip_prefix("*.")
        .ok_or_else(|| anyhow::anyhow!("Caddy requires a wildcard service domain."))?;
    let redirect = &nodes[1];
    ensure!(
        redirect.words == [format!("http://*.{domain}")],
        "Unsupported HTTP site."
    );
    let redirect_body = redirect.children.as_deref().unwrap_or_default();
    ensure!(
        redirect_body.len() == 1
            && directive(
                &redirect_body[0],
                &["redir", "https://{host}{uri}", "permanent"]
            ),
        "Unsupported HTTP redirect."
    );
    let body = site.children.as_deref().unwrap_or_default();
    ensure!(
        body.len() >= 2,
        "Caddy requires TLS settings and a 404 fallback."
    );
    let tls = &body[0];
    ensure!(tls.words == ["tls"], "Unsupported TLS configuration.");
    let tls = tls.children.as_deref().unwrap_or_default();
    ensure!(
        tls.len() == 2
            && directive(&tls[0], &["dns", "cloudflare", "{env.CF_API_TOKEN}"])
            && directive(&tls[1], &["resolvers", "1.1.1.1", "1.0.0.1"]),
        "Caddy adoption requires Cloudflare DNS validation through an environment credential."
    );
    let fallback = body.last().unwrap();
    let fallback_body = fallback.children.as_deref().unwrap_or_default();
    ensure!(
        fallback.words == ["handle"]
            && fallback_body.len() == 1
            && fallback_body[0].children.is_none()
            && fallback_body[0].words.len() == 3
            && fallback_body[0].words[0] == "respond"
            && fallback_body[0].words[2] == "404",
        "Caddy requires an unmatched-host 404 fallback."
    );
    let routes = &body[1..body.len() - 1];
    ensure!(
        routes.len().is_multiple_of(2),
        "Unsupported Caddy route structure."
    );
    let mut config = CaddyConfig {
        enabled,
        service_domain: domain.into(),
        routes: vec![],
    };
    let mut matchers = std::collections::BTreeSet::new();
    for pair in routes.as_chunks::<2>().0 {
        let matcher = &pair[0];
        ensure!(
            matcher.children.is_none()
                && matcher.words.len() == 3
                && matcher.words[0].starts_with('@')
                && matcher.words[1] == "host",
            "Only explicit hostname matchers can be adopted."
        );
        ensure!(
            matchers.insert(&matcher.words[0]),
            "Duplicate Caddy matcher names cannot be adopted."
        );
        let name = matcher.words[2]
            .strip_suffix(&format!(".{domain}"))
            .ok_or_else(|| anyhow::anyhow!("A service hostname is outside the service domain."))?;
        let handler = &pair[1];
        ensure!(
            handler.words == ["handle", &matcher.words[0]],
            "Unsupported Caddy handler."
        );
        let upstream = handler.children.as_deref().unwrap_or_default();
        if upstream
            .first()
            .is_some_and(|node| node.words.first().is_some_and(|word| word == "respond"))
        {
            bail!(
                "A service route uses a static response. V1 can adopt only HTTP/HTTPS reverse-proxy routes."
            );
        }
        ensure!(
            upstream.len() == 1
                && upstream[0].children.is_none()
                && upstream[0].words.len() == 2
                && upstream[0].words[0] == "reverse_proxy",
            "Custom proxy directives cannot be represented by V1."
        );
        config.routes.push(ServiceRoute {
            name: name.into(),
            upstream: upstream[0].words[1].clone(),
        });
    }
    crate::config::validate_caddy(&config).map_err(|_| {
        anyhow::anyhow!("Caddy service names or upstreams are outside the V1 model.")
    })?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    const FILE: &str = include_str!("../tests/fixtures/Caddyfile");

    #[test]
    fn adopts_explicit_private_http_and_https_routes() {
        let config = adopt(FILE, "100.64.0.10", true).unwrap();
        assert_eq!(config.service_domain, "home.example.com");
        assert_eq!(config.routes.len(), 2);
        assert_eq!(config.routes[1].upstream, "https://files.local:8443");
    }

    #[test]
    fn generated_configuration_round_trips_without_public_bindings_or_tls_bypass() {
        let config = adopt(FILE, "100.64.0.10", true).unwrap();
        let rendered = render(&config, "100.64.0.20").unwrap();
        assert_eq!(adopt(&rendered, "100.64.0.20", true).unwrap(), config);
        assert!(rendered.contains("default_bind 100.64.0.20"));
        assert!(rendered.contains("respond \"Not found\" 404"));
        assert!(!rendered.contains("tls_insecure_skip_verify"));
        assert!(!UNIT.contains("--environ"));
        assert!(UNIT.contains("Restart=on-failure"));
        for ip in ["0.0.0.0", "127.0.0.1", "192.0.2.1", "::"] {
            assert!(render(&config, ip).is_err());
        }
    }

    #[test]
    fn refuses_unrepresentable_or_public_configuration_without_echoing_it() {
        for changed in [
            FILE.replace("100.64.0.10", "0.0.0.0"),
            FILE.replace(
                "reverse_proxy http://127.0.0.1:8096",
                "respond \"ready\" 200",
            ),
            FILE.replace("reverse_proxy http://127.0.0.1:8096", "import secret-file"),
            FILE.replace("{env.CF_API_TOKEN}", "do-not-echo-token"),
            FILE.replace("@files", "@media"),
            FILE.replace("files.home.example.com", "deeper.files.home.example.com"),
            FILE.replace(
                "https://files.local:8443",
                "https://user:do-not-echo-token@files.local",
            ),
        ] {
            let error = adopt(&changed, "100.64.0.10", true).unwrap_err();
            assert!(!error.to_string().contains("do-not-echo-token"));
        }
    }
}
