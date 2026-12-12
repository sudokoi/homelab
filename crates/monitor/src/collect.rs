use std::{fs, time::Instant};

use anyhow::Result;
use serde::Serialize;
use sysinfo::{Disks, Networks, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Serialize, Clone, Copy)]
pub struct Capacity {
    total_bytes: u64,
    pub available_bytes: u64,
}

impl Capacity {
    pub fn used(self) -> Option<f64> {
        (self.total_bytes > 0).then(|| {
            100.0 * self.total_bytes.saturating_sub(self.available_bytes) as f64
                / self.total_bytes as f64
        })
    }
}

#[derive(Serialize)]
pub struct Sample {
    pub observed_at: u64,
    hostname: String,
    architecture: String,
    model: Option<String>,
    os: String,
    kernel: String,
    uptime_seconds: Option<u64>,
    load: Option<[f64; 3]>,
    pub cpu_percent: Option<f64>,
    cores: Vec<(f32, u64)>,
    pub temperature_c: Option<f64>,
    throttled: Option<u32>,
    pub memory: Capacity,
    swap: Capacity,
    pub disk: Option<Capacity>,
    pub volumes: Vec<Volume>,
    networks: Vec<(String, u64, u64)>,
    processes: Vec<(String, f32, u64)>,
    services: Vec<(String, String)>,
    pub alerts: Vec<String>,
    pub history_error: bool,
}

#[derive(Serialize)]
pub struct Volume {
    mount: String,
    capacity: Capacity,
    read: u64,
    write: u64,
}

pub struct Collector {
    system: System,
    disks: Disks,
    networks: Networks,
    previous: Instant,
    services: Vec<(String, String)>,
    checked: Option<Instant>,
}

pub const UNITS: [&str; 4] = ["caddy", "tailscaled", "docker", "ssh"];

fn service_state(output: &str) -> &str {
    if output.lines().any(|line| line == "LoadState=not-found") {
        return "not installed";
    }
    output
        .lines()
        .find_map(|line| line.strip_prefix("ActiveState="))
        .filter(|state| !state.is_empty())
        .unwrap_or("unknown")
}

#[test]
fn missing_service_is_not_a_stopped_service() {
    assert_eq!(
        service_state("ActiveState=inactive\nLoadState=not-found\n"),
        "not installed"
    );
    assert_eq!(
        service_state("LoadState=loaded\nActiveState=inactive\n"),
        "inactive"
    );
    assert_eq!(
        service_state("LoadState=loaded\nActiveState=failed\n"),
        "failed"
    );
    assert_eq!(service_state(""), "unknown");
}

fn service_states() -> Vec<(String, String)> {
    UNITS
        .iter()
        .map(|name| {
            let state = std::process::Command::new("timeout")
                .args([
                    "2",
                    "systemctl",
                    "show",
                    "--property=LoadState,ActiveState",
                    name,
                ])
                .output()
                .ok()
                .filter(|v| v.status.success())
                .and_then(|v| String::from_utf8(v.stdout).ok())
                .map(|s| service_state(&s).to_owned())
                .unwrap_or_else(|| "unknown".into());
            (name.to_string(), state)
        })
        .collect()
}

fn read(path: &str) -> Option<String> {
    Some(
        fs::read_to_string(path)
            .ok()?
            .trim_matches(['\0', '\n', ' '])
            .to_owned(),
    )
}

fn refresh(system: &mut System) {
    system.refresh_memory();
    system.refresh_cpu_all();
    system.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .without_tasks(),
    );
}

impl Collector {
    pub fn new() -> Result<Self> {
        let mut system = System::new()?;
        refresh(&mut system);
        Ok(Self {
            system,
            disks: Disks::new_with_refreshed_list()?,
            networks: Networks::new_with_refreshed_list()?,
            previous: Instant::now(),
            services: vec![],
            checked: None,
        })
    }

    pub fn sample(&mut self) -> Sample {
        if self
            .checked
            .is_none_or(|last| last.elapsed().as_secs() >= 30)
        {
            self.services = service_states();
            self.checked = Some(Instant::now());
        }
        let system = &mut self.system;
        refresh(system);
        self.networks.refresh(true);
        self.disks.refresh(true);
        let elapsed = self.previous.elapsed().as_secs_f64().max(0.001);
        self.previous = Instant::now();
        let rate = |bytes: u64| (bytes as f64 / elapsed).round() as u64;
        let networks = self
            .networks
            .iter()
            .filter(|(name, _)| name.as_os_str() != "lo")
            .map(|(name, n)| {
                (
                    name.to_string_lossy().into_owned(),
                    rate(n.received()),
                    rate(n.transmitted()),
                )
            })
            .collect();
        let volumes: Vec<_> = self
            .disks
            .iter()
            .filter(|d| d.total_space() > 0)
            .map(|d| Volume {
                mount: d.mount_point().display().to_string(),
                capacity: Capacity {
                    total_bytes: d.total_space(),
                    available_bytes: d.available_space(),
                },
                read: rate(d.usage().read_bytes),
                write: rate(d.usage().written_bytes),
            })
            .collect();
        let disk = volumes.iter().find(|v| v.mount == "/").map(|v| v.capacity);
        let memory = Capacity {
            total_bytes: system.total_memory(),
            available_bytes: system.available_memory(),
        };
        let temperature_c = read("/sys/class/thermal/thermal_zone0/temp")
            .and_then(|t| t.parse::<i32>().ok())
            .map(|v| v as f64 / 1000.);
        let mut processes: Vec<_> = system
            .processes()
            .values()
            .map(|p| {
                (
                    p.name().to_string_lossy().into_owned(),
                    p.cpu_usage(),
                    p.memory(),
                )
            })
            .collect();
        processes.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.2.cmp(&a.2)));
        processes.truncate(20);
        let mut alerts = Vec::new();
        if temperature_c.is_some_and(|t| t >= 80.) {
            alerts.push("CPU temperature is at least 80 °C".into());
        }
        if memory.used().is_some_and(|v| v >= 95.) {
            alerts.push("Less than 5% memory available".into());
        }
        if disk.and_then(Capacity::used).is_some_and(|v| v >= 90.) {
            alerts.push("Root disk usage is at least 90%".into());
        }
        for (name, state) in &self.services {
            if state == "failed" {
                alerts.push(format!("{name} failed"));
            }
        }
        Sample {
            observed_at: crate::now(),
            hostname: System::host_name().unwrap_or_else(|_| "Pi".into()),
            architecture: System::cpu_arch(),
            model: read("/proc/device-tree/model"),
            os: System::long_os_version().unwrap_or_default(),
            kernel: System::kernel_version().unwrap_or_default(),
            uptime_seconds: System::uptime().ok(),
            load: System::load_average()
                .ok()
                .map(|v| [v.one, v.five, v.fifteen]),
            cpu_percent: (!system.cpus().is_empty()).then(|| system.global_cpu_usage() as f64),
            cores: system
                .cpus()
                .iter()
                .map(|c| (c.usage(), c.frequency()))
                .collect(),
            temperature_c,
            throttled: read("/sys/devices/platform/soc/soc:firmware/get_throttled")
                .and_then(|s| u32::from_str_radix(s.trim_start_matches("0x"), 16).ok()),
            memory,
            swap: Capacity {
                total_bytes: system.total_swap(),
                available_bytes: system.free_swap(),
            },
            disk,
            volumes,
            networks,
            processes,
            services: self.services.clone(),
            alerts,
            history_error: false,
        }
    }
}
