mod access;
mod web;

use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use homelab_core::{
    config::{self, Paths},
    controller::Controller,
    recipe,
};
use homelab_model::{AdoptionSelection, Inspection, Profile};

#[derive(Parser)]
#[command(version, about = "Manage a Raspberry Pi from your own computer.")]
struct Cli {
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Open the authenticated local browser dashboard.
    Serve {
        #[arg(long, default_value_t = 0)]
        port: u16,
        #[arg(long)]
        no_open: bool,
    },
    /// Save compatible observed settings into the local profile.
    Adopt {
        profile: String,
        #[arg(long)]
        tailscale: bool,
        #[arg(long)]
        caddy: bool,
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        non_interactive: bool,
        #[arg(long, conflicts_with = "non_interactive")]
        password: bool,
    },
    /// Check saved configuration and environment overrides without connecting.
    Check,
    /// Inspect Pi compatibility and current hardware health through SSH.
    Status {
        profile: String,
        /// Print a machine-readable observation.
        #[arg(long)]
        json: bool,
        /// Fail instead of prompting for host trust or credentials.
        #[arg(long)]
        non_interactive: bool,
        /// Prompt for an SSH password instead of trying key authentication.
        #[arg(long, conflicts_with = "non_interactive")]
        password: bool,
    },
    /// Export saved desired settings without credentials or device identity.
    Export { profile: String, output: PathBuf },
    /// Create a profile from a setup recipe after reviewing the settings.
    Import {
        input: PathBuf,
        profile: String,
        #[arg(long)]
        host: String,
        #[arg(long)]
        user: String,
        #[arg(long, default_value_t = 22)]
        port: u16,
        #[arg(long)]
        identity_file: Option<String>,
        /// Confirm the displayed network and service settings without a prompt.
        #[arg(long)]
        yes: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = Paths::discover(cli.config)?;
    let settings = config::load(&paths.config)?;
    match cli.command {
        Command::Serve { port, no_open } => {
            web::serve(
                Controller {
                    config_path: paths.config,
                },
                port,
                no_open,
            )
            .await?;
        }
        Command::Adopt {
            profile,
            tailscale,
            caddy,
            yes,
            non_interactive,
            password,
        } => {
            let controller = Controller {
                config_path: paths.config,
            };
            let (saved, view) = controller.profile(&profile)?;
            let (report, credentials, trust) =
                access::observe(&view.effective, non_interactive, password).await?;
            let snapshot = controller.snapshot(saved, view, report);
            let selection = AdoptionSelection { tailscale, caddy };
            let proposed = controller.proposed(&snapshot, &selection)?;
            println!(
                "Review the profile to save:\n{}",
                toml::to_string_pretty(&proposed)?
            );
            ensure!(
                yes || confirm("Adopt these existing settings? [y/N] ")?,
                "Adoption cancelled."
            );
            controller
                .adopt(&snapshot, &selection, &credentials, trust)
                .await?;
            println!("Observed settings adopted into profile {profile}.");
        }
        Command::Check => {
            ensure!(
                paths.config.exists(),
                "Configuration does not exist. Copy examples/homelab.toml to {}.",
                paths.config.display()
            );
            for (name, profile) in &settings.profiles {
                let (_, fields) = config::effective(profile)?;
                if !fields.is_empty() {
                    println!("{name}: environment overrides {}", fields.join(", "));
                }
            }
            println!(
                "Valid configuration: {} profile(s).",
                settings.profiles.len()
            );
        }
        Command::Status {
            profile,
            json,
            non_interactive,
            password,
        } => {
            let saved = settings
                .profiles
                .get(&profile)
                .context("Unknown profile.")?;
            let (profile, overrides) = config::effective(saved)?;
            if !overrides.is_empty() {
                eprintln!("Environment overrides: {}", overrides.join(", "));
            }
            let report = access::inspect(&profile, non_interactive, password).await?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                print_inspection(&report);
            }
            ensure!(
                report.compatible,
                "This device does not meet the V1 compatibility requirements."
            );
        }
        Command::Export { profile, output } => {
            ensure!(
                !output.exists(),
                "Output already exists. Choose a new recipe path."
            );
            let profile = settings
                .profiles
                .get(&profile)
                .context("Unknown profile.")?;
            recipe::export(profile, &output)?;
            println!(
                "Saved setup exported to {}. Environment overrides are not included.",
                output.display()
            );
        }
        Command::Import {
            input,
            profile,
            host,
            user,
            port,
            identity_file,
            yes,
        } => {
            ensure!(config::valid_label(&profile), "Invalid profile name.");
            ensure!(
                !settings.profiles.contains_key(&profile),
                "Profile already exists. Use a new profile name."
            );
            let connection = Profile {
                host,
                user,
                port,
                identity_file,
                known_hosts_file: None,
                tailscale: Default::default(),
                caddy: None,
                baseline: None,
            };
            let text = std::fs::read_to_string(input).context("Cannot read the setup recipe.")?;
            let imported = recipe::import(&text, &connection)?;
            println!(
                "Review the replacement Pi profile:\n{}",
                toml::to_string_pretty(&imported)?
            );
            println!(
                "Check subnet routes, service domains, upstream addresses, and DNS records for this device."
            );
            if !yes {
                ensure!(confirm("Save this profile? [y/N] ")?, "Import cancelled.");
            }
            config::add_profile(&paths.config, profile, imported)?;
            println!("Profile saved. Inspect the Pi with `homelab status`.");
        }
    }
    Ok(())
}

fn confirm(prompt: &str) -> Result<bool> {
    ensure!(
        io::stdin().is_terminal(),
        "Confirmation needs a terminal. Review the settings and use --yes."
    );
    eprint!("{prompt}");
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().eq_ignore_ascii_case("y") || answer.trim().eq_ignore_ascii_case("yes"))
}

fn print_inspection(report: &Inspection) {
    println!("Host: {}", report.hostname);
    println!(
        "Model: {}",
        report.model.as_deref().unwrap_or("unavailable")
    );
    println!("Architecture: {}", report.architecture);
    println!(
        "OS: {} {}",
        report.os_id.as_deref().unwrap_or("unavailable"),
        report.os_version.as_deref().unwrap_or("")
    );
    println!(
        "Compatible: {}",
        if report.compatible { "yes" } else { "no" }
    );
    println!("Observed at: {} (Unix seconds)", report.observed_at);
    if let Some(uptime) = report.uptime_seconds {
        println!("Uptime: {:.1} hours", uptime / 3600.0);
    }
    if let Some(load) = report.load {
        println!(
            "Load (1/5/15 min): {:.2} / {:.2} / {:.2}",
            load[0], load[1], load[2]
        );
    }
    if let Some(memory) = &report.memory {
        println!(
            "Memory: {} / {} MiB available",
            memory.available_bytes / 1048576,
            memory.total_bytes / 1048576
        );
    }
    if let Some(disk) = &report.disk {
        println!(
            "Root disk: {:.1} / {:.1} GiB available",
            disk.available_bytes as f64 / 1073741824.0,
            disk.total_bytes as f64 / 1073741824.0
        );
    }
    if let Some(temperature) = report.temperature_c {
        println!("Temperature: {temperature:.1} °C");
    }
    if let Some(throttled) = report.throttled {
        println!("Throttling flags: 0x{throttled:x}");
    }
    if let Some(cpu) = report.cpu_percent {
        println!("CPU use: {cpu:.1}%");
    }
    let services = &report.services;
    println!(
        "Tailscale: {}",
        services
            .tailscale
            .backend
            .as_deref()
            .unwrap_or(if services.tailscale.service.installed {
                "unavailable"
            } else {
                "not installed"
            })
    );
    if let Some(desired) = &services.tailscale.desired {
        println!(
            "Advertised subnets: {}",
            desired.advertise_routes.join(", ")
        );
        println!("Advertised exit node: {}", desired.advertise_exit_node);
    }
    println!(
        "Caddy: installed={}, active={:?}, startup={:?}",
        services.caddy.service.installed,
        services.caddy.service.active,
        services.caddy.service.enabled
    );
    println!(
        "Connect: installed={}, signed in={:?}, lingering={:?}",
        services.connect.installed, services.connect.signed_in, services.connect.linger
    );
    for conflict in [&services.tailscale.conflict, &services.caddy.conflict]
        .into_iter()
        .flatten()
    {
        println!("Adoption conflict: {conflict}");
    }
    for message in report.incompatible.iter().chain(&report.warnings) {
        println!("- {message}");
    }
}
