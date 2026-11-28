use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub version: u32,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: FORMAT_VERSION,
            profiles: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub host: String,
    pub user: String,
    #[serde(default = "ssh_port")]
    pub port: u16,
    pub identity_file: Option<String>,
    pub known_hosts_file: Option<String>,
    #[serde(default)]
    pub tailscale: TailscaleConfig,
    pub caddy: Option<CaddyConfig>,
    /// Hash of managed state from the last adoption or successful operation.
    pub baseline: Option<String>,
}

fn ssh_port() -> u16 {
    22
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TailscaleConfig {
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub advertise_routes: Vec<String>,
    #[serde(default)]
    pub advertise_exit_node: bool,
}

fn yes() -> bool {
    true
}

impl Default for TailscaleConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            advertise_routes: vec![],
            advertise_exit_node: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaddyConfig {
    #[serde(default)]
    pub enabled: bool,
    pub service_domain: String,
    #[serde(default)]
    pub routes: Vec<ServiceRoute>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceRoute {
    pub name: String,
    pub upstream: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub version: u32,
    pub tailscale: TailscaleConfig,
    pub caddy: Option<CaddyConfig>,
}

impl From<&Profile> for Recipe {
    fn from(profile: &Profile) -> Self {
        Self {
            version: FORMAT_VERSION,
            tailscale: profile.tailscale.clone(),
            caddy: profile.caddy.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Inspection {
    pub observed_at: u64,
    pub hostname: String,
    pub model: Option<String>,
    pub architecture: String,
    pub os_id: Option<String>,
    pub os_version: Option<String>,
    pub pi_os: bool,
    pub compatible: bool,
    pub incompatible: Vec<String>,
    pub uptime_seconds: Option<f64>,
    pub load: Option<[f64; 3]>,
    pub memory: Option<Memory>,
    pub disk: Option<Disk>,
    pub temperature_c: Option<f64>,
    pub throttled: Option<u32>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Memory {
    pub total_bytes: u64,
    pub available_bytes: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Disk {
    pub total_bytes: u64,
    pub available_bytes: u64,
}
