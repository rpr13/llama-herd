//! Direct Control Dispatcher for sending runtime control commands to `llama-server`.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Hard upper bound for bounded HTTP responses read from local endpoints (64 KiB).
pub const MAX_HTTP_RESPONSE_BYTES: usize = 64 * 1024;

/// Target endpoint configuration for communicating with a `llama-server` instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointTarget {
    /// Target host or bind address (wildcard addresses are normalized to loopback).
    pub host: String,
    /// Target TCP port.
    pub port: u16,
    /// Whether TLS (`https`) is enabled on the target endpoint.
    pub use_tls: bool,
    /// Optional PEM certificate file trusted as a root certificate for TLS verification.
    pub ssl_cert_file: Option<PathBuf>,
    /// Optional Bearer API key for `Authorization` headers.
    pub api_key: Option<String>,
}

/// Parsed HTTP response status, headers, and body from a `llama-server` endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Raw HTTP status line (e.g. `HTTP/1.1 200 OK`).
    pub status_line: String,
    /// Numeric HTTP status code (e.g. `200`, `401`, `503`).
    pub status_code: u16,
    /// Raw HTTP headers block (excluding body).
    pub headers: String,
    /// Response body string (bounded by `max_bytes`).
    pub body: String,
}

/// Reads the first non-empty trimmed line from an `--api-key-file` path.
#[must_use]
pub fn read_api_key_file(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    content
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(ToOwned::to_owned)
}

/// Resolves an API key from `global_config`, checking `api-key` first and then `api-key-file`.
#[must_use]
pub fn resolve_api_key_from_config<S: std::hash::BuildHasher>(
    global_config: &HashMap<String, serde_json::Value, S>,
) -> Option<String> {
    let get_global_long = |key: &str| -> Option<&serde_json::Value> {
        global_config
            .get("llama-server-long")
            .and_then(|l| l.get(key))
            .or_else(|| global_config.get(key))
    };

    if let Some(key) = get_global_long("api-key").and_then(|v| v.as_str()) {
        let trimmed = key.trim();
        if !trimmed.is_empty() && trimmed != "disabled" {
            return Some(trimmed.to_owned());
        }
    }

    if let Some(file_path) = get_global_long("api-key-file").and_then(|v| v.as_str()) {
        let trimmed = file_path.trim();
        if !trimmed.is_empty()
            && trimmed != "none"
            && let Some(key) = read_api_key_file(Path::new(trimmed))
        {
            return Some(key);
        }
    }

    None
}

/// Normalizes a server bind/host string to a connectable host, mapping wildcards to loopback.
///
/// Rejects empty hosts and strings containing `\r`, `\n`, or `\0`.
///
/// # Errors
/// Returns `Err(String)` if the host is empty or contains control characters.
pub fn normalize_connect_host(host: &str) -> Result<String, String> {
    if host.contains(['\r', '\n', '\0']) {
        return Err("Host contains invalid control characters".to_owned());
    }

    let trimmed = host.trim();
    if trimmed.is_empty() {
        return Err("Host cannot be empty".to_owned());
    }

    match trimmed {
        "0.0.0.0" => Ok("127.0.0.1".to_owned()),
        "::" | "[::]" => Ok("::1".to_owned()),
        _ => {
            if let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
                && inner.contains(':')
            {
                return Ok(inner.to_owned());
            }
            Ok(trimmed.to_owned())
        }
    }
}

/// Formats an HTTP `Host` header value, wrapping IPv6 literals in `[...]`.
#[must_use]
pub fn format_host_header(connect_host: &str, port: u16) -> String {
    if connect_host.starts_with('[') && connect_host.ends_with(']') {
        format!("{connect_host}:{port}")
    } else if connect_host.contains(':') {
        format!("[{connect_host}]:{port}")
    } else {
        format!("{connect_host}:{port}")
    }
}

fn validate_request_inputs(
    method: &str,
    path: &str,
    api_key: Option<&str>,
) -> Result<Option<String>, String> {
    if method.is_empty()
        || method.contains(['\r', '\n', '\0'])
        || method.chars().any(char::is_whitespace)
    {
        return Err("HTTP method is empty or contains invalid characters".to_owned());
    }

    if !path.starts_with('/')
        || path.contains(['\r', '\n', '\0'])
        || path.chars().any(char::is_whitespace)
    {
        return Err(
            "HTTP path must start with '/' and contain no whitespace or control characters"
                .to_owned(),
        );
    }

    let normalized_key = match api_key.map(str::trim) {
        Some(k) if !k.is_empty() && k != "disabled" => {
            if k.contains(['\r', '\n', '\0']) {
                return Err("API key contains invalid control characters".to_owned());
            }
            Some(k.to_owned())
        }
        _ => None,
    };

    Ok(normalized_key)
}

fn connect_with_ipv4_priority(
    host: &str,
    port: u16,
    timeout: Duration,
) -> Result<(TcpStream, String), String> {
    let connect_host = normalize_connect_host(host)?;

    let addrs = (connect_host.as_str(), port)
        .to_socket_addrs()
        .map_err(|e| format!("Failed to resolve address {connect_host}:{port}: {e}"))?;

    let mut addrs_vec: Vec<_> = addrs.collect();
    // Prioritize IPv4 addresses to avoid Windows localhost IPv6 timeout latency
    addrs_vec.sort_by_key(|addr| !addr.is_ipv4());

    let mut stream = None;
    for addr in addrs_vec {
        if let Ok(s) = TcpStream::connect_timeout(&addr, timeout) {
            stream = Some(s);
            break;
        }
    }

    let Some(stream) = stream else {
        return Err(format!(
            "Failed to connect to {connect_host}:{port} within timeout"
        ));
    };

    stream
        .set_read_timeout(Some(timeout))
        .map_err(|e| format!("Failed to set read timeout: {e}"))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|e| format!("Failed to set write timeout: {e}"))?;

    Ok((stream, connect_host))
}

fn build_tls_connector(ssl_cert_file: Option<&Path>) -> Result<native_tls::TlsConnector, String> {
    let mut builder = native_tls::TlsConnector::builder();
    if let Some(cert_path) = ssl_cert_file {
        let pem_bytes = std::fs::read(cert_path).map_err(|e| {
            format!(
                "Failed to read SSL certificate file {}: {e}",
                cert_path.display()
            )
        })?;
        let cert = native_tls::Certificate::from_pem(&pem_bytes).map_err(|e| {
            format!(
                "Failed to parse PEM SSL certificate {}: {e}",
                cert_path.display()
            )
        })?;
        builder.add_root_certificate(cert);
    }

    builder
        .build()
        .map_err(|e| format!("Failed to build TLS connector: {e}"))
}

fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((pos, pos + 4));
    }
    if let Some(pos) = buf.windows(2).position(|w| w == b"\n\n") {
        return Some((pos, pos + 2));
    }
    None
}

fn parse_content_length(header_bytes: &[u8]) -> Option<usize> {
    let header_str = String::from_utf8_lossy(header_bytes);
    for line in header_str.lines() {
        if let Some((name, val)) = line.split_once(':')
            && name.trim().eq_ignore_ascii_case("content-length")
            && let Ok(len) = val.trim().parse::<usize>()
        {
            return Some(len);
        }
    }
    None
}

fn read_bounded_http_response<R: Read>(
    stream: &mut R,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let cap = max_bytes.clamp(1, MAX_HTTP_RESPONSE_BYTES);
    let mut buf = Vec::with_capacity(cap.min(4096));
    let mut chunk = [0_u8; 4096];

    let mut header_end_pos: Option<usize> = None;
    let mut content_length: Option<usize> = None;

    while buf.len() < cap {
        let remaining = cap - buf.len();
        let to_read = remaining.min(chunk.len());
        match stream.read(&mut chunk[..to_read]) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if header_end_pos.is_none()
                    && let Some((hdr_sep, hdr_end)) = find_header_end(&buf)
                {
                    header_end_pos = Some(hdr_end);
                    content_length = parse_content_length(&buf[..hdr_sep]);
                }
                if let (Some(hdr_end), Some(cl)) = (header_end_pos, content_length)
                    && buf.len() >= hdr_end.saturating_add(cl)
                {
                    let target_len = hdr_end.saturating_add(cl).min(cap);
                    buf.truncate(target_len);
                    break;
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                if let Some(hdr_end) = header_end_pos
                    && content_length.is_none_or(|cl| buf.len() >= hdr_end.saturating_add(cl))
                {
                    break;
                }
                return Err(format!("Timed out reading HTTP response: {e}"));
            }
            Err(e) => return Err(format!("Failed to read HTTP response: {e}")),
        }
    }

    Ok(buf)
}

fn parse_status_line(status_line: &str) -> Result<u16, String> {
    let mut parts = status_line.split_whitespace();
    let Some(version) = parts.next() else {
        return Err("Empty HTTP response status line".to_owned());
    };
    if !version.starts_with("HTTP/") {
        return Err(format!("Malformed HTTP status line: '{status_line}'"));
    }
    let Some(code_str) = parts.next() else {
        return Err(format!("Missing HTTP status code in: '{status_line}'"));
    };
    code_str
        .parse::<u16>()
        .map_err(|e| format!("Invalid HTTP status code in '{status_line}': {e}"))
}

fn parse_http_response_bytes(raw: &[u8]) -> Result<HttpResponse, String> {
    if raw.is_empty() {
        return Err("Empty response from endpoint".to_owned());
    }

    let (headers_bytes, body_bytes) = if let Some((sep, end)) = find_header_end(raw) {
        (&raw[..sep], &raw[end..])
    } else {
        (raw, &[][..])
    };

    let headers = String::from_utf8_lossy(headers_bytes).into_owned();
    let status_line = headers
        .lines()
        .next()
        .unwrap_or("")
        .trim_end_matches('\r')
        .to_owned();
    let status_code = parse_status_line(&status_line)?;
    let body = String::from_utf8_lossy(body_bytes).into_owned();

    Ok(HttpResponse {
        status_line,
        status_code,
        headers,
        body,
    })
}

/// Sends a bounded HTTP/1.1 request over plain TCP or TLS to an [`EndpointTarget`].
///
/// # Errors
/// Returns `Err(String)` if input validation fails, DNS/TCP/TLS connection fails,
/// writing/reading times out, or the HTTP status line is malformed.
pub fn http_request(
    target: &EndpointTarget,
    method: &str,
    path: &str,
    body: Option<&str>,
    timeout: Duration,
    max_bytes: usize,
) -> Result<HttpResponse, String> {
    let api_key = validate_request_inputs(method, path, target.api_key.as_deref())?;
    let (mut tcp_stream, connect_host) =
        connect_with_ipv4_priority(&target.host, target.port, timeout)?;

    let host_header = format_host_header(&connect_host, target.port);
    let auth_header =
        api_key.map_or_else(String::new, |k| format!("Authorization: Bearer {k}\r\n"));

    let (body_headers, body_str) = body.map_or_else(
        || (String::new(), ""),
        |payload| {
            (
                format!(
                    "Content-Type: application/json\r\nContent-Length: {}\r\n",
                    payload.len()
                ),
                payload,
            )
        },
    );

    let request = format!(
        "{method} {path} HTTP/1.1\r\n\
         Host: {host_header}\r\n\
         {auth_header}\
         {body_headers}\
         Connection: close\r\n\
         User-Agent: llama-herd\r\n\
         \r\n\
         {body_str}"
    );

    let raw_response = if target.use_tls {
        let connector = build_tls_connector(target.ssl_cert_file.as_deref())?;
        let mut tls_stream = connector.connect(&connect_host, tcp_stream).map_err(|e| {
            format!(
                "TLS handshake failed for {connect_host}:{}: {e}",
                target.port
            )
        })?;
        tls_stream
            .write_all(request.as_bytes())
            .map_err(|e| format!("Failed to send TLS HTTP request: {e}"))?;
        let _ = tls_stream.flush();
        read_bounded_http_response(&mut tls_stream, max_bytes)?
    } else {
        tcp_stream
            .write_all(request.as_bytes())
            .map_err(|e| format!("Failed to send HTTP request: {e}"))?;
        let _ = tcp_stream.flush();
        read_bounded_http_response(&mut tcp_stream, max_bytes)?
    };

    parse_http_response_bytes(&raw_response)
}

fn ensure_http_success(resp: &HttpResponse, context: &str) -> Result<(), String> {
    if (200..=299).contains(&resp.status_code) {
        Ok(())
    } else if matches!(resp.status_code, 401 | 403) {
        Err(format!(
            "{context} authentication failed ({}): check --api-key / --api-key-file ('{}')",
            resp.status_code, resp.status_line
        ))
    } else {
        Err(format!(
            "{context} failed with status {}: '{}'",
            resp.status_code, resp.status_line
        ))
    }
}

/// Parses an HTTP response string from the control endpoint.
///
/// Returns `Ok(())` if the HTTP response status is `2xx`, otherwise returns an `Err(String)`.
///
/// # Errors
/// Returns `Err(String)` if response is empty, malformed, unauthorized (`401`/`403`),
/// or status code is not `2xx`.
pub fn parse_control_response(resp: &str) -> Result<(), String> {
    let first_line = resp.lines().next().unwrap_or("").trim_end_matches('\r');
    if first_line.is_empty() {
        return Err("Empty response from control endpoint".to_owned());
    }

    let status_code = parse_status_line(first_line)?;
    if (200..=299).contains(&status_code) {
        Ok(())
    } else if matches!(status_code, 401 | 403) {
        Err(format!(
            "Control request authentication failed ({status_code}): check --api-key / --api-key-file ('{first_line}')"
        ))
    } else {
        Err(format!(
            "Control request failed with status line: '{first_line}'"
        ))
    }
}

/// Sends `POST /v1/chat/completions/control` with `{"id": completion_id, "action": action}`.
///
/// Matches upstream `llama-server` (`server-context.cpp`) completion control API.
///
/// # Errors
/// Returns `Err(String)` if `completion_id`/`action` is empty, connection/TLS fails,
/// or the server returns a non-`2xx` status.
pub fn send_completion_control(
    target: &EndpointTarget,
    completion_id: &str,
    action: &str,
) -> Result<(), String> {
    let trimmed_id = completion_id.trim();
    let trimmed_action = action.trim();
    if trimmed_id.is_empty() || trimmed_action.is_empty() {
        return Err("Completion ID and action must be non-empty".to_owned());
    }

    let payload = serde_json::json!({
        "id": trimmed_id,
        "action": trimmed_action,
    })
    .to_string();

    let resp = http_request(
        target,
        "POST",
        "/v1/chat/completions/control",
        Some(&payload),
        Duration::from_secs(2),
        16 * 1024,
    )?;
    ensure_http_success(&resp, "Completion control request")
}

/// Sends `POST /models/unload` with `{"model": model_id}` to unload a router model.
///
/// # Errors
/// Returns `Err(String)` if `model_id` is empty, connection/TLS fails,
/// or the server returns a non-`2xx` status.
pub fn unload_router_model(target: &EndpointTarget, model_id: &str) -> Result<(), String> {
    let trimmed_model = model_id.trim();
    if trimmed_model.is_empty() {
        return Err("Model ID must be non-empty".to_owned());
    }

    let payload = serde_json::json!({
        "model": trimmed_model,
    })
    .to_string();

    let resp = http_request(
        target,
        "POST",
        "/models/unload",
        Some(&payload),
        Duration::from_secs(5),
        16 * 1024,
    )?;
    ensure_http_success(&resp, "Router model unload request")
}

/// Issues a `GET /models?reload=true` request to hot-reload router presets in-place on `llama-server`.
///
/// # Errors
/// Returns `Err(String)` if network/TLS connection fails, times out, authentication fails,
/// or the server responds with a non-`2xx` status.
pub fn reload_router_models_with_target(target: &EndpointTarget) -> Result<(), String> {
    let resp = http_request(
        target,
        "GET",
        "/models?reload=true",
        None,
        Duration::from_secs(5),
        16 * 1024,
    )?;
    ensure_http_success(&resp, "Router reload request")
}

/// Issues a plain-HTTP `GET /models?reload=true` request to hot-reload router presets in-place.
///
/// # Errors
/// Returns `Err(String)` if network connection fails, times out, or the server responds with a non-`2xx` status.
pub fn reload_router_models(host: &str, port: u16, api_key: Option<&str>) -> Result<(), String> {
    let target = EndpointTarget {
        host: host.to_owned(),
        port,
        use_tls: false,
        ssl_cert_file: None,
        api_key: api_key.map(ToOwned::to_owned),
    };
    reload_router_models_with_target(&target)
}

/// Explains why server-wide generation cancellation without a client `completion_id` is unsupported
/// by `llama-server`'s `/v1/chat/completions/control` endpoint, and directs operators to `F8`.
///
/// # Errors
/// Always returns `Err(String)` with an actionable diagnostic message.
pub fn cancel_active_generation(host: &str, port: u16) -> Result<(), String> {
    Err(format!(
        "Cannot cancel generation on {host}:{port} without a client completion_id: \
         llama-server /v1/chat/completions/control requires {{\"id\": completion_id, \"action\": ...}} \
         (use send_completion_control with a tracked completion_id, or press F8 to stop the server)."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn test_reload_router_models_sends_get_with_optional_bearer() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
        let port = listener.local_addr().expect("local addr").port();

        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept connection");
            let mut buf = [0u8; 1024];
            let n = stream.read(&mut buf).expect("read request");
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}");
            req
        });

        reload_router_models("127.0.0.1", port, Some("secret-key")).expect("reload ok");
        let received = handle.join().expect("join server");
        assert!(received.starts_with("GET /models?reload=true HTTP/1.1\r\n"));
        assert!(received.contains("Authorization: Bearer secret-key\r\n"));
    }
}
