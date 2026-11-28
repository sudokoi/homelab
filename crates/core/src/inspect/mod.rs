use std::{collections::BTreeMap, time::Duration};

use anyhow::{Context, Result, ensure};
use homelab_model::{Disk, Inspection, Memory, Profile};

use crate::ssh::{Credentials, HostTrust, Session};
mod services;

const PROBE: &str = include_str!("probe.sh");

/// Read-only inspection. The probe does not invoke sudo or change remote files.
pub async fn inspect(
    profile: &Profile,
    credentials: &Credentials,
    trust: HostTrust,
) -> Result<Inspection> {
    let mut session = Session::connect(profile, credentials, trust).await?;
    let result = on_session(&mut session).await;
    let _ = session.close().await;
    result
}

pub(crate) async fn on_session(session: &mut Session) -> Result<Inspection> {
    let probe = format!(
        "{PROBE}\n{}\n{}",
        include_str!("preflight.sh"),
        include_str!("services.sh")
    );
    let output = session.execute(&probe, Duration::from_secs(60)).await?;
    ensure!(
        output.exit_code == 0,
        "The remote inspection command failed."
    );
    let text =
        std::str::from_utf8(&output.stdout).context("The inspection response is not UTF-8.")?;
    parse(text)
}

fn value(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key == name).then(|| value.trim_matches('"').trim_matches('\'').to_owned())
    })
}

fn parse(text: &str) -> Result<Inspection> {
    ensure!(
        text.starts_with("HOMELAB_PROBE_V1\n"),
        "Unexpected inspection response."
    );
    let mut sections = BTreeMap::new();
    for section in text.split("\n@@").skip(1) {
        let (name, content) = section
            .split_once('\n')
            .context("Incomplete inspection response.")?;
        ensure!(
            sections.insert(name, content.trim()).is_none(),
            "Duplicate inspection section."
        );
    }
    ensure!(
        sections.contains_key("end"),
        "Incomplete inspection response."
    );
    let get = |name| sections.get(name).copied().unwrap_or("");
    let hostname = get("hostname").to_owned();
    let architecture = get("architecture").to_owned();
    ensure!(
        !hostname.is_empty() && !architecture.is_empty(),
        "Missing host identification."
    );
    let model = (!get("model").is_empty()).then(|| get("model").to_owned());
    let os_id = value(get("os_release"), "ID");
    let os_version = value(get("os_release"), "VERSION_ID");
    let pi_os = get("pi_os").starts_with("Raspberry Pi reference ");
    let lite_image = get("pi_os")
        .lines()
        .any(|line| line.trim_end().ends_with(", stage2"));
    let mut incompatible = Vec::new();
    if !model
        .as_deref()
        .is_some_and(|model| model.starts_with("Raspberry Pi "))
    {
        incompatible.push("The device is not identified as a Raspberry Pi.".into());
    }
    if architecture != "aarch64" {
        incompatible.push("V1 requires the ARM64 architecture (aarch64).".into());
    }
    if os_id.as_deref() != Some("debian")
        || os_version.as_deref() != Some("13")
        || !pi_os
        || !lite_image
    {
        incompatible.push("V1 requires Raspberry Pi OS Lite based on Debian 13, identified by its pi-gen stage2 image record.".into());
    }
    let number = |text: &str| {
        text.parse::<f64>()
            .ok()
            .filter(|value| value.is_finite() && *value >= 0.0)
    };
    let uptime_seconds = get("uptime").split_whitespace().next().and_then(number);
    let load: Option<Vec<_>> = get("load").split_whitespace().take(3).map(number).collect();
    let load = load.and_then(|v| <[f64; 3]>::try_from(v).ok());
    let mem_value = |field| {
        get("memory").lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name != field {
                return None;
            }
            let mut values = value.split_whitespace();
            let kb = values.next()?.parse::<u64>().ok()?;
            (values.next()? == "kB")
                .then(|| kb.checked_mul(1024))
                .flatten()
        })
    };
    let memory = mem_value("MemTotal")
        .zip(mem_value("MemAvailable"))
        .filter(|(total, available)| total >= available)
        .map(|(total_bytes, available_bytes)| Memory {
            total_bytes,
            available_bytes,
        });
    let disk = get("disk").lines().nth(1).and_then(|line| {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        let total_bytes = fields.get(1)?.parse::<u64>().ok()?.checked_mul(1024)?;
        let available_bytes = fields.get(3)?.parse::<u64>().ok()?.checked_mul(1024)?;
        (total_bytes >= available_bytes).then_some(Disk {
            total_bytes,
            available_bytes,
        })
    });
    let temperature_c = number(get("temperature")).map(|value| value / 1000.0);
    let throttled = get("throttled")
        .strip_prefix("throttled=0x")
        .and_then(|value| u32::from_str_radix(value, 16).ok());
    let cpu_sample = |text: &str| -> Option<(u64, u64)> {
        let values: Vec<u64> = text
            .split_whitespace()
            .skip(1)
            .take(8)
            .map(str::parse)
            .collect::<std::result::Result<_, _>>()
            .ok()?;
        if values.len() < 4 {
            return None;
        }
        Some((
            values
                .iter()
                .try_fold(0u64, |sum, value| sum.checked_add(*value))?,
            values[3].checked_add(values.get(4).copied().unwrap_or(0))?,
        ))
    };
    let cpu_percent = cpu_sample(get("cpu_before"))
        .zip(cpu_sample(get("cpu_after")))
        .and_then(|((total_a, idle_a), (total_b, idle_b))| {
            let total = total_b.checked_sub(total_a)?;
            let idle = idle_b.checked_sub(idle_a)?;
            (total > 0 && idle <= total).then(|| (total - idle) as f64 * 100.0 / total as f64)
        });
    let mut warnings = Vec::new();
    for (available, metric) in [
        (uptime_seconds.is_some(), "uptime"),
        (load.is_some(), "load"),
        (memory.is_some(), "memory"),
        (disk.is_some(), "disk"),
        (temperature_c.is_some(), "temperature"),
        (throttled.is_some(), "throttling"),
    ] {
        if !available {
            warnings.push(format!("The {metric} metric is unavailable."));
        }
    }
    Ok(Inspection {
        observed_at: crate::now(),
        hostname,
        model,
        architecture,
        os_id,
        os_version,
        pi_os,
        compatible: incompatible.is_empty(),
        incompatible,
        uptime_seconds,
        load,
        memory,
        disk,
        temperature_c,
        throttled,
        cpu_percent,
        services: services::parse(&sections),
        upgrade_preflight: crate::updates::parse_preflight(&sections),
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(model: &str, architecture: &str, pi_os: &str) -> String {
        let pi_os = if pi_os == "yes" {
            "Raspberry Pi reference 2026-01-01\nGenerated using pi-gen, stage2"
        } else {
            pi_os
        };
        format!(
            "HOMELAB_PROBE_V1\n\n@@hostname\npi\n\n@@architecture\n{architecture}\n\n@@model\n{model}\n\n@@os_release\nID=debian\nVERSION_ID=\"13\"\n\n@@pi_os\n{pi_os}\n\n@@uptime\n123.5 222.0\n\n@@load\n0.1 0.2 0.3 1/50 99\n\n@@memory\nMemTotal: 4096 kB\nMemAvailable: 1024 kB\n\n@@disk\nFilesystem 1024-blocks Used Available Capacity Mounted on\n/dev/root 1000 400 500 40% /\n\n@@temperature\n45000\n\n@@throttled\nthrottled=0x50000\n\n@@end\n"
        )
    }

    #[test]
    fn reads_pi_compatibility_and_health() {
        let result = parse(&probe("Raspberry Pi 4 Model B Rev 1.2", "aarch64", "yes")).unwrap();
        assert!(result.compatible);
        assert_eq!(result.memory.unwrap().available_bytes, 1024 * 1024);
        assert_eq!(result.load, Some([0.1, 0.2, 0.3]));
        assert_eq!(result.temperature_c, Some(45.0));
        assert_eq!(result.throttled, Some(0x50000));
        assert!(result.warnings.is_empty());
    }

    #[test]
    fn rejects_generic_debian_and_unsupported_architectures() {
        for (model, arch, pi_os) in [
            ("Generic host", "aarch64", "no"),
            ("Raspberry Pi 4 Model B", "armv7l", "yes"),
            ("Raspberry Pi 4 Model B", "aarch64", "no"),
        ] {
            assert!(!parse(&probe(model, arch, pi_os)).unwrap().compatible);
        }
    }

    #[test]
    fn reports_missing_metrics_instead_of_zero() {
        let text = probe("Raspberry Pi 4", "aarch64", "yes")
            .replace("45000", "")
            .replace("throttled=0x50000", "");
        let result = parse(&text).unwrap();
        assert_eq!(result.temperature_c, None);
        assert_eq!(result.throttled, None);
        assert_eq!(result.warnings.len(), 2);
        assert!(parse(&text.replace("\n@@end\n", "")).is_err());
    }
}
