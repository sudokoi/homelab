use anyhow::{Result, ensure};
use homelab_model::{FORMAT_VERSION, Profile, Recipe};
use std::path::Path;

use crate::config::{create_private_file, validate_profile};

pub fn export(profile: &Profile, path: &Path) -> Result<()> {
    create_private_file(path, text(profile)?.as_bytes())
}

pub fn text(profile: &Profile) -> Result<String> {
    validate_profile(profile)?;
    let recipe = Recipe::from(profile);
    Ok(toml::to_string_pretty(&recipe)?)
}

pub fn import(text: &str, connection: &Profile) -> Result<Profile> {
    let recipe: Recipe = toml::from_str(text)
        .map_err(|_| anyhow::anyhow!("Invalid setup recipe. Unknown fields are not permitted."))?;
    ensure!(
        recipe.version == FORMAT_VERSION,
        "Unsupported recipe version."
    );
    let profile = Profile {
        tailscale: recipe.tailscale,
        caddy: recipe.caddy,
        baseline: None,
        ..connection.clone()
    };
    validate_profile(&profile)?;
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipe_excludes_connection_identity_and_baseline() {
        let settings: homelab_model::Settings =
            toml::from_str(include_str!("../../../examples/homelab.toml")).unwrap();
        let mut source = settings.profiles["pi"].clone();
        source.baseline = Some("source-machine-state".into());
        source.monitoring.enabled = true;
        source.caddy = Some(
            crate::caddy::adopt(
                include_str!("../tests/fixtures/Caddyfile"),
                "100.64.0.10",
                true,
            )
            .unwrap(),
        );
        let route = &mut source.caddy.as_mut().unwrap().routes[0];
        route.upstream.clear();
        route.response = Some(homelab_model::StaticResponse {
            body: "Ready\nnext line".into(),
            status: 201,
        });
        let text = toml::to_string(&Recipe::from(&source)).unwrap();
        for excluded in [
            "identity_file",
            "known_hosts",
            "baseline",
            "monitoring",
            "your-user",
            "raspberrypi.local",
        ] {
            assert!(!text.contains(excluded));
        }
        let target = Profile {
            host: "replacement.local".into(),
            monitoring: homelab_model::MonitoringConfig {
                interval_seconds: 600,
                ..Default::default()
            },
            ..source.clone()
        };
        let imported = import(&text, &target).unwrap();
        assert_eq!(imported.host, "replacement.local");
        assert!(imported.baseline.is_none());
        assert_eq!(imported.caddy, source.caddy);
        assert_eq!(imported.monitoring, target.monitoring);
    }

    #[test]
    fn rejects_recipe_with_token() {
        let settings: homelab_model::Settings =
            toml::from_str(include_str!("../../../examples/homelab.toml")).unwrap();
        assert!(
            import(
                "version = 1\ncf_api_token = \"secret\"",
                &settings.profiles["pi"]
            )
            .is_err()
        );
    }
}
