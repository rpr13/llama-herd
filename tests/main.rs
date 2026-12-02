#![allow(
    missing_docs,
    unused_qualifications,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::cargo,
    clippy::restriction
)]

use llama_herd::config;
use std::path::PathBuf;
use std::sync::Mutex;
use tempfile::tempdir;

static ENV_MUTEX: Mutex<()> = Mutex::new(());

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn test_get_home_dir() -> TestResult {
    let _guard = ENV_MUTEX.lock().unwrap();

    config::set_home_dir_override(Some(PathBuf::from("/dummy/home")));
    assert_eq!(config::get_home_dir(), Some(PathBuf::from("/dummy/home")));

    config::set_home_dir_override(Some(PathBuf::from("/dummy/userprofile")));
    assert_eq!(
        config::get_home_dir(),
        Some(PathBuf::from("/dummy/userprofile"))
    );

    config::set_home_dir_override(None);
    Ok(())
}

#[test]
fn test_parse_args_logic() {
    use config::parse_args;

    // Help
    assert_eq!(parse_args(&["bin".into(), "-h".into()]), (true, false));
    assert_eq!(parse_args(&["bin".into(), "--help".into()]), (true, false));

    // INI
    assert_eq!(parse_args(&["bin".into(), "--ini".into()]), (false, true));

    // Default
    assert_eq!(parse_args(&["bin".into()]), (false, false));

    // Combined
    assert_eq!(
        parse_args(&["bin".into(), "-h".into(), "--ini".into()]),
        (true, true)
    );
}

#[test]
fn test_parse_cli_args_router() {
    let args = config::parse_cli_args(&["bin".into(), "--router".into()]);
    assert!(!args.show_help);
    assert!(!args.generate_ini);
    assert!(args.start_router);

    let default_args = config::parse_cli_args(&["bin".into()]);
    assert!(!default_args.show_help);
    assert!(!default_args.generate_ini);
    assert!(!default_args.start_router);

    let combined = config::parse_cli_args(&["bin".into(), "--ini".into(), "--router".into()]);
    assert!(combined.generate_ini);
    assert!(combined.start_router);
}

#[test]
fn test_get_llama_herd_dir() -> TestResult {
    let _guard = ENV_MUTEX.lock().unwrap();

    config::set_llama_herd_dir_override(Some(PathBuf::from("/dummy/appdata/llama-herd")));
    assert_eq!(
        config::get_llama_herd_dir(),
        PathBuf::from("/dummy/appdata/llama-herd")
    );

    config::set_llama_herd_dir_override(Some(PathBuf::from("/dummy/home/.config/llama-herd")));
    assert_eq!(
        config::get_llama_herd_dir(),
        PathBuf::from("/dummy/home/.config/llama-herd")
    );

    config::set_llama_herd_dir_override(None);
    Ok(())
}

#[test]
fn test_resolve_server_executable() -> TestResult {
    use std::collections::HashMap;
    let mut config = HashMap::new();

    // Test from config
    let temp = tempdir()?;
    let dummy_exe = temp.path().join(if cfg!(target_os = "windows") {
        "llama-server.exe"
    } else {
        "llama-server"
    });
    std::fs::File::create(&dummy_exe)?;

    config.insert(
        "llama-server".to_owned(),
        serde_json::Value::String(dummy_exe.to_string_lossy().to_string()),
    );
    assert_eq!(
        config::resolve_server_executable(&config),
        Some(dummy_exe.clone())
    );

    // Test from PATH (if possible, but hard to mock reliably without affecting other tests)
    Ok(())
}

#[test]
fn test_resolve_models_dir() -> TestResult {
    use std::collections::HashMap;
    let mut config = HashMap::new();

    let temp = tempdir()?;
    let models_path = temp.path().join("models");
    std::fs::create_dir(&models_path)?;

    // Test from config
    config.insert(
        "models-dir".to_owned(),
        serde_json::Value::String(models_path.to_string_lossy().to_string()),
    );
    assert_eq!(
        config::resolve_models_dir(&config),
        Some(models_path.clone())
    );

    Ok(())
}

#[test]
fn test_help_examples_contain_only_kebab_case_keys() {
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_llama-herd"))
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    for snake in ["flash_attn", "cache_type_k", "batch_size", "api_key"] {
        assert!(
            !stdout.contains(snake),
            "--help must not suggest snake_case key '{snake}'"
        );
    }
    assert!(stdout.contains("flash-attn"));
}
