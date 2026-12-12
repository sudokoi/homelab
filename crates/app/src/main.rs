mod access;
mod web;

use std::{
    io::{self, IsTerminal, Write},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use homelab_core::{
    config::{self, Paths},
    controller::Controller,
    history::History,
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
    /// Manage the optional read-only Pi dashboard.
    Monitor {
        #[arg(value_parser = ["status","install","upgrade","uninstall"])]
        action: String,
        profile: String,
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        sudo_password: bool,
    },
    /// Check published controller and service releases without changing installations.
    Updates {
        #[arg(long)]
        previews: bool,
    },
    /// Upgrade Homelab to the latest stable release, or review Pi services with a profile.
    #[command(visible_alias = "update")]
    Upgrade {
        /// Omit to upgrade this controller. Specify a profile for Tailscale or Caddy.
        profile: Option<String>,
        #[arg(long, requires = "profile")]
        tailscale: bool,
        #[arg(long, requires = "profile")]
        caddy: bool,
        #[arg(long, requires = "profile")]
        apply: bool,
        #[arg(long, requires = "apply")]
        yes: bool,
        #[arg(long, requires = "profile")]
        non_interactive: bool,
        #[arg(long, requires = "profile", conflicts_with = "non_interactive")]
        password: bool,
    },
    /// Inspect health and return specific troubleshooting actions.
    Diagnose {
        profile: String,
        #[arg(long)]
        non_interactive: bool,
        #[arg(long, conflicts_with = "non_interactive")]
        password: bool,
    },
    /// Read or clear this target's local health history.
    Health {
        profile: String,
        #[arg(long, default_value_t = 1)]
        days: u16,
        #[arg(long)]
        clear: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Check private listeners, DNS, certificates, and upstream reachability separately.
    Verify {
        profile: String,
        #[arg(long)]
        non_interactive: bool,
        #[arg(long, conflicts_with = "non_interactive")]
        password: bool,
    },
    /// Compare observed settings with the desired profile without changing the Pi.
    Plan {
        profile: String,
        #[arg(long)]
        json: bool,
        /// Acknowledge baseline drift or an interrupted operation for this new plan.
        #[arg(long)]
        reconcile: bool,
        #[arg(long)]
        non_interactive: bool,
        #[arg(long, conflicts_with = "non_interactive")]
        password: bool,
    },
    /// Review, apply, and verify bounded changes to a Pi.
    Apply {
        profile: String,
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        reconcile: bool,
        #[arg(long)]
        non_interactive: bool,
        #[arg(long, conflicts_with = "non_interactive")]
        password: bool,
    },
    /// Show redacted operation history, or explicitly clear it.
    History {
        #[arg(long)]
        clear: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Open the authenticated local browser dashboard.
    Serve {
        /// Use this port (0 for any free port). By default try 8080, then a free port.
        #[arg(long)]
        port: Option<u16>,
        /// Use 127.0.0.1 if your browser cannot resolve homelab.localhost.
        #[arg(long)]
        use_ip: bool,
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
    // Controller upgrades do not depend on a valid profile or SSH access.
    if let Command::Upgrade { profile: None, .. } = &cli.command {
        return homelab_core::self_update::run();
    }
    let paths = Paths::discover(cli.config)?;
    let settings = config::load(&paths.config)?;
    match cli.command {
        Command::Monitor {
            action,
            profile,
            yes,
            sudo_password,
        } => {
            use homelab_core::monitor::{self, Action};
            let action: Action = serde_json::from_value(action.into())?;
            let controller = Controller {
                config_path: paths.config,
            };
            let (saved, view) = controller.profile(&profile)?;
            let (report, mut credentials, trust) =
                access::observe(&view.effective, false, false).await?;
            let snapshot = controller.snapshot(saved, view, report);
            let (plan, _) = monitor::review(&snapshot, action).await?;
            if action != Action::Status {
                println!(
                    "{action:?} Homelab Monitor on {}. Keep existing history and Caddy routes.",
                    plan.host
                );
                if let Some(hash) = &plan.sha256 {
                    println!(
                        "Create or reuse the non-login homelab-metrics system account for read-only service checks."
                    );
                    println!(
                        "Enable the boot service at 127.0.0.1:9100. Keep up to 30 days of history. SHA256: {hash}"
                    );
                }
                ensure!(
                    yes || confirm("Apply this monitor change? [y/N] ")?,
                    "Cancelled."
                );
                if sudo_password {
                    credentials.sudo_password =
                        Some(rpassword::prompt_password("Sudo password: ")?.into());
                }
            }
            println!(
                "{}",
                controller
                    .monitor(&snapshot, action, &plan.revision, &credentials, trust)
                    .await?
            );
        }
        Command::Updates { previews } => {
            let catalog = homelab_core::updates::check(previews).await?;
            println!("{}", serde_json::to_string_pretty(&catalog)?);
        }
        Command::Upgrade {
            profile,
            tailscale,
            caddy,
            apply,
            yes,
            non_interactive,
            password,
        } => {
            let profile = profile.context("Specify a Pi profile for service upgrades.")?;
            ensure!(tailscale || caddy, "Select --tailscale, --caddy, or both.");
            let catalog = homelab_core::updates::check(false).await?;
            let controller = Controller {
                config_path: paths.config,
            };
            let (saved, view) = controller.profile(&profile)?;
            let (report, mut credentials, trust) =
                access::observe(&view.effective, non_interactive, password).await?;
            let plan = controller.upgrade_plan(
                &controller.snapshot(saved, view, report),
                &catalog,
                tailscale,
                caddy,
            )?;
            if plan.view.steps.is_empty() && plan.view.blockers.is_empty() {
                println!("No service upgrades needed for {profile}.");
                for message in &plan.view.guidance {
                    println!("- {message}");
                }
                return Ok(());
            }
            print_plan(&plan.view, false)?;
            ensure!(
                plan.view.blockers.is_empty(),
                "Resolve the plan blockers before upgrading."
            );
            if apply {
                ensure!(
                    yes || confirm("Apply these exact service upgrades? [y/N] ")?,
                    "Upgrade cancelled."
                );
                let stop = Arc::new(AtomicBool::new(false));
                let signal_stop = stop.clone();
                let signal = tokio::spawn(async move {
                    let _ = tokio::signal::ctrl_c().await;
                    signal_stop.store(true, Ordering::Relaxed);
                });
                let history = History::new(paths.state);
                let mut result = controller
                    .apply(&plan, &history, &credentials, trust.clone(), stop.clone())
                    .await;
                if result.as_ref().err().is_some_and(|error| {
                    matches!(
                        error.downcast_ref::<homelab_core::ssh::AccessError>(),
                        Some(homelab_core::ssh::AccessError::SudoPassword)
                    )
                }) && !non_interactive
                    && io::stdin().is_terminal()
                {
                    credentials.sudo_password =
                        Some(rpassword::prompt_password("Sudo password: ")?.into());
                    result = controller
                        .apply(&plan, &history, &credentials, trust, stop)
                        .await;
                }
                signal.abort();
                let record = result?;
                println!("{}", serde_json::to_string_pretty(&record)?);
                ensure!(
                    record.status == homelab_model::Progress::Completed,
                    "Upgrade did not complete. Inspect actual state."
                );
            }
        }
        Command::Health {
            profile,
            days,
            clear,
            yes,
        } => {
            let (_, view) = Controller {
                config_path: paths.config,
            }
            .profile(&profile)?;
            let store = homelab_core::health::HealthStore::new(paths.state);
            if clear {
                ensure!(
                    yes || confirm("Clear this target's local health history? [y/N] ")?,
                    "Cancelled."
                );
                store.clear(&view.effective)?;
            } else {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&store.list(&view.effective, days)?)?
                );
            }
        }
        Command::Diagnose {
            profile,
            non_interactive,
            password,
        } => {
            let (_, view) = Controller {
                config_path: paths.config,
            }
            .profile(&profile)?;
            let (report, credentials, trust) =
                access::observe(&view.effective, non_interactive, password).await?;
            let sample =
                homelab_core::health::from_report(&view.effective, &report, &credentials, trust)
                    .await?;
            homelab_core::health::HealthStore::new(paths.state).record(&view.effective, &sample)?;
            println!("{}", serde_json::to_string_pretty(&sample)?);
        }
        Command::Verify {
            profile,
            non_interactive,
            password,
        } => {
            let controller = Controller {
                config_path: paths.config,
            };
            let (_, view) = controller.profile(&profile)?;
            let (_, credentials, trust) =
                access::observe(&view.effective, non_interactive, password).await?;
            let report = homelab_core::verify::verify(&view.effective, &credentials, trust).await?;
            println!("{}", serde_json::to_string_pretty(&report)?);
        }
        Command::History { clear, yes } => {
            let history = History::new(paths.state);
            if clear {
                ensure!(
                    yes || confirm("Clear local operation history? [y/N] ")?,
                    "Cancelled."
                );
                history.clear()?;
            } else {
                if let Ok(guard) = history.lock() {
                    history.recover(&guard)?;
                }
                println!("{}", serde_json::to_string_pretty(&history.list()?)?);
            }
        }
        Command::Plan {
            profile,
            json,
            reconcile,
            non_interactive,
            password,
        } => {
            let controller = Controller {
                config_path: paths.config,
            };
            let (saved, view) = controller.profile(&profile)?;
            let report = access::inspect(&view.effective, non_interactive, password).await?;
            let plan = controller.plan(&controller.snapshot(saved, view, report), reconcile)?;
            print_plan(&plan.view, json)?;
            ensure!(
                plan.view.blockers.is_empty(),
                "Resolve the plan blockers before applying."
            );
        }
        Command::Apply {
            profile,
            yes,
            reconcile,
            non_interactive,
            password,
        } => {
            let controller = Controller {
                config_path: paths.config,
            };
            let (saved, view) = controller.profile(&profile)?;
            let (report, mut credentials, trust) =
                access::observe(&view.effective, non_interactive, password).await?;
            let plan = controller.plan(&controller.snapshot(saved, view, report), reconcile)?;
            print_plan(&plan.view, false)?;
            ensure!(
                plan.view.blockers.is_empty(),
                "Resolve the plan blockers before applying."
            );
            ensure!(
                yes || confirm("Apply these changes to the Pi? [y/N] ")?,
                "Apply cancelled."
            );
            if plan
                .view
                .steps
                .iter()
                .any(|step| step.kind == homelab_model::StepKind::StoreCertificateCredential)
            {
                credentials.certificate_token =
                    std::env::var("HOMELAB_CF_API_TOKEN").ok().map(Into::into);
                if credentials.certificate_token.is_none()
                    && !non_interactive
                    && io::stdin().is_terminal()
                {
                    credentials.certificate_token =
                        Some(rpassword::prompt_password("Cloudflare API token: ")?.into());
                }
            }
            let stop = Arc::new(AtomicBool::new(false));
            let stop_signal = stop.clone();
            let signal = tokio::spawn(async move {
                let _ = tokio::signal::ctrl_c().await;
                stop_signal.store(true, Ordering::Relaxed);
                eprintln!("Stop requested. Waiting for the current bounded step to finish.");
            });
            let history = History::new(paths.state);
            let mut result = controller
                .apply(&plan, &history, &credentials, trust.clone(), stop.clone())
                .await;
            if result.as_ref().err().is_some_and(|error| {
                matches!(
                    error.downcast_ref::<homelab_core::ssh::AccessError>(),
                    Some(homelab_core::ssh::AccessError::SudoPassword)
                )
            }) && !non_interactive
                && io::stdin().is_terminal()
            {
                credentials.sudo_password =
                    Some(rpassword::prompt_password("Sudo password: ")?.into());
                result = controller
                    .apply(&plan, &history, &credentials, trust, stop)
                    .await;
            }
            signal.abort();
            let record = result?;
            println!("{}", serde_json::to_string_pretty(&record)?);
            ensure!(
                record.status == homelab_model::Progress::Completed,
                "Operation needs attention. Run status and review a new plan."
            );
        }
        Command::Serve {
            port,
            use_ip,
            no_open,
        } => {
            web::serve(
                Controller {
                    config_path: paths.config,
                },
                History::new(paths.state.clone()),
                homelab_core::health::HealthStore::new(paths.state),
                port,
                use_ip,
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
            homelab_core::health::HealthStore::new(paths.state).record(
                &profile,
                &homelab_core::health::sample(&profile, &report, None),
            )?;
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
                monitoring: Default::default(),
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

fn print_plan(plan: &homelab_model::ChangePlan, json: bool) -> Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(plan)?);
        return Ok(());
    }
    println!("Change plan for {}", plan.profile);
    if plan.steps.is_empty() && plan.blockers.is_empty() {
        println!("No remote changes required.");
    }
    for (index, step) in plan.steps.iter().enumerate() {
        println!("{}. {}", index + 1, step.description);
    }
    for blocker in &plan.blockers {
        println!("BLOCKED: {blocker}");
    }
    for guidance in &plan.guidance {
        println!("- {guidance}");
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
