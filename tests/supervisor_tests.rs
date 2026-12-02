#![allow(
    missing_docs,
    unused_qualifications,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::cargo,
    clippy::restriction
)]

use llama_herd::tui::logs::{LogStream, SupervisorConfig};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn test_supervisor_config_parameter_immutability() {
    let original_params = vec![
        "llama-server".to_owned(),
        "-m".to_owned(),
        "/models/llama-3.gguf".to_owned(),
        "--host".to_owned(),
        "127.0.0.1".to_owned(),
        "--port".to_owned(),
        "8085".to_owned(),
        "-ngl".to_owned(),
        "99".to_owned(),
        "--ctx-size".to_owned(),
        "4096".to_owned(),
    ];
    let cwd = PathBuf::from("/test/cwd");
    let model_name = Some("llama-3".to_owned());

    let config = SupervisorConfig::new(original_params.clone(), cwd.clone(), model_name.clone());

    // CRITICAL: Ensure exact parameter immutability - no flags or context sizes mutated!
    assert_eq!(config.params, original_params);
    assert_eq!(config.cwd, cwd);
    assert_eq!(config.model_name, model_name);
    assert_eq!(config.host, "127.0.0.1");
    assert_eq!(config.port, 8085);
}

#[test]
fn test_auto_recovery_on_unexpected_termination() {
    let params = if cfg!(target_os = "windows") {
        vec![
            "ping".to_owned(),
            "127.0.0.1".to_owned(),
            "-n".to_owned(),
            "30".to_owned(),
        ]
    } else {
        vec!["sleep".to_owned(), "30".to_owned()]
    };

    let config = SupervisorConfig::new(params.clone(), PathBuf::from("."), None);
    let mut server = LogStream::spawn_supervised(config, None).expect("Failed to spawn process");

    let pid1 = server.child.lock().unwrap().id();
    assert!(*server.is_running.lock().unwrap());
    assert!(!*server.manual_stop.lock().unwrap());

    // Simulate process crash by directly terminating child process WITHOUT setting manual_stop
    let _ = server.child.lock().unwrap().kill();

    // Give monitor_status thread time to detect crash, update status, and re-spawn
    // (Windows localhost TCP connect refused on closed port can take ~2s per health check)
    let deadline = Instant::now() + Duration::from_secs(6);
    let mut crash_logged = false;
    while Instant::now() < deadline {
        crash_logged = {
            let history = server.raw_history.lock().unwrap();
            history
                .iter()
                .any(|line| line.contains("[SUPERVISOR] Process crash detected. Auto-restarting"))
        };
        if crash_logged && server.child.lock().unwrap().id() != pid1 {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
    assert!(
        crash_logged,
        "Supervisor crash detection log should be present in raw_history"
    );

    // Verify child process was re-spawned with a NEW PID
    let pid2 = server.child.lock().unwrap().id();
    assert_ne!(
        pid1, pid2,
        "Auto-recovery should re-spawn process with a new PID"
    );

    // Verify parameters remained strictly identical
    assert_eq!(server.config.params, params);

    // Verify newly re-spawned child process is actively running
    let status = server.child.lock().unwrap().try_wait().unwrap();
    assert!(
        status.is_none(),
        "Re-spawned child process should be currently running"
    );

    // Clean up
    server.kill();
}

#[test]
fn test_manual_kill_prevents_auto_restart() {
    let params = if cfg!(target_os = "windows") {
        vec![
            "ping".to_owned(),
            "127.0.0.1".to_owned(),
            "-n".to_owned(),
            "30".to_owned(),
        ]
    } else {
        vec!["sleep".to_owned(), "30".to_owned()]
    };

    let mut server =
        LogStream::spawn(&params, Path::new("."), None, None).expect("Failed to spawn process");

    let initial_pid = server.child.lock().unwrap().id();

    // Call kill() which sets manual_stop = true
    server.kill();
    assert!(*server.manual_stop.lock().unwrap());

    // Wait for monitoring loop to exit
    thread::sleep(Duration::from_millis(1500));

    // Verify child is terminated and PID did not change (no auto-restart)
    let current_pid = server.child.lock().unwrap().id();
    assert_eq!(
        initial_pid, current_pid,
        "Manual kill should not trigger process re-spawn"
    );

    assert_eq!(server.metrics.lock().unwrap().status, "STOPPED");
}

#[test]
fn test_is_fatal_cli_error_patterns() {
    use llama_herd::tui::logs::is_fatal_cli_error;

    assert!(is_fatal_cli_error(
        "error: invalid argument: --nonexistent-flag"
    ));
    assert!(is_fatal_cli_error(
        "llama-server: error: unknown option '--foo'"
    ));
    assert!(is_fatal_cli_error("failed to open GGUF file 'model.gguf'"));
    assert!(is_fatal_cli_error(
        "error loading model: tensor dimensions mismatch"
    ));

    assert!(!is_fatal_cli_error("llama_model_loader: loaded 33 tensors"));
    assert!(!is_fatal_cli_error("HTTP server running on 127.0.0.1:8080"));
}

#[test]
fn test_supervisor_fatal_error_aborts_auto_restart() {
    // A command that outputs an unrecognized option error and immediately exits
    let params = if cfg!(target_os = "windows") {
        vec![
            "cmd".to_owned(),
            "/C".to_owned(),
            "echo error: invalid argument: --bad-flag && exit 1".to_owned(),
        ]
    } else {
        vec![
            "sh".to_owned(),
            "-c".to_owned(),
            "echo 'error: invalid argument: --bad-flag' && exit 1".to_owned(),
        ]
    };

    let config = SupervisorConfig::new(params, PathBuf::from("."), None);
    let mut server = LogStream::spawn_supervised(config, None).expect("Failed to spawn process");

    // Wait for process to exit and supervisor to detect fatal error
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if !*server.is_running.lock().unwrap() && server.metrics.lock().unwrap().status == "ERROR" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Timed out waiting for supervisor to stop with ERROR status (current: {})",
            server.metrics.lock().unwrap().status
        );
        thread::sleep(Duration::from_millis(50));
    }

    // Verify supervisor did not auto-restart endlessly, but set status to ERROR
    let status = server.metrics.lock().unwrap().status.clone();
    assert_eq!(status, "ERROR");

    // Check that abort message was logged
    let aborted_logged = {
        let history = server.raw_history.lock().unwrap();
        history.iter().any(|l| {
            l.contains("Fatal configuration or model loading error detected. Auto-restart aborted.")
        })
    };
    assert!(aborted_logged, "Expected fatal error abort message in logs");

    server.kill();
}

#[test]
fn test_kill_and_drop_preserve_error_status_when_already_stopped() {
    let params = if cfg!(target_os = "windows") {
        vec![
            "cmd".to_owned(),
            "/C".to_owned(),
            "echo error: invalid argument: --bad-flag && exit 1".to_owned(),
        ]
    } else {
        vec![
            "sh".to_owned(),
            "-c".to_owned(),
            "echo 'error: invalid argument: --bad-flag' && exit 1".to_owned(),
        ]
    };

    let config = SupervisorConfig::new(params, PathBuf::from("."), None);
    let mut server = LogStream::spawn_supervised(config, None).expect("Failed to spawn process");

    let metrics = std::sync::Arc::clone(&server.metrics);
    let is_running = std::sync::Arc::clone(&server.is_running);

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if !*is_running.lock().unwrap() && metrics.lock().unwrap().status == "ERROR" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "Timed out waiting for supervisor to stop with ERROR status"
        );
        thread::sleep(Duration::from_millis(50));
    }

    server.kill();
    assert_eq!(
        metrics.lock().unwrap().status,
        "ERROR",
        "kill() on an already-stopped server must preserve ERROR status"
    );

    drop(server);
    assert_eq!(
        metrics.lock().unwrap().status,
        "ERROR",
        "Drop on an already-stopped server must preserve ERROR status"
    );
}

#[test]
fn test_spawn_supervised_rejects_empty_params_without_panic() {
    let config = SupervisorConfig {
        params: vec![],
        cwd: PathBuf::from("."),
        model_name: Some("empty-test".to_owned()),
        host: "127.0.0.1".to_owned(),
        port: 8080,
        use_tls: false,
        ssl_cert_file: None,
        api_key: None,
    };
    let result = llama_herd::tui::logs::ActiveServer::spawn_supervised(config, None);
    assert!(result.is_err());
    if let Err(err) = result {
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    }
}

#[test]
fn test_crash_loop_window_halts_after_slow_oom_failures() {
    let mut history = VecDeque::new();
    let base = Instant::now();
    let window = Duration::from_secs(120);
    // Crashes spaced 5 seconds apart (>= old 3s reset!) must still trip the 4-crash cap
    assert!(!llama_herd::tui::logs::record_crash_and_check_limit(
        &mut history,
        base,
        window,
        4,
    ));
    assert!(!llama_herd::tui::logs::record_crash_and_check_limit(
        &mut history,
        base + Duration::from_secs(5),
        window,
        4,
    ));
    assert!(!llama_herd::tui::logs::record_crash_and_check_limit(
        &mut history,
        base + Duration::from_secs(10),
        window,
        4,
    ));
    assert!(llama_herd::tui::logs::record_crash_and_check_limit(
        &mut history,
        base + Duration::from_secs(15),
        window,
        4,
    ));
}

#[test]
fn test_fatal_cli_error_detects_ansi_colored_messages() {
    let line = llama_herd::tui::logs::parse_ansi_line(
        "\x1b[31merror: invalid argument: --unknown-flag\x1b[0m",
    );
    assert!(llama_herd::tui::logs::logs_contain_fatal_cli_error(&[line]));
    assert!(llama_herd::tui::logs::is_fatal_cli_error(
        "\x1b[31merror:\x1b[0m invalid argument: --unknown-flag"
    ));
}

#[test]
fn test_active_server_drop_stops_monitor_and_prevents_respawn() {
    let fake_exe = std::env::current_exe().expect("test exe");
    // Using a quick-exiting invalid command or `--help` arg guarantees exit;
    // dropping ActiveServer immediately must mark manual_stop and exit monitor cleanly.
    let config = SupervisorConfig {
        params: vec![
            fake_exe.to_string_lossy().into_owned(),
            "--invalid-nonexistent-flag-for-drop-test".to_owned(),
        ],
        cwd: PathBuf::from("."),
        model_name: None,
        host: "127.0.0.1".to_owned(),
        port: 0,
        use_tls: false,
        ssl_cert_file: None,
        api_key: None,
    };
    let server =
        llama_herd::tui::logs::ActiveServer::spawn_supervised(config, None).expect("spawn process");
    let running_flag = std::sync::Arc::clone(&server.is_running);
    let manual_flag = std::sync::Arc::clone(&server.manual_stop);
    drop(server);
    assert!(*manual_flag.lock().unwrap());
    assert!(!*running_flag.lock().unwrap());
}

#[test]
fn test_supervisor_config_from_launch_captures_tls_and_api_key() {
    let mut global_config = std::collections::HashMap::new();
    global_config.insert(
        "llama-server-long".to_owned(),
        serde_json::json!({
            "host": "0.0.0.0",
            "port": 9443,
            "ssl-cert-file": "/etc/certs/server.crt",
            "ssl-key-file": "/etc/certs/server.key",
            "api-key": "super-secret"
        }),
    );

    let config = SupervisorConfig::from_launch(
        vec!["llama-server".to_owned()],
        PathBuf::from("."),
        Some("my-model".to_owned()),
        &global_config,
    );

    assert_eq!(config.host, "0.0.0.0");
    assert_eq!(config.port, 9443);
    assert!(config.use_tls);
    assert_eq!(
        config.ssl_cert_file,
        Some(PathBuf::from("/etc/certs/server.crt"))
    );
    assert_eq!(config.api_key.as_deref(), Some("super-secret"));

    let default_cfg = SupervisorConfig::default();
    assert!(!default_cfg.use_tls);
    assert!(default_cfg.ssl_cert_file.is_none());
    assert!(default_cfg.api_key.is_none());
}

#[test]
fn test_app_state_launch_managed_server_and_stop_active_server() {
    let mut state = llama_herd::tui::app::AppState::new(
        vec![("preset-a".to_owned(), PathBuf::from("a.gguf"))],
        PathBuf::from("."),
        PathBuf::from("."),
        std::collections::HashMap::new(),
        PathBuf::from("."),
        llama_herd::tui::theme::Theme::default(),
    );
    let (tx, _rx) = std::sync::mpsc::channel();
    let params = if cfg!(target_os = "windows") {
        vec![
            "ping".to_owned(),
            "127.0.0.1".to_owned(),
            "-n".to_owned(),
            "10".to_owned(),
        ]
    } else {
        vec!["sleep".to_owned(), "10".to_owned()]
    };

    state
        .launch_managed_server(params.clone(), Some("preset-a".to_owned()), false, &tx)
        .expect("single launch succeeds");
    assert!(state.active_server.is_some());
    assert!(!state.is_router_mode);
    assert_eq!(
        state
            .active_server
            .as_ref()
            .and_then(|s| s.config.model_name.clone()),
        Some("preset-a".to_owned())
    );

    // Launching router mode replaces previous server and clears model_name
    state
        .launch_managed_server(params, Some("preset-a".to_owned()), true, &tx)
        .expect("router launch succeeds");
    assert!(state.active_server.is_some());
    assert!(state.is_router_mode);
    assert_eq!(
        state
            .active_server
            .as_ref()
            .and_then(|s| s.config.model_name.clone()),
        None
    );

    state.stop_active_server();
    assert!(state.active_server.is_none());
    assert!(!state.is_router_mode);
    assert_eq!(
        state.router_sync_state,
        llama_herd::tui::app::RouterSyncState::Synced
    );
}

#[test]
fn test_process_log_stream_survives_invalid_utf8_and_strips_osc_escapes() {
    let raw_bytes: Vec<u8> = [
        b"line one \x1b]0;malicious-title\x07after-osc\n".as_slice(),
        b"bad utf8: \xff\xfe\xfd ok\n".as_slice(),
        b"third \x1b[?25l\x1b[38;2;255;128;0morange\x1b[0m\n".as_slice(),
    ]
    .concat();

    let logs = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
    let history = std::sync::Arc::new(std::sync::Mutex::new(std::collections::VecDeque::new()));
    let metrics = std::sync::Arc::new(std::sync::Mutex::new(
        llama_herd::tui::logs::ServerMetrics::default(),
    ));

    llama_herd::tui::logs::consume_log_reader_for_test(
        std::io::Cursor::new(raw_bytes),
        &logs,
        &history,
        &metrics,
    );

    let captured_hist = history.lock().expect("lock");
    assert_eq!(captured_hist.len(), 3, "stream must not abort on bad UTF-8");
    assert!(!captured_hist[0].contains('\x1b'));
    assert!(!captured_hist[0].contains("malicious-title"));
    assert!(captured_hist[0].contains("after-osc"));
    assert!(captured_hist[1].contains("bad utf8:"));
    assert!(!captured_hist[2].contains("[?25l"));

    let captured_logs = logs.lock().expect("lock");
    let orange_span = captured_logs[2]
        .spans
        .iter()
        .find(|s| s.text.contains("orange"))
        .expect("orange span present");
    assert_eq!(
        orange_span.style.fg,
        Some(ratatui::style::Color::Rgb(255, 128, 0))
    );
}

#[test]
fn test_push_log_line_enforces_max_logs_bound() {
    let logs = std::sync::Mutex::new(std::collections::VecDeque::new());
    let history = std::sync::Mutex::new(std::collections::VecDeque::new());
    for i in 0..(llama_herd::tui::logs::MAX_LOGS + 25) {
        llama_herd::tui::logs::push_log_line(&history, &logs, format!("line {i}"));
    }
    assert_eq!(
        logs.lock().expect("logs").len(),
        llama_herd::tui::logs::MAX_LOGS
    );
    assert_eq!(
        history.lock().expect("hist").len(),
        llama_herd::tui::logs::MAX_LOGS
    );
    assert_eq!(
        history.lock().expect("hist").front().map(String::as_str),
        Some("line 25")
    );
}

#[test]
fn test_strip_ansi_sequences_neutralizes_osc_dcs_apc_c0_and_preserves_utf8() {
    use llama_herd::tui::logs::strip_ansi_sequences;

    // OSC terminated by BEL and ST (ESC \)
    assert_eq!(
        strip_ansi_sequences("a\x1b]0;title\x07b\x1b]8;;https://evil\x1b\\c"),
        "abc"
    );
    // DCS, SOS, PM, APC terminated by ESC \
    assert_eq!(
        strip_ansi_sequences("1\x1bPdcs\x1b\\2\x1bXsos\x1b\\3\x1b^pm\x1b\\4\x1b_apc\x1b\\5"),
        "12345"
    );
    // 2-byte ESC, 3-byte charset ESC, C0 control chars, tab -> 4 spaces, UTF-8 preserved
    assert_eq!(
        strip_ansi_sequences("héllo\x1bM\x1b(B\tworld\x00\x08\x7f!"),
        "héllo    world!"
    );
    // ESC immediately followed by multi-byte UTF-8 must not panic on char boundaries
    assert_eq!(strip_ansi_sequences("ok\x1bédone"), "okédone");
}

#[test]
fn test_parse_ansi_line_truecolor_and_non_sgr_csi_preservation() {
    use llama_herd::tui::logs::parse_ansi_line;
    use ratatui::style::Color;

    let parsed = parse_ansi_line(
        "pre\x1b[2J\x1b[38;2;12;34;56m\x1b[48;2;200;210;220mfgbg\x1b[0m\x1b]0;hide\x07post",
    );
    let combined: String = parsed.spans.iter().map(|s| s.text.as_str()).collect();
    assert_eq!(combined, "prefgbgpost");

    let styled = parsed
        .spans
        .iter()
        .find(|s| s.text == "fgbg")
        .expect("styled span");
    assert_eq!(styled.style.fg, Some(Color::Rgb(12, 34, 56)));
    assert_eq!(styled.style.bg, Some(Color::Rgb(200, 210, 220)));
}

#[test]
fn test_consume_log_reader_caps_overlong_lines_and_handles_crlf() {
    let mut raw = vec![b'A'; 70_000];
    raw.extend_from_slice(b"\r\nsecond line\r\n");

    let logs = std::sync::Mutex::new(std::collections::VecDeque::new());
    let history = std::sync::Mutex::new(std::collections::VecDeque::new());
    let metrics = std::sync::Mutex::new(llama_herd::tui::logs::ServerMetrics::default());

    llama_herd::tui::logs::consume_log_reader_for_test(
        std::io::Cursor::new(raw),
        &logs,
        &history,
        &metrics,
    );

    let hist = history.lock().expect("lock");
    assert_eq!(hist.len(), 2);
    assert!(hist[0].len() <= 65_536);
    assert_eq!(hist[1], "second line");
}

#[test]
fn test_run_command_with_timeout_kills_slow_process_and_allows_fast_process() {
    use llama_herd::tui::logs::run_command_with_timeout;

    let mut fast_cmd = if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "echo hello-timeout-test"]);
        c
    } else {
        let mut c = std::process::Command::new("echo");
        c.arg("hello-timeout-test");
        c
    };
    let out = run_command_with_timeout(&mut fast_cmd, Duration::from_secs(5))
        .expect("fast command should succeed");
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("hello-timeout-test"));

    let mut slow_cmd = if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("ping");
        c.args(["127.0.0.1", "-n", "10"]);
        c
    } else {
        let mut c = std::process::Command::new("sleep");
        c.arg("10");
        c
    };
    let err = run_command_with_timeout(&mut slow_cmd, Duration::from_millis(150))
        .expect_err("slow command must time out");
    assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
}

#[test]
fn test_parse_sysfs_drm_vram_skips_zero_total_devices() {
    let dir = tempfile::tempdir().expect("tempdir");
    let card0 = dir.path().join("card0").join("device");
    std::fs::create_dir_all(&card0).expect("mkdir card0");
    std::fs::write(card0.join("mem_info_vram_used"), "1048576").expect("write used");
    std::fs::write(card0.join("mem_info_vram_total"), "0").expect("write total");

    assert_eq!(
        llama_herd::tui::logs::parse_sysfs_drm_vram(dir.path()),
        None
    );

    let card1 = dir.path().join("card1").join("device");
    std::fs::create_dir_all(&card1).expect("mkdir card1");
    std::fs::write(
        card1.join("mem_info_vram_used"),
        (512_u64 * 1024 * 1024).to_string(),
    )
    .expect("write used");
    std::fs::write(
        card1.join("mem_info_vram_total"),
        (2048_u64 * 1024 * 1024).to_string(),
    )
    .expect("write total");

    assert_eq!(
        llama_herd::tui::logs::parse_sysfs_drm_vram(dir.path()),
        Some((512, 2048))
    );
}

#[test]
fn test_terminal_guard_drop_noop_when_inactive() {
    let guard = llama_herd::tui::TerminalGuard::new(false, false);
    drop(guard);
}
