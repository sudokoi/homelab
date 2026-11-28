use std::process::{Command, Output};

fn cli(args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_homelab"));
    for variable in [
        "HOMELAB_PI_HOST",
        "HOMELAB_PI_USER",
        "HOMELAB_SSH_KEY_PATH",
        "HOMELAB_SUBNET_ROUTES",
        "HOMELAB_EXIT_NODE",
    ] {
        command.env_remove(variable);
    }
    command.args(args).output().unwrap()
}

#[test]
fn export_import_preserves_settings_and_protects_existing_files() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("source.toml");
    let recipe = dir.path().join("recipe.toml");
    let target = dir.path().join("target.toml");
    std::fs::write(&source, include_str!("../../../examples/homelab.toml")).unwrap();
    let source = source.to_str().unwrap();
    let recipe = recipe.to_str().unwrap();
    let target = target.to_str().unwrap();
    assert!(cli(&["--config", source, "check"]).status.success());
    assert!(
        cli(&["--config", source, "export", "pi", recipe])
            .status
            .success()
    );
    let original = std::fs::read_to_string(recipe).unwrap();
    assert!(
        !cli(&["--config", source, "export", "pi", recipe])
            .status
            .success()
    );
    assert_eq!(std::fs::read_to_string(recipe).unwrap(), original);
    let args = [
        "--config",
        target,
        "import",
        recipe,
        "replacement",
        "--host",
        "new.local",
        "--user",
        "pi",
        "--yes",
    ];
    let imported = cli(&args);
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );
    let original = std::fs::read_to_string(target).unwrap();
    let settings: homelab_model::Settings = toml::from_str(&original).unwrap();
    assert_eq!(settings.profiles["replacement"].host, "new.local");
    assert!(!cli(&args).status.success());
    assert_eq!(std::fs::read_to_string(target).unwrap(), original);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for path in [target, recipe] {
            assert_eq!(
                std::fs::metadata(path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }
}

#[test]
fn configuration_errors_do_not_echo_credentials() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "version = 1\npassword = \"secret-marker\"\n").unwrap();
    let output = cli(&["--config", path.to_str().unwrap(), "check"]);
    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("secret-marker"));
}
