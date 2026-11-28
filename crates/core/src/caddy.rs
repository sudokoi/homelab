//! Bounded, non-evaluating Caddyfile adoption. Unknown directives remain unmanaged.
use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, bail, ensure};
use homelab_model::{CaddyConfig, ServiceRoute, StaticResponse};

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
        let action = if let Some(response) = &route.response {
            format!("respond {} {}", quote_body(&response.body), response.status)
        } else {
            format!("reverse_proxy {}", route.upstream)
        };
        text.push_str(&format!(
            "    @{} host {}.{domain}\n    handle @{} {{\n        {action}\n    }}\n",
            route.name, route.name, route.name
        ));
    }
    text.push_str(&format!(
        "    handle {{\n        respond {} 404\n    }}\n}}\n",
        quote_body(&config.not_found_body)
    ));
    Ok(text)
}

fn quote_body(body: &str) -> String {
    // Caddyfile strings only unescape quotes, not JSON escapes such as \n or \\.
    // Backticks preserve literal newlines and backslashes. Validation excludes backticks.
    if body.contains(['\\', '\n', '\t']) {
        format!("`{body}`")
    } else {
        format!("\"{}\"", body.replace('"', "\\\""))
    }
}

#[derive(Debug)]
enum Token {
    Word(String),
    Open,
    Close,
    Line,
}

#[derive(Debug)]
struct Node {
    words: Vec<String>,
    children: Option<Vec<Node>>,
}

fn tokenize(text: &str) -> Result<Vec<Token>> {
    ensure!(text.len() <= 65536, "Caddyfile is too large for adoption.");
    let mut chars = text.char_indices().peekable();
    let mut tokens = Vec::new();
    while let Some((start, c)) = chars.next() {
        match c {
            '\n' => tokens.push(Token::Line),
            c if c.is_whitespace() => {}
            '#' => {
                for (_, c) in chars.by_ref() {
                    if c == '\n' {
                        tokens.push(Token::Line);
                        break;
                    }
                }
            }
            '"' | '`' => {
                let mut closed = false;
                let mut word = String::new();
                let mut escaped = false;
                for (_, next) in chars.by_ref() {
                    if c == '"' && escaped {
                        if next != '"' {
                            word.push('\\');
                        }
                        word.push(next);
                        escaped = false;
                    } else if c == '"' && next == '\\' {
                        escaped = true;
                    } else if next == c {
                        closed = true;
                        break;
                    } else {
                        word.push(next);
                    }
                }
                ensure!(closed, "Unterminated Caddyfile string.");
                ensure!(
                    chars.peek().is_none_or(|(_, c)| c.is_whitespace()),
                    "Caddyfile tokens require whitespace."
                );
                tokens.push(Token::Word(word));
            }
            '{' | '}' if chars.peek().is_none_or(|(_, c)| c.is_whitespace()) => {
                tokens.push(if c == '{' { Token::Open } else { Token::Close });
            }
            _ => {
                let mut end = start + c.len_utf8();
                while let Some((index, next)) = chars.peek() {
                    if next.is_whitespace() {
                        break;
                    }
                    end = index + next.len_utf8();
                    chars.next();
                }
                tokens.push(Token::Word(text[start..end].into()));
            }
        }
    }
    Ok(tokens)
}

fn parse(text: &str) -> Result<Vec<Node>> {
    let mut stack: Vec<Vec<Node>> = vec![vec![]];
    let mut words = Vec::new();
    let mut require_newline = false;
    for token in tokenize(text)?.into_iter().chain([Token::Line]) {
        ensure!(
            !require_newline || matches!(token, Token::Line),
            "Caddyfile block braces require line breaks."
        );
        match token {
            Token::Word(word) => words.push(word),
            Token::Line => {
                require_newline = false;
                if !words.is_empty() {
                    stack.last_mut().unwrap().push(Node {
                        words: std::mem::take(&mut words),
                        children: None,
                    });
                }
            }
            Token::Open => {
                require_newline = true;
                ensure!(
                    stack.len() < 8,
                    "Caddyfile nesting exceeds the adoption limit."
                );
                stack.last_mut().unwrap().push(Node {
                    words: std::mem::take(&mut words),
                    children: None,
                });
                stack.push(vec![]);
            }
            Token::Close => {
                require_newline = true;
                ensure!(stack.len() > 1, "Unbalanced Caddyfile block.");
                ensure!(
                    words.is_empty(),
                    "A closing Caddyfile brace must start a line."
                );
                let children = stack.pop().unwrap();
                stack.last_mut().unwrap().last_mut().unwrap().children = Some(children);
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

fn response(node: &Node) -> Result<StaticResponse> {
    ensure!(
        node.children.is_none() && node.words.first().is_some_and(|w| w == "respond"),
        "Unsupported static response."
    );
    let (body, status) = match node.words.as_slice() {
        [_, body, status] => (body.clone(), status.parse::<u16>().ok()),
        [_, value] => match value.parse::<u16>() {
            Ok(status) => (String::new(), Some(status)),
            Err(_) => (value.clone(), Some(200)),
        },
        _ => bail!("Unsupported static response."),
    };
    Ok(StaticResponse {
        body,
        status: status.ok_or_else(|| anyhow::anyhow!("Invalid response status."))?,
    })
}

/// Preserve supported semantics without evaluating imports, placeholders, or credentials.
pub fn adopt(text: &str, address: &str, enabled: bool) -> Result<CaddyConfig> {
    self::address(&[address.into()])?;
    let nodes = parse(text)?;
    ensure!(
        nodes.len() == 3,
        "Adoption requires one global block, one HTTP redirect, and one wildcard site."
    );
    let global = nodes
        .iter()
        .find(|node| node.words.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Private listener configuration is missing."))?;
    let globals = global.children.as_deref().unwrap_or_default();
    ensure!(
        globals.len() == 2
            && globals
                .iter()
                .any(|n| directive(n, &["default_bind", address]))
            && globals
                .iter()
                .any(|n| directive(n, &["auto_https", "disable_redirects"])),
        "Caddy listeners or global options cannot be represented."
    );
    let site = nodes
        .iter()
        .find(|node| {
            node.words.len() == 1
                && (node.words[0].starts_with("*.") || node.words[0].starts_with("https://*."))
        })
        .ok_or_else(|| anyhow::anyhow!("One wildcard HTTPS site is required."))?;
    let domain = site.words[0]
        .strip_prefix("https://")
        .unwrap_or(&site.words[0])
        .strip_prefix("*.")
        .unwrap();
    let redirect = nodes
        .iter()
        .find(|node| node.words == [format!("http://*.{domain}")])
        .ok_or_else(|| anyhow::anyhow!("A matching wildcard HTTP redirect is required."))?;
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
    let mut tls_seen = false;
    let mut matchers = BTreeMap::new();
    let mut handlers = Vec::new();
    let mut fallback = None;
    for node in body {
        match node.words.first().map(String::as_str) {
            Some("tls") if node.words.len() == 1 && !tls_seen => {
                let tls = node.children.as_deref().unwrap_or_default();
                ensure!(
                    tls.len() == 2
                        && tls
                            .iter()
                            .any(|n| directive(n, &["dns", "cloudflare", "{env.CF_API_TOKEN}"]))
                        && tls
                            .iter()
                            .any(|n| directive(n, &["resolvers", "1.1.1.1", "1.0.0.1"])),
                    "TLS requires Cloudflare DNS validation through an environment credential."
                );
                tls_seen = true;
            }
            Some(name) if name.starts_with('@') => {
                let host = if node.children.is_none()
                    && node.words.len() == 3
                    && node.words[1] == "host"
                {
                    &node.words[2]
                } else {
                    let children = node.children.as_deref().unwrap_or_default();
                    ensure!(
                        node.words.len() == 1
                            && children.len() == 1
                            && children[0].children.is_none()
                            && children[0].words.len() == 2
                            && children[0].words[0] == "host",
                        "Only single-host matchers can be adopted."
                    );
                    &children[0].words[1]
                };
                ensure!(
                    matchers.insert(name, host).is_none(),
                    "Duplicate matcher names cannot be adopted."
                );
            }
            Some("handle") if node.words.len() == 1 && fallback.is_none() => {
                let children = node.children.as_deref().unwrap_or_default();
                ensure!(children.len() == 1, "Unsupported fallback.");
                let value = response(&children[0])?;
                ensure!(
                    value.status == 404,
                    "The unmatched-host response must use status 404."
                );
                fallback = Some(value.body);
            }
            Some("handle") if node.words.len() == 2 => handlers.push(node),
            _ => bail!(
                "A Caddy directive cannot be represented. The configuration will be preserved."
            ),
        }
    }
    ensure!(tls_seen, "TLS configuration is missing.");
    let mut config = CaddyConfig {
        enabled,
        service_domain: domain.into(),
        routes: vec![],
        not_found_body: fallback
            .ok_or_else(|| anyhow::anyhow!("An unmatched-host 404 response is required."))?,
    };
    let mut used = BTreeSet::new();
    for handler in handlers {
        let matcher = handler.words[1].as_str();
        ensure!(used.insert(matcher), "A matcher has more than one handler.");
        let host = matchers
            .get(matcher)
            .ok_or_else(|| anyhow::anyhow!("A handler has no explicit host matcher."))?;
        let name = host
            .strip_suffix(&format!(".{domain}"))
            .ok_or_else(|| anyhow::anyhow!("A service hostname is outside the service domain."))?;
        let action = handler.children.as_deref().unwrap_or_default();
        ensure!(
            action.len() == 1,
            "Custom route directives cannot be represented."
        );
        let mut route = ServiceRoute {
            name: name.into(),
            upstream: String::new(),
            response: None,
        };
        if action[0].words.first().is_some_and(|w| w == "respond") {
            route.response = Some(response(&action[0])?);
        } else {
            ensure!(
                action[0].children.is_none()
                    && action[0].words.len() == 2
                    && action[0].words[0] == "reverse_proxy",
                "Custom proxy directives cannot be represented."
            );
            let upstream = &action[0].words[1];
            route.upstream = if upstream.contains("://") {
                upstream.clone()
            } else {
                format!("http://{upstream}")
            };
        }
        config.routes.push(route);
    }
    ensure!(
        used.len() == matchers.len(),
        "Unused matchers cannot be adopted."
    );
    crate::config::validate_caddy(&config).map_err(|_| {
        anyhow::anyhow!("Service names, routes, or response text are outside the supported model.")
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
        assert_eq!(config.routes[1].upstream, "https://files.local:8443");
        assert_eq!(config.not_found_body, "No service configured.");
    }

    #[test]
    fn adopts_static_responses_matcher_blocks_and_reordered_directives() {
        let text = FILE
            .replace(
                "default_bind 100.64.0.10\n    auto_https disable_redirects",
                "auto_https disable_redirects\n    default_bind 100.64.0.10",
            )
            .replace(
                "@media host media.home.example.com",
                "@media {\n        host media.home.example.com\n    }",
            )
            .replace(
                "handle @media {\n        reverse_proxy http://127.0.0.1:8096\n    }",
                "handle @media {\n        respond \"Ready #1\\nnext line\" 201\n    }",
            )
            .replace(
                "*.home.example.com {\n    tls",
                "https://*.home.example.com {\n    tls",
            );
        let config = adopt(&text, "100.64.0.10", true).unwrap();
        assert_eq!(
            config.routes[0].response.as_ref().unwrap().body,
            "Ready #1\\nnext line"
        );
        assert_eq!(
            adopt(
                &render(&config, "100.64.0.10").unwrap(),
                "100.64.0.10",
                true
            )
            .unwrap(),
            config
        );
        let moved = FILE
            .replace("    @media host media.home.example.com\n", "")
            .replace(
                "    @files host",
                "    @media host media.home.example.com\n    @files host",
            );
        assert!(adopt(&moved, "100.64.0.10", true).is_ok());
        let multiline = text.replace("\"Ready #1\\nnext line\"", "`Ready #1\nnext line`");
        let config = adopt(&multiline, "100.64.0.10", true).unwrap();
        assert_eq!(
            config.routes[0].response.as_ref().unwrap().body,
            "Ready #1\nnext line"
        );
        assert_eq!(
            adopt(
                &render(&config, "100.64.0.10").unwrap(),
                "100.64.0.10",
                true
            )
            .unwrap(),
            config
        );
    }

    #[test]
    fn generated_configuration_round_trips_without_public_bindings_or_tls_bypass() {
        let config = adopt(FILE, "100.64.0.10", true).unwrap();
        let rendered = render(&config, "100.64.0.20").unwrap();
        assert_eq!(adopt(&rendered, "100.64.0.20", true).unwrap(), config);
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
                "@media host media.home.example.com",
                "@media { host media.home.example.com }",
            ),
            FILE.replace(
                "reverse_proxy http://127.0.0.1:8096",
                "respond \"{env.SECRET}\" 200",
            ),
            FILE.replace("reverse_proxy http://127.0.0.1:8096", "import secret-file"),
            FILE.replace("{env.CF_API_TOKEN}", "do-not-echo-token"),
            FILE.replace("@files", "@media"),
            FILE.replace("files.home.example.com", "deeper.files.home.example.com"),
            FILE.replace(
                "https://files.local:8443",
                "https://user:do-not-echo-token@files.local",
            ),
            FILE.replace(
                "    handle @files",
                "    header X-Test value\n    handle @files",
            ),
        ] {
            let error = adopt(&changed, "100.64.0.10", true).unwrap_err();
            assert!(!error.to_string().contains("do-not-echo-token"));
        }
    }
}
