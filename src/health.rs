//! Health monitoring engine for inspecting local `llama-server` instances.

use std::fmt;
use std::time::Duration;

use crate::control::{EndpointTarget, http_request};

/// Health state of a `llama-server` instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthState {
    /// Server is healthy and ready for inference requests.
    Healthy,
    /// Server is loading model weights or starting up.
    Loading,
    /// Server is unreachable or in an error state.
    Unhealthy,
    /// Server is recovering from an issue.
    Recovering,
}

impl fmt::Display for HealthState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Healthy => write!(f, "Healthy"),
            Self::Loading => write!(f, "Loading"),
            Self::Unhealthy => write!(f, "Unhealthy"),
            Self::Recovering => write!(f, "Recovering"),
        }
    }
}

fn has_loading_payload(body: &str) -> bool {
    body.contains(r#""status":"loading""#)
        || body.contains(r#""status": "loading""#)
        || body.contains(r#""status":"LOADING""#)
        || body.contains(r#""status": "LOADING""#)
}

fn classify_health_status(status_code: u16, body: &str) -> HealthState {
    let is_loading = has_loading_payload(body);
    if status_code == 200 {
        if is_loading {
            HealthState::Loading
        } else {
            HealthState::Healthy
        }
    } else if status_code == 503 || is_loading {
        HealthState::Loading
    } else {
        HealthState::Unhealthy
    }
}

/// Parses an HTTP response string into a corresponding [`HealthState`].
#[must_use]
pub fn parse_health_response(resp: &str) -> HealthState {
    let first_line = resp.lines().next().unwrap_or("");
    let is_200 = first_line.contains("200");
    let is_503 = first_line.contains("503") || resp.contains("503 Service Unavailable");
    let status_code = if is_200 {
        200
    } else if is_503 {
        503
    } else {
        500
    };

    classify_health_status(status_code, resp)
}

/// Checks the health status of a `llama-server` [`EndpointTarget`] via `/health`.
///
/// Supports plain HTTP and TLS (`--ssl-cert-file`), wildcard host normalization,
/// and Bearer authentication (`--api-key` / `--api-key-file`).
#[must_use]
pub fn check_health_target(target: &EndpointTarget) -> HealthState {
    match http_request(target, "GET", "/health", None, Duration::from_secs(2), 8192) {
        Ok(resp) => classify_health_status(resp.status_code, &resp.body),
        Err(_) => HealthState::Unhealthy,
    }
}

/// Checks the health status of a plain-HTTP `llama-server` endpoint at `http://<host>:<port>/health`.
#[must_use]
pub fn check_health(host: &str, port: u16) -> HealthState {
    let target = EndpointTarget {
        host: host.to_owned(),
        port,
        use_tls: false,
        ssl_cert_file: None,
        api_key: None,
    };
    check_health_target(&target)
}
