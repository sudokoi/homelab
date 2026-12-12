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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(default)]
    pub monitoring: MonitoringConfig,
    /// Hash of managed state from the last adoption or successful operation.
    pub baseline: Option<String>,
}

fn ssh_port() -> u16 {
    22
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MonitoringConfig {
    pub enabled: bool,
    pub interval_seconds: u64,
    pub temperature_c: u16,
    pub disk_free_percent: u8,
    pub memory_free_percent: u8,
    pub certificate_days: u16,
}

impl Default for MonitoringConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_seconds: 300,
            temperature_c: 80,
            disk_free_percent: 10,
            memory_free_percent: 5,
            certificate_days: 14,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Warning,
    Critical,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub severity: Severity,
    pub title: String,
    pub detail: String,
    pub actions: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HealthSample {
    pub observed_at: u64,
    pub connected: bool,
    pub cpu_percent: Option<f64>,
    pub temperature_c: Option<f64>,
    pub memory_free_percent: Option<f64>,
    pub disk_free_percent: Option<f64>,
    pub diagnostics: Vec<Diagnostic>,
    /// Only checked conditions can resolve previous alerts.
    pub evaluated: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HealthAlert {
    pub id: String,
    pub first_seen: u64,
    pub last_seen: u64,
    pub resolved_at: Option<u64>,
    pub diagnostic: Diagnostic,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct HealthHistory {
    pub samples: Vec<HealthSample>,
    pub alerts: Vec<HealthAlert>,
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
    #[serde(default = "not_found")]
    pub not_found_body: String,
}

pub fn not_found() -> String {
    "Not found".into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceRoute {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub upstream: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response: Option<StaticResponse>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaticResponse {
    pub body: String,
    pub status: u16,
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
    pub cpu_percent: Option<f64>,
    pub services: Services,
    #[serde(default)]
    pub upgrade_preflight: UpgradePreflight,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct UpgradePreflight {
    pub apt_free_bytes: Option<u64>,
    pub archive_free_bytes: Option<u64>,
    pub temporary_free_bytes: Option<u64>,
    pub build_free_bytes: Option<u64>,
    pub package_busy: Option<bool>,
    pub tools: Vec<String>,
    pub ssh_server_address: Option<String>,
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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Services {
    #[serde(default)]
    pub monitor: Option<ServiceState>,
    pub tailscale: TailscaleState,
    pub caddy: CaddyState,
    pub connect: ConnectState,
    pub subnets: Vec<String>,
    pub ipv4_forwarding: Option<bool>,
    pub ipv6_forwarding: Option<bool>,
    #[serde(default)]
    pub persistent_forwarding: Option<bool>,
    #[serde(default)]
    pub lan_addresses: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceState {
    pub installed: bool,
    pub active: Option<bool>,
    pub enabled: Option<bool>,
    pub version: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TailscaleState {
    pub service: ServiceState,
    pub backend: Option<String>,
    pub addresses: Vec<String>,
    pub key_expiry: Option<String>,
    pub auth_url: Option<String>,
    pub health: Vec<String>,
    pub approved_routes: Option<Vec<String>>,
    pub desired: Option<TailscaleConfig>,
    /// Preferences independent of transient service state, for reconciliation.
    #[serde(default)]
    pub configured: Option<TailscaleConfig>,
    pub conflict: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CaddyState {
    pub service: ServiceState,
    pub cloudflare_module: bool,
    pub config_hash: Option<String>,
    pub credential_file_present: Option<bool>,
    /// Port inventory, not proof of process ownership.
    pub web_listeners: Vec<String>,
    pub desired: Option<CaddyConfig>,
    pub conflict: Option<String>,
    #[serde(default)]
    pub configured: Option<CaddyConfig>,
    #[serde(default)]
    pub unit_hash: Option<String>,
    #[serde(default)]
    pub custom_dropins: bool,
    #[serde(default)]
    pub incomplete_installation: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConnectState {
    pub installed: bool,
    pub signed_in: Option<bool>,
    pub remote_shell: Option<String>,
    pub screen_sharing: Option<String>,
    pub linger: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProfileView {
    pub name: String,
    pub effective: Profile,
    pub overrides: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdoptionSelection {
    pub tailscale: bool,
    pub caddy: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SnapshotView {
    pub id: String,
    pub profile: ProfileView,
    pub report: Inspection,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ApiError {
    pub message: String,
    pub kind: String,
    pub fingerprint: Option<String>,
}

// Deliberately no Debug: these request types contain transient credentials.
#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccessRequest {
    pub password: Option<String>,
    pub key_passphrase: Option<String>,
    pub approved_fingerprint: Option<String>,
    pub sudo_password: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectRequest {
    pub profile: String,
    pub access: AccessRequest,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdoptRequest {
    pub snapshot: String,
    pub selection: AdoptionSelection,
    pub access: AccessRequest,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    InstallTailscale,
    StartTailscale,
    EnableForwarding,
    ConfigureTailscale,
    AuthenticateTailscale,
    StopTailscale,
    InstallCaddy,
    StoreCertificateCredential,
    ConfigureCaddy,
    StopCaddy,
    UpgradeTailscale { version: String },
    UpgradeCaddy { version: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanStep {
    pub kind: StepKind,
    pub description: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChangePlan {
    pub profile: String,
    pub observed_at: u64,
    pub steps: Vec<PlanStep>,
    pub blockers: Vec<String>,
    pub guidance: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlanView {
    pub id: String,
    pub plan: ChangePlan,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    Pending,
    Running,
    Completed,
    Failed,
    Uncertain,
    Stopped,
    Waiting,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StepRecord {
    pub step: PlanStep,
    pub status: Progress,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OperationRecord {
    pub id: String,
    pub profile: String,
    pub started_at: u64,
    pub updated_at: u64,
    pub status: Progress,
    pub steps: Vec<StepRecord>,
    pub message: String,
    #[serde(default)]
    pub events: Vec<OperationEvent>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OperationEvent {
    pub at: u64,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActiveOperationView {
    pub id: String,
    pub profile: String,
    pub stop_requested: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StopOperation {
    pub id: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanRequest {
    pub snapshot: String,
    #[serde(default)]
    pub reconcile: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AvailableUpdate {
    pub version: String,
    pub url: String,
    pub preview: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateCatalog {
    pub checked_at: u64,
    pub current: String,
    pub homelab: Option<AvailableUpdate>,
    pub tailscale: Option<AvailableUpdate>,
    pub caddy: Option<AvailableUpdate>,
    pub errors: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpgradeRequest {
    pub snapshot: String,
    pub tailscale: bool,
    pub caddy: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApplyRequest {
    pub plan: String,
    pub access: AccessRequest,
    pub certificate_token: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Passed,
    Failed,
    Pending,
    Unavailable,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HealthCheck {
    pub category: String,
    pub target: String,
    pub status: CheckStatus,
    pub detail: String,
    #[serde(default)]
    pub expires_at: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Verification {
    pub observed_at: u64,
    pub checks: Vec<HealthCheck>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConfigurationView {
    pub revision: String,
    pub text: String,
    pub settings: Settings,
    pub overrides: BTreeMap<String, Vec<String>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveConfiguration {
    pub revision: String,
    pub text: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveProfile {
    pub revision: String,
    pub name: String,
    pub profile: Profile,
    pub create: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportSetup {
    pub profile: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct SetupText {
    pub text: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReviewSetup {
    pub text: String,
    pub connection: Profile,
}
