use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use fs2::FileExt;
use homelab_model::{CaddyConfig, FORMAT_VERSION, Profile, Settings};

#[derive(Clone, Debug)]
pub struct Paths {
    pub config: PathBuf,
    pub state: PathBuf,
    pub cache: PathBuf,
}

impl Paths {
    pub fn discover(config: Option<PathBuf>) -> Result<Self> {
        let home = dirs::home_dir().context("Cannot find the home directory.")?;
        let environment = environment(&["XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_CACHE_HOME"])?;
        Self::from_environment(&home, &environment, config)
    }

    pub fn from_environment(
        home: &Path,
        env: &BTreeMap<String, String>,
        config: Option<PathBuf>,
    ) -> Result<Self> {
        let directory = |key: &str, fallback: &str| {
            env.get(key)
                .filter(|value| !value.is_empty() && Path::new(value).is_absolute())
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(fallback))
                .join("homelab")
        };
        Ok(Self {
            config: config
                .unwrap_or_else(|| directory("XDG_CONFIG_HOME", ".config").join("config.toml")),
            state: directory("XDG_STATE_HOME", ".local/state"),
            cache: directory("XDG_CACHE_HOME", ".cache"),
        })
    }
}

pub fn expand_home(path: &str) -> Result<PathBuf> {
    if let Some(rest) = path.strip_prefix("~/") {
        return Ok(dirs::home_dir()
            .context("Cannot find the home directory.")?
            .join(rest));
    }
    ensure!(
        !path.starts_with('~'),
        "Use ~/ or an absolute path for SSH files."
    );
    Ok(PathBuf::from(path))
}

pub fn load(path: &Path) -> Result<Settings> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Settings::default());
        }
        Err(error) => return Err(error).context("Cannot read configuration."),
    };
    // Do not attach parser output: it can echo a mistakenly supplied credential.
    let settings: Settings = toml::from_str(&text)
        .map_err(|_| anyhow::anyhow!("Invalid configuration. Check TOML fields and types."))?;
    validate(&settings)?;
    Ok(settings)
}

pub fn save(path: &Path, settings: &Settings) -> Result<()> {
    validate(settings)?;
    let file = prepare_file(path, toml::to_string_pretty(settings)?.as_bytes())?;
    file.persist(path).map_err(|error| error.error)?;
    sync_parent(path)
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn sync_parent(path: &Path) -> Result<()> {
    #[cfg(unix)]
    std::fs::File::open(parent(path))?.sync_all()?;
    Ok(())
}

fn prepare_file(path: &Path, bytes: &[u8]) -> Result<tempfile::NamedTempFile> {
    let parent = parent(path);
    std::fs::create_dir_all(parent)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        file.as_file()
            .set_permissions(std::fs::Permissions::from_mode(0o600))?;
    }
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    Ok(file)
}

pub fn create_private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    prepare_file(path, bytes)?
        .persist_noclobber(path)
        .map_err(|error| error.error)?;
    sync_parent(path)
}

/// Serialize profile imports so concurrent CLI processes cannot discard each other's changes.
pub fn add_profile(path: &Path, name: String, profile: Profile) -> Result<()> {
    let _lock = lock(path)?;
    let mut settings = load(path)?;
    ensure!(
        !settings.profiles.contains_key(&name),
        "Profile already exists. Use a new profile name."
    );
    settings.profiles.insert(name, profile);
    save(path, &settings)
}

fn lock(path: &Path) -> Result<std::fs::File> {
    std::fs::create_dir_all(parent(path))?;
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let lock = options.open(path.with_extension("lock"))?;
    lock.lock_exclusive()?;
    Ok(lock)
}

pub fn replace_profile(
    path: &Path,
    name: &str,
    expected: &Profile,
    replacement: Profile,
) -> Result<()> {
    let _lock = lock(path)?;
    let mut settings = load(path)?;
    ensure!(
        settings.profiles.get(name) == Some(expected),
        "The saved profile changed. Inspect it again before adoption."
    );
    settings.profiles.insert(name.into(), replacement);
    save(path, &settings)
}

pub fn view(path: &Path) -> Result<homelab_model::ConfigurationView> {
    let settings = load(path)?;
    let text = toml::to_string_pretty(&settings)?;
    Ok(homelab_model::ConfigurationView {
        revision: crate::controller::digest(text.as_bytes()),
        text,
        overrides: settings
            .profiles
            .iter()
            .map(|(name, profile)| Ok((name.clone(), effective(profile)?.1)))
            .collect::<Result<_>>()?,
        settings,
    })
}

/// Compare a canonical revision while holding the same lock used by adoption.
/// Environment-controlled fields cannot be edited, and baselines remain app-owned.
pub fn edit(path: &Path, request: &homelab_model::SaveConfiguration) -> Result<()> {
    let _guard = lock(path)?;
    let saved = load(path)?;
    ensure!(
        crate::controller::digest(toml::to_string_pretty(&saved)?.as_bytes()) == request.revision,
        "Configuration changed. Reload it before saving."
    );
    let replacement: Settings = toml::from_str(&request.text)
        .map_err(|_| anyhow::anyhow!("Invalid configuration. Check TOML fields and types."))?;
    save_edit(path, &saved, replacement)
}

pub fn edit_profile(path: &Path, request: &homelab_model::SaveProfile) -> Result<()> {
    let _guard = lock(path)?;
    let saved = load(path)?;
    ensure!(
        crate::controller::digest(toml::to_string_pretty(&saved)?.as_bytes()) == request.revision,
        "Configuration changed. Reload it before saving."
    );
    ensure!(
        saved.profiles.contains_key(&request.name) != request.create,
        "The profile already exists or was removed. Reload configuration."
    );
    let mut replacement = saved.clone();
    replacement
        .profiles
        .insert(request.name.clone(), request.profile.clone());
    save_edit(path, &saved, replacement)
}

fn save_edit(path: &Path, saved: &Settings, mut replacement: Settings) -> Result<()> {
    validate(&replacement)?;
    for (name, proposed) in &mut replacement.profiles {
        if let Some(original) = saved.profiles.get(name) {
            let (_, overrides) = effective(original)?;
            let before = serde_json::to_value(original)?;
            let after = serde_json::to_value(&*proposed)?;
            for field in overrides {
                let pointer = format!("/{}", field.replace('.', "/"));
                ensure!(
                    before.pointer(&pointer) == after.pointer(&pointer),
                    "An environment-controlled field is read-only. Remove its override before editing it."
                );
            }
            ensure!(
                proposed.baseline == original.baseline,
                "Baselines are managed by adoption and apply. Do not edit them manually."
            );
            if (
                proposed.host.as_str(),
                proposed.user.as_str(),
                proposed.port,
            ) != (
                original.host.as_str(),
                original.user.as_str(),
                original.port,
            ) {
                proposed.baseline = None;
            }
        } else {
            ensure!(
                proposed.baseline.is_none(),
                "A new profile cannot reuse another device's baseline."
            );
        }
    }
    save(path, &replacement)
}

pub fn validate(settings: &Settings) -> Result<()> {
    ensure!(
        settings.version == FORMAT_VERSION,
        "Unsupported configuration version."
    );
    for (name, profile) in &settings.profiles {
        ensure!(
            valid_label(name),
            "Profile names must contain lowercase letters, digits, or hyphens."
        );
        validate_profile(profile)?;
    }
    Ok(())
}

pub fn validate_profile(profile: &Profile) -> Result<()> {
    let monitoring = &profile.monitoring;
    ensure!(
        (60..=86400).contains(&monitoring.interval_seconds),
        "Monitoring interval must be between 60 and 86400 seconds."
    );
    ensure!(
        (1..=150).contains(&monitoring.temperature_c)
            && (1..=99).contains(&monitoring.disk_free_percent)
            && (1..=99).contains(&monitoring.memory_free_percent)
            && (1..=365).contains(&monitoring.certificate_days),
        "Monitoring thresholds are outside their supported ranges."
    );
    ensure!(
        !profile.host.is_empty()
            && profile.host.len() <= 253
            && profile
                .host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c)),
        "Invalid SSH hostname or address."
    );
    ensure!(
        !profile.user.is_empty()
            && profile
                .user
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c)),
        "Invalid SSH username."
    );
    ensure!(profile.port != 0, "SSH port must be greater than zero.");
    for route in &profile.tailscale.advertise_routes {
        let net: ipnet::Ipv4Net = route
            .parse()
            .context("Subnet routes must use IPv4 CIDR notation.")?;
        ensure!(
            net.prefix_len() > 0,
            "Use exit-node advertising instead of a default subnet route."
        );
        ensure!(
            net.addr() == net.network(),
            "Subnet routes must use the network address."
        );
    }
    let unique: BTreeSet<_> = profile.tailscale.advertise_routes.iter().collect();
    ensure!(
        unique.len() == profile.tailscale.advertise_routes.len(),
        "Duplicate subnet route."
    );
    if let Some(caddy) = &profile.caddy {
        validate_caddy(caddy)?;
        ensure!(
            !caddy.enabled || profile.tailscale.enabled,
            "Caddy requires Tailscale to be enabled."
        );
    }
    Ok(())
}

pub fn valid_label(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub fn validate_caddy(caddy: &CaddyConfig) -> Result<()> {
    validate_response_body(&caddy.not_found_body)?;
    ensure!(
        caddy.service_domain.len() <= 240
            && caddy.service_domain.split('.').count() >= 2
            && caddy.service_domain.split('.').all(valid_label),
        "Service domain must be a lowercase DNS name with at least two labels."
    );
    let mut names = BTreeSet::new();
    for route in &caddy.routes {
        ensure!(
            route.name.len() + 1 + caddy.service_domain.len() <= 253,
            "Service hostname exceeds the DNS length limit."
        );
        ensure!(
            valid_label(&route.name),
            "Service names must use one lowercase DNS label."
        );
        ensure!(names.insert(&route.name), "Duplicate service name.");
        if let Some(response) = &route.response {
            ensure!(
                route.upstream.is_empty(),
                "Choose a proxy or a static response, not both."
            );
            ensure!(
                (200..=599).contains(&response.status),
                "Static response status must be between 200 and 599."
            );
            ensure!(
                !matches!(response.status, 204 | 205 | 304) || response.body.is_empty(),
                "Status 204, 205, and 304 require an empty response body."
            );
            validate_response_body(&response.body)?;
            continue;
        }
        let url = url::Url::parse(&route.upstream).context("Invalid upstream URL.")?;
        ensure!(
            matches!(url.scheme(), "http" | "https")
                && url.host_str().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none(),
            "Upstream URLs require HTTP or HTTPS, a host, and an optional port. Credentials and paths are not supported."
        );
        ensure!(
            !route
                .upstream
                .chars()
                .any(|c| c.is_whitespace() || "{}\"\\`".contains(c)),
            "Invalid character in upstream URL."
        );
    }
    Ok(())
}

fn validate_response_body(body: &str) -> Result<()> {
    ensure!(
        body.len() <= 4096
            && !body
                .chars()
                .any(|c| matches!(c, '{' | '}' | '`')
                    || (c.is_control() && !matches!(c, '\n' | '\t'))),
        "Response bodies must be at most 4 KiB of text without Caddy placeholders, backticks, or unsupported control characters."
    );
    Ok(())
}

pub fn effective(profile: &Profile) -> Result<(Profile, Vec<String>)> {
    let environment = environment(&[
        "HOMELAB_PI_HOST",
        "HOMELAB_PI_USER",
        "HOMELAB_SSH_KEY_PATH",
        "HOMELAB_SUBNET_ROUTES",
        "HOMELAB_EXIT_NODE",
    ])?;
    effective_with(profile, &environment)
}

fn environment(keys: &[&str]) -> Result<BTreeMap<String, String>> {
    let mut result = BTreeMap::new();
    for key in keys {
        match std::env::var(key) {
            Ok(value) => {
                result.insert((*key).to_owned(), value);
            }
            Err(std::env::VarError::NotPresent) => {}
            Err(std::env::VarError::NotUnicode(_)) => bail!("{key} must contain UTF-8 text."),
        }
    }
    Ok(result)
}

pub fn effective_with(
    profile: &Profile,
    env: &BTreeMap<String, String>,
) -> Result<(Profile, Vec<String>)> {
    let mut result = profile.clone();
    let mut overrides = Vec::new();
    for (key, value) in env {
        let field = match key.as_str() {
            "HOMELAB_PI_HOST" => {
                result.host = value.clone();
                "host"
            }
            "HOMELAB_PI_USER" => {
                result.user = value.clone();
                "user"
            }
            "HOMELAB_SSH_KEY_PATH" => {
                result.identity_file = Some(value.clone());
                "identity_file"
            }
            "HOMELAB_SUBNET_ROUTES" => {
                result.tailscale.advertise_routes = value
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect();
                "tailscale.advertise_routes"
            }
            "HOMELAB_EXIT_NODE" => {
                result.tailscale.advertise_exit_node = match value.as_str() {
                    "true" => true,
                    "false" => false,
                    _ => bail!("HOMELAB_EXIT_NODE must be true or false."),
                };
                "tailscale.advertise_exit_node"
            }
            _ => continue,
        };
        overrides.push(field.to_owned());
    }
    validate_profile(&result)?;
    Ok((result, overrides))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        toml::from_str(include_str!("../../../examples/homelab.toml")).unwrap()
    }

    #[test]
    fn xdg_ignores_relative_and_empty_paths() {
        let env = BTreeMap::from([
            ("XDG_CONFIG_HOME".into(), "relative".into()),
            ("XDG_STATE_HOME".into(), "".into()),
            ("XDG_CACHE_HOME".into(), "/cache".into()),
        ]);
        let paths = Paths::from_environment(Path::new("/home/test"), &env, None).unwrap();
        assert_eq!(
            paths.config,
            Path::new("/home/test/.config/homelab/config.toml")
        );
        assert_eq!(paths.state, Path::new("/home/test/.local/state/homelab"));
        assert_eq!(paths.cache, Path::new("/cache/homelab"));
    }

    #[test]
    fn overrides_do_not_mutate_saved_values() {
        let original = settings().profiles.remove("pi").unwrap();
        let env = BTreeMap::from([("HOMELAB_PI_HOST".into(), "other.local".into())]);
        let (changed, fields) = effective_with(&original, &env).unwrap();
        assert_eq!(changed.host, "other.local");
        assert_eq!(original.host, "raspberrypi.local");
        assert_eq!(fields, vec!["host"]);
    }

    #[test]
    fn rejects_upstream_credentials_paths_and_caddy_injection() {
        for upstream in [
            "http://user:secret@localhost",
            "http://localhost/admin",
            "http://localhost/{env.SECRET}",
        ] {
            let config = CaddyConfig {
                not_found_body: homelab_model::not_found(),
                enabled: true,
                service_domain: "home.example.com".into(),
                routes: vec![homelab_model::ServiceRoute {
                    response: None,
                    name: "media".into(),
                    upstream: upstream.into(),
                }],
            };
            assert!(validate_caddy(&config).is_err(), "{upstream}");
        }
    }

    #[test]
    fn accepts_template_and_rejects_unknown_secret_fields() {
        validate(&settings()).unwrap();
        let text = include_str!("../../../examples/homelab.toml")
            .replace("port = 22", "port = 22\npassword = \"do-not-store\"");
        assert!(toml::from_str::<Settings>(&text).is_err());
    }

    #[test]
    fn editor_rejects_lost_updates_and_preserves_device_baselines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut settings = settings();
        settings.profiles.get_mut("pi").unwrap().baseline = Some("baseline".into());
        save(&path, &settings).unwrap();
        let view = view(&path).unwrap();
        let edit_request = homelab_model::SaveConfiguration {
            revision: view.revision,
            text: view.text.replace("raspberrypi.local", "replacement.local"),
        };
        edit(&path, &edit_request).unwrap();
        assert!(load(&path).unwrap().profiles["pi"].baseline.is_none());
        assert!(edit(&path, &edit_request).is_err());
    }

    #[test]
    fn profile_editor_preserves_neighbors_and_rejects_overwrite_and_stale_review() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let mut settings = settings();
        settings.profiles.get_mut("pi").unwrap().baseline = Some("observed".into());
        save(&path, &settings).unwrap();
        let profile = settings.profiles["pi"].clone();
        let mut request = homelab_model::SaveProfile {
            revision: view(&path).unwrap().revision,
            name: "pi".into(),
            profile: profile.clone(),
            create: true,
        };
        assert!(edit_profile(&path, &request).is_err());
        request.name = "replacement".into();
        assert!(edit_profile(&path, &request).is_err()); // baseline is not portable
        request.profile.baseline = None;
        request.profile.host = "replacement.local".into();
        edit_profile(&path, &request).unwrap();
        assert_eq!(load(&path).unwrap().profiles["pi"], profile);
        request.create = false;
        assert!(edit_profile(&path, &request).is_err()); // stale revision
        request.revision = view(&path).unwrap().revision;
        request.name = "pi".into();
        request.profile = profile;
        request.profile.host = "other.local".into();
        edit_profile(&path, &request).unwrap();
        assert!(load(&path).unwrap().profiles["pi"].baseline.is_none());
        assert_eq!(load(&path).unwrap().profiles.len(), 2);
    }
}
