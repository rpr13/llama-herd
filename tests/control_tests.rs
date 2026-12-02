//! Unit tests for the direct control dispatcher module.

use llama_herd::control::{
    EndpointTarget, cancel_active_generation, format_host_header, http_request,
    normalize_connect_host, parse_control_response, reload_router_models_with_target,
    resolve_api_key_from_config, send_completion_control, unload_router_model,
};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

#[test]
fn test_unreachable_port_returns_err() {
    // Port 59998 is expected to be closed locally
    let result = cancel_active_generation("127.0.0.1", 59998);
    assert!(result.is_err(), "Unreachable port should return Err");
}

#[test]
fn test_parse_control_response_status_codes() {
    let ok_resp = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"status\":\"ok\"}";
    assert!(parse_control_response(ok_resp).is_ok());

    let ok_resp_simple = "HTTP/1.0 200 OK\r\n\r\n";
    assert!(parse_control_response(ok_resp_simple).is_ok());

    let err_resp_500 = "HTTP/1.1 500 Internal Server Error\r\n\r\n";
    assert!(parse_control_response(err_resp_500).is_err());

    let err_resp_404 = "HTTP/1.1 404 Not Found\r\n\r\n";
    assert!(parse_control_response(err_resp_404).is_err());

    let empty_resp = "";
    assert!(parse_control_response(empty_resp).is_err());
}

#[test]
fn test_cancel_active_generation_returns_honest_diagnostic() {
    let err = cancel_active_generation("127.0.0.1", 8080)
        .expect_err("cancel_active_generation should explain completion_id requirement");
    let lower = err.to_ascii_lowercase();
    assert!(
        lower.contains("completion_id"),
        "Diagnostic error should explain completion_id requirement, got: {err}"
    );
    assert!(
        err.contains("F8"),
        "Diagnostic error should direct operator to F8, got: {err}"
    );
}

#[test]
fn test_normalize_connect_host_and_ipv6_framing() {
    assert_eq!(
        normalize_connect_host("0.0.0.0").expect("0.0.0.0"),
        "127.0.0.1"
    );
    assert_eq!(normalize_connect_host("::").expect("::"), "::1");
    assert_eq!(normalize_connect_host("[::]").expect("[::]"), "::1");
    assert!(normalize_connect_host("").is_err());
    assert!(normalize_connect_host("127.0.0.1\r\nEvil: 1").is_err());
    assert!(normalize_connect_host("127.0.0.1\0").is_err());
    assert_eq!(format_host_header("::1", 8080), "[::1]:8080");
    assert_eq!(format_host_header("127.0.0.1", 8080), "127.0.0.1:8080");
}

#[test]
fn test_bearer_token_resolution_api_key_and_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let key_file = dir.path().join("key.txt");
    std::fs::write(&key_file, "\n  secret-from-file  \nsecond-line\n").expect("write key");

    let mut cfg = HashMap::new();
    cfg.insert(
        "api-key-file".to_owned(),
        serde_json::Value::String(key_file.to_string_lossy().into_owned()),
    );
    assert_eq!(
        resolve_api_key_from_config(&cfg),
        Some("secret-from-file".to_owned())
    );

    cfg.insert(
        "api-key".to_owned(),
        serde_json::Value::String("direct-key".to_owned()),
    );
    assert_eq!(
        resolve_api_key_from_config(&cfg),
        Some("direct-key".to_owned())
    );
}

#[test]
fn test_send_completion_control_sends_id_action_and_bearer_auth() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
    let port = listener.local_addr().expect("addr").port();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut buf = [0_u8; 2048];
        let n = stream.read(&mut buf).expect("read");
        let req = String::from_utf8_lossy(&buf[..n]).into_owned();
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
            .expect("write");
        req
    });

    let target = EndpointTarget {
        host: "0.0.0.0".to_owned(),
        port,
        use_tls: false,
        ssl_cert_file: None,
        api_key: Some("tok-123".to_owned()),
    };
    send_completion_control(&target, "cmpl-abc", "reasoning_end")
        .expect("control request succeeds");
    let raw_req = handle.join().expect("join");
    let lower = raw_req.to_ascii_lowercase();
    assert!(raw_req.contains("POST /v1/chat/completions/control HTTP/1.1"));
    assert!(lower.contains("authorization: bearer tok-123"));
    assert!(raw_req.contains("\"id\":\"cmpl-abc\""));
    assert!(raw_req.contains("\"action\":\"reasoning_end\""));
}

#[test]
fn test_unload_router_model_sends_model_json_and_auth() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock");
    let port = listener.local_addr().expect("addr").port();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut buf = [0_u8; 2048];
        let n = stream.read(&mut buf).expect("read");
        let req = String::from_utf8_lossy(&buf[..n]).into_owned();
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
            .expect("write");
        req
    });

    let target = EndpointTarget {
        host: "0.0.0.0".to_owned(),
        port,
        use_tls: false,
        ssl_cert_file: None,
        api_key: Some("router-tok".to_owned()),
    };
    unload_router_model(&target, "gemma-4-26b").expect("unload request succeeds");
    let raw_req = handle.join().expect("join");
    let lower = raw_req.to_ascii_lowercase();
    assert!(raw_req.contains("POST /models/unload HTTP/1.1"));
    assert!(lower.contains("authorization: bearer router-tok"));
    assert!(raw_req.contains("\"model\":\"gemma-4-26b\""));
}

#[test]
fn test_http_request_bounded_response_and_auth_error() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("Failed to bind test TCP listener");
    let addr = listener.local_addr().expect("Failed to get local addr");

    let server_handle = thread::spawn(move || {
        // First connection: massive 80 KiB body
        let (mut stream, _) = listener.accept().expect("Failed to accept connection");
        let mut buffer = [0u8; 1024];
        let _ = stream.read(&mut buffer);

        let header =
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n";
        stream
            .write_all(header.as_bytes())
            .expect("Failed to write test header");
        let large_body = vec![b'A'; 80 * 1024];
        let _ = stream.write_all(&large_body);

        // Second connection: 401 Unauthorized
        let (mut stream2, _) = listener
            .accept()
            .expect("Failed to accept second connection");
        let _ = stream2.read(&mut buffer);
        let _ = stream2.write_all(
            b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
    });

    let target = EndpointTarget {
        host: "127.0.0.1".to_owned(),
        port: addr.port(),
        use_tls: false,
        ssl_cert_file: None,
        api_key: None,
    };

    let resp = http_request(
        &target,
        "GET",
        "/health",
        None,
        Duration::from_secs(2),
        8192,
    )
    .expect("bounded read succeeds");
    assert_eq!(resp.status_code, 200);
    assert!(resp.body.len() <= 8192);

    let reload_err = reload_router_models_with_target(&target)
        .expect_err("401 Unauthorized should produce auth error");
    assert!(
        reload_err.contains("401") || reload_err.to_ascii_lowercase().contains("auth"),
        "Expected 401 auth diagnostic, got: {reload_err}"
    );

    server_handle.join().expect("Server thread panicked");
}

#[test]
fn test_http_request_rejects_crlf_injection_and_missing_ssl_cert() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();

    let bad_path = EndpointTarget {
        host: "127.0.0.1".to_owned(),
        port,
        use_tls: false,
        ssl_cert_file: None,
        api_key: None,
    };
    assert!(
        http_request(
            &bad_path,
            "GET",
            "/health\r\nEvil: 1",
            None,
            Duration::from_secs(1),
            1024
        )
        .is_err()
    );

    let bad_key = EndpointTarget {
        host: "127.0.0.1".to_owned(),
        port,
        use_tls: false,
        ssl_cert_file: None,
        api_key: Some("good\r\nEvil: 1".to_owned()),
    };
    assert!(
        http_request(
            &bad_key,
            "GET",
            "/health",
            None,
            Duration::from_secs(1),
            1024
        )
        .is_err()
    );

    let handle = thread::spawn(move || {
        let _ = listener.accept();
    });
    let missing_cert = EndpointTarget {
        host: "127.0.0.1".to_owned(),
        port,
        use_tls: true,
        ssl_cert_file: Some(std::path::PathBuf::from("nonexistent_cert_12345.pem")),
        api_key: None,
    };
    let err = http_request(
        &missing_cert,
        "GET",
        "/health",
        None,
        Duration::from_secs(1),
        1024,
    )
    .expect_err("missing ssl_cert_file should return error");
    assert!(
        err.contains("SSL certificate") || err.contains("certificate"),
        "Expected SSL cert error, got: {err}"
    );
    let _ = handle.join();
}
