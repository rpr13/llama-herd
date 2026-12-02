#![allow(
    missing_docs,
    unused_qualifications,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::cargo,
    clippy::restriction
)]

use std::collections::HashMap;
use std::path::PathBuf;

#[cfg(unix)]
#[test]
fn test_broken_config_security() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "host = '127.0.0.1'")?;

    // Remove read permissions
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))?;

    let res = llama_herd::config::load_toml_safe(&path);
    assert!(res.is_err());
    Ok(())
}

#[test]
fn test_invalid_syntax_config_security() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config.toml");
    std::fs::write(&path, "invalid = { syntax = ")?;

    let res = llama_herd::config::load_toml_safe(&path);
    assert!(res.is_err());
    Ok(())
}

#[test]
fn test_port_saturation() -> Result<(), Box<dyn std::error::Error>> {
    let mut listeners = Vec::new();
    for port in 8080..=8090 {
        if let Ok(l) = std::net::TcpListener::bind(("127.0.0.1", port)) {
            listeners.push(l);
        }
    }

    let res = llama_herd::launcher::resolve_port("8080");
    assert!(res.is_err());
    Ok(())
}

#[test]
fn test_resolve_port_auto_defaults_to_9931() -> Result<(), Box<dyn std::error::Error>> {
    let resolved = llama_herd::launcher::resolve_port("auto")?;
    assert!(resolved >= 9931);
    Ok(())
}

#[test]
fn test_parse_ctx_str_validation() {
    use llama_herd::config::parse_ctx_str;

    assert!(parse_ctx_str("64M").is_err());
    assert!(parse_ctx_str("-100").is_err());
    assert!(parse_ctx_str("NaN").is_err());

    assert_eq!(parse_ctx_str("128k").unwrap(), 131072);
    assert_eq!(parse_ctx_str("32K").unwrap(), 32768);
    assert_eq!(parse_ctx_str("8192").unwrap(), 8192);
}

#[test]
fn test_option_injection_prevention() -> Result<(), Box<dyn std::error::Error>> {
    use llama_herd::config::{ModelAssets, UserSettings};
    use llama_herd::launcher::build_launch_parameters;

    let mut config_data = HashMap::new();
    let mut long_map = serde_json::Map::new();
    long_map.insert("port".to_owned(), serde_json::json!("-1"));
    long_map.insert("host".to_owned(), serde_json::json!("--hacked"));
    long_map.insert("custom-arg".to_owned(), serde_json::json!("--evil"));
    long_map.insert("threads".to_owned(), serde_json::json!("-1"));

    config_data.insert(
        "llama-server-long".to_owned(),
        serde_json::Value::Object(long_map),
    );

    let assets = ModelAssets {
        config: config_data,
        jinja_template: None,
    };
    let settings = UserSettings {
        ctx: 2048,
        ngl: "0".to_owned(),
        mmproj: None,
        draft_model: None,
        draft_ngl: "".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    let params = build_launch_parameters(
        &PathBuf::from("llama-server"),
        &PathBuf::from("model.gguf"),
        &assets,
        &settings,
        &HashMap::new(),
        8080,
    );

    let port_idx = params.iter().position(|r| r == "--port").unwrap();
    assert_eq!(params[port_idx + 1], "8080");

    let host_idx = params.iter().position(|r| r == "--host").unwrap();
    assert_eq!(params[host_idx + 1], "127.0.0.1");

    assert!(!params.contains(&"--custom-arg".to_owned()));
    assert!(!params.contains(&"--evil".to_owned()));

    let threads_idx = params.iter().position(|r| r == "-t").unwrap();
    assert_eq!(params[threads_idx + 1], "-1");

    Ok(())
}

#[cfg(unix)]
#[test]
fn test_presets_write_failure() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir()?;
    let models_dir = dir.path().join("models");
    std::fs::create_dir(&models_dir)?;

    let output_path = models_dir.join("models-preset.ini");

    std::fs::set_permissions(&models_dir, std::fs::Permissions::from_mode(0o500))?;

    let res =
        llama_herd::discovery::generate_presets_ini(&models_dir, &output_path, &HashMap::new());

    assert!(res.is_err());

    std::fs::set_permissions(&models_dir, std::fs::Permissions::from_mode(0o700))?;

    Ok(())
}

#[test]
fn test_active_pid_tracking_file() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();

    llama_herd::config::set_llama_herd_dir_override(Some(path));

    // Check that we can add pids
    llama_herd::launcher::add_active_pid(12345);
    llama_herd::launcher::add_active_pid(67890);

    let lh_dir = llama_herd::config::get_llama_herd_dir();
    let pids_file = lh_dir.join("active_pids.txt");

    assert!(pids_file.exists());
    let content = std::fs::read_to_string(&pids_file)?;
    assert!(content.contains("12345"));
    assert!(content.contains("67890"));

    // Check that we can remove a pid
    llama_herd::launcher::remove_active_pid(12345);
    let content_after = std::fs::read_to_string(&pids_file)?;
    assert!(!content_after.contains("12345"));
    assert!(content_after.contains("67890"));

    // Check remove_active_pid when non-existent
    llama_herd::launcher::remove_active_pid(11111);

    // Check kill_existing_servers on non-matching pids list
    // (Should not crash and should clean up the pids file)
    llama_herd::launcher::kill_existing_servers();
    assert!(!pids_file.exists());

    // Restore environment override
    llama_herd::config::set_llama_herd_dir_override(None);

    Ok(())
}

#[test]
fn test_multi_instance_active_pids_preservation() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().to_path_buf();

    llama_herd::config::set_llama_herd_dir_override(Some(path));

    struct ResetDirGuard(Option<std::process::Child>);
    impl Drop for ResetDirGuard {
        fn drop(&mut self) {
            if let Some(mut child) = self.0.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            llama_herd::config::set_llama_herd_dir_override(None);
        }
    }
    let mut guard = ResetDirGuard(None);

    let lh_dir = llama_herd::config::get_llama_herd_dir();
    let pids_file = lh_dir.join("active_pids.txt");

    let dead_owner_pid = 9_999_999;
    let dead_server_pid = 9_999_998;
    let legacy_entry = "77777";
    let dead_owner_entry = format!("{dead_owner_pid}:{dead_server_pid}");

    std::fs::write(&pids_file, format!("{legacy_entry}\n{dead_owner_entry}\n"))?;
    llama_herd::launcher::kill_existing_servers();
    assert!(!pids_file.exists());

    use sysinfo::{ProcessesToUpdate, RefreshKind, System};
    let mut alive_owner_opt = None;
    if let Ok(mut sys) = System::new_with_specifics(RefreshKind::nothing()) {
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let my_pid = std::process::id();
        if let Some((other_pid, _)) = sys.processes().iter().find(|(p, proc)| {
            p.as_u32() != my_pid
                && proc
                    .name()
                    .to_string_lossy()
                    .to_lowercase()
                    .contains("llama-herd")
        }) {
            alive_owner_opt = Some(other_pid.as_u32());
        }
    }

    let alive_owner = if let Some(pid) = alive_owner_opt {
        pid
    } else {
        let dummy_exe = dir.path().join(if cfg!(windows) {
            "llama-herd.exe"
        } else {
            "llama-herd"
        });
        #[cfg(windows)]
        let src_bin = "C:\\Windows\\System32\\PING.EXE";
        #[cfg(not(windows))]
        let src_bin = "/bin/sleep";

        std::fs::copy(src_bin, &dummy_exe).expect("copy dummy llama-herd binary");

        #[cfg(windows)]
        let mut child_cmd = std::process::Command::new(&dummy_exe);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            child_cmd.args(["127.0.0.1", "-n", "10"]);
            child_cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }

        #[cfg(not(windows))]
        let mut child_cmd = std::process::Command::new(&dummy_exe);
        #[cfg(not(windows))]
        child_cmd.arg("10");

        let child = child_cmd.spawn().expect("spawn dummy llama-herd child");
        let id = child.id();
        guard.0 = Some(child);
        id
    };

    // Wait briefly for process to be recognized by OS process table
    for _ in 0..20 {
        if llama_herd::launcher::is_expected_process_alive(alive_owner, &["llama-herd"]) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }

    std::fs::write(&pids_file, format!("{alive_owner}:88888\n"))?;
    llama_herd::launcher::kill_existing_servers();
    assert!(pids_file.exists());
    let content = std::fs::read_to_string(&pids_file)?;
    assert!(content.contains(&format!("{alive_owner}:88888")));

    Ok(())
}

#[test]
fn test_port_fallback_robust() -> Result<(), Box<dyn std::error::Error>> {
    // Bind to port 0 to let OS assign a free port
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0))?;
    let local_addr = listener.local_addr()?;
    let occupied_port = local_addr.port();

    // Resolve port passing the occupied port as starting point.
    // It should find occupied_port + 1 (or another free port in range)
    let resolved = llama_herd::launcher::resolve_port(&occupied_port.to_string())?;
    assert!(resolved > occupied_port);
    assert!(resolved <= occupied_port + 10);

    Ok(())
}
