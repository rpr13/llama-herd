#![allow(
    missing_docs,
    unused_qualifications,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::cargo,
    clippy::restriction
)]

use llama_herd::tui::logs::{apply_sgr, parse_ansi_line};
use ratatui::style::{Color, Modifier, Style};

#[test]
fn test_apply_sgr_bold() {
    let style = apply_sgr("1", Style::default());
    assert_eq!(style, Style::default().add_modifier(Modifier::BOLD));
}

#[test]
fn test_apply_sgr_fg() {
    let style = apply_sgr("31", Style::default());
    assert_eq!(style, Style::default().fg(Color::Red));
}

#[test]
fn test_apply_sgr_bg() {
    let style = apply_sgr("44", Style::default());
    assert_eq!(style, Style::default().bg(Color::Blue));
}

#[test]
fn test_apply_sgr_mixed() {
    let style = apply_sgr("1;32", Style::default());
    assert_eq!(
        style,
        Style::default()
            .add_modifier(Modifier::BOLD)
            .fg(Color::Green)
    );
}

#[test]
fn test_apply_sgr_256_color() {
    let style_fg = apply_sgr("38;5;123", Style::default());
    assert_eq!(style_fg, Style::default().fg(Color::Indexed(123)));

    let style_bg = apply_sgr("48;5;201", Style::default());
    assert_eq!(style_bg, Style::default().bg(Color::Indexed(201)));
}

#[test]
fn test_parse_ansi_line_colored() {
    // "BoldRed" in bold and red, then "Normal"
    let input = "\x1b[1;31mBoldRed\x1b[0mNormal";
    let log_line = parse_ansi_line(input);

    assert_eq!(log_line.spans.len(), 2);

    assert_eq!(log_line.spans[0].text, "BoldRed");
    assert_eq!(
        log_line.spans[0].style,
        Style::default().add_modifier(Modifier::BOLD).fg(Color::Red)
    );

    assert_eq!(log_line.spans[1].text, "Normal");
    assert_eq!(log_line.spans[1].style, Style::default());
}

#[test]
fn test_parse_ansi_line_empty() {
    let log_line = parse_ansi_line("");
    assert_eq!(log_line.spans.len(), 1);
    assert_eq!(log_line.spans[0].text, "");
    assert_eq!(log_line.spans[0].style, Style::default());
}

#[test]
fn test_active_server_pid_termination() {
    use llama_herd::tui::logs::ActiveServer;
    use std::path::Path;

    // Spawn a dummy process that runs for a few seconds
    let params = if cfg!(target_os = "windows") {
        vec![
            "ping".to_string(),
            "127.0.0.1".to_string(),
            "-n".to_string(),
            "10".to_string(),
        ]
    } else {
        vec!["sleep".to_string(), "10".to_string()]
    };

    let mut server = ActiveServer::spawn(&params, Path::new("."), None, None).unwrap();

    // Verify it started running
    assert!(*server.is_running.lock().unwrap());

    // Terminate it via PID-based kill method
    server.kill();

    // Verify the child process is terminated (reaped exit status is some)
    let exit_status = server.child.lock().unwrap().try_wait().unwrap();
    assert!(
        exit_status.is_some(),
        "Spawning child process should be terminated after kill()"
    );
}

#[test]
fn test_active_server_ring_buffer_capacity() {
    use llama_herd::tui::logs::{ActiveServer, MAX_LOGS};
    use std::path::Path;
    use std::thread;
    use std::time::Duration;

    let params = if cfg!(target_os = "windows") {
        vec![
            "powershell.exe".to_string(),
            "-Command".to_string(),
            "1..6000 | ForEach-Object { Write-Output $_ }".to_string(),
        ]
    } else {
        vec!["seq".to_string(), "1".to_string(), "6000".to_string()]
    };

    let server = ActiveServer::spawn(&params, Path::new("."), None, None).unwrap();

    // Wait for the process to exit
    let status = server.child.lock().unwrap().wait().unwrap();
    assert!(status.success());

    // Give reader threads a moment to finish collecting the last lines
    thread::sleep(Duration::from_millis(500));

    // Get log counts
    let logs_count = server.logs.lock().unwrap().len();
    let history_count = server.raw_history.lock().unwrap().len();

    // Verify it is capped to MAX_LOGS
    assert_eq!(logs_count, MAX_LOGS);
    assert_eq!(history_count, MAX_LOGS);
}

#[test]
fn test_parse_startup_status() {
    use llama_herd::tui::logs::parse_startup_status;
    assert!(parse_startup_status(
        "0.01.203.404 I srv  HTTP server running"
    ));
    assert!(parse_startup_status(
        "0.02.105.602 I srv  start: binding port"
    ));
    assert!(parse_startup_status(
        "0.03.302.203 I srv  Available models (13)"
    ));
    assert!(parse_startup_status(
        "0.04.102.114 I srv  init: running without SSL"
    ));
    assert!(!parse_startup_status(
        "0.05.502.115 I srv  Some random log message"
    ));
}

#[test]
fn test_parse_spawning_instance() {
    use llama_herd::tui::logs::parse_spawning_instance;
    let line = "0.28.626.828 I srv          load: spawning server instance with name=Huihui-gemma-4-E-2B-it-abliterated-v2-i1-Q6_K on port 62757";
    let (model, port) = parse_spawning_instance(line).unwrap();
    assert_eq!(model, "Huihui-gemma-4-E-2B-it-abliterated-v2-i1-Q6_K");
    assert_eq!(port, 62757);

    assert!(parse_spawning_instance("some other logs").is_none());
}

#[test]
fn test_parse_active_model() {
    use llama_herd::tui::logs::parse_active_model;

    let line1 = "0.02.404.347 I srv  ensure_model: waiting until model name=Huihui-gemma-4-E-2B-it-abliterated-v2-i1-Q6_K is fully loaded...";
    assert_eq!(
        parse_active_model(line1).unwrap(),
        "Huihui-gemma-4-E-2B-it-abliterated-v2-i1-Q6_K"
    );

    let line2 = "0.03.584.517 I srv  proxy_reques: proxying request to model Huihui-gemma-4-E-2B-it-abliterated-v2-i1-Q6_K on port 51377";
    assert_eq!(
        parse_active_model(line2).unwrap(),
        "Huihui-gemma-4-E-2B-it-abliterated-v2-i1-Q6_K"
    );

    let line_spawn = "0.28.626.828 I srv          load: spawning server instance with name=Huihui-gemma-4-E-2B-it-abliterated-v2-i1-Q6_K on port 62757";
    assert_eq!(
        parse_active_model(line_spawn).unwrap(),
        "Huihui-gemma-4-E-2B-it-abliterated-v2-i1-Q6_K"
    );

    let line3 = "Some other server log message";
    assert!(parse_active_model(line3).is_none());
}

#[test]
fn test_parse_nvidia_smi_memory() {
    use llama_herd::tui::logs::parse_nvidia_smi_memory;

    let sample_csv = "1024, 8192\n2048, 16384";
    let (used, total) = parse_nvidia_smi_memory(sample_csv).unwrap();
    assert_eq!(used, 3072);
    assert_eq!(total, 24576);

    assert!(parse_nvidia_smi_memory("").is_none());
    assert!(parse_nvidia_smi_memory("invalid, data").is_none());
}

#[test]
fn test_parse_rocm_smi_memory() {
    use llama_herd::tui::logs::parse_rocm_smi_memory;

    let sample_rocm = "\
GPU[0] : GPU ID: 0x73ff
GPU[0] : Card series: AMD Radeon RX 7900 XTX
GPU[0] : VRAM Total Memory (B): 25752961024
GPU[0] : VRAM Total Used Memory (B): 4294967296
";
    let (used, total) = parse_rocm_smi_memory(sample_rocm).unwrap();
    assert!(total > 20000);
    assert!(used > 3000);

    assert!(parse_rocm_smi_memory("").is_none());
}

#[test]
fn test_parse_sysfs_drm_vram() {
    use llama_herd::tui::logs::parse_sysfs_drm_vram;
    use tempfile::tempdir;

    let dir = tempdir().unwrap();
    let card0_device = dir.path().join("card0").join("device");
    std::fs::create_dir_all(&card0_device).unwrap();

    // 2 GB used, 8 GB total in bytes
    let used_bytes = 2u64 * 1024 * 1024 * 1024;
    let total_bytes = 8u64 * 1024 * 1024 * 1024;

    std::fs::write(
        card0_device.join("mem_info_vram_used"),
        used_bytes.to_string(),
    )
    .unwrap();
    std::fs::write(
        card0_device.join("mem_info_vram_total"),
        total_bytes.to_string(),
    )
    .unwrap();

    let (used_mib, total_mib) = parse_sysfs_drm_vram(dir.path()).unwrap();
    assert_eq!(used_mib, 2048);
    assert_eq!(total_mib, 8192);

    // Empty dir should return None
    let empty_dir = tempdir().unwrap();
    assert!(parse_sysfs_drm_vram(empty_dir.path()).is_none());
}

#[test]
fn test_vram_backend_disabled() {
    use llama_herd::tui::logs::{VramBackend, query_vram_from_backend};
    assert_eq!(query_vram_from_backend(VramBackend::Disabled), None);
}
