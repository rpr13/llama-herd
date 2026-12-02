//! Configuration structures and helpers for parsing GGUF/TOML config files.

/// Strongly typed model configuration schema.
pub mod model;
pub use model::*;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

// --- CONFIGURATION STRUCTURES ---

/// Represents assets associated with a specific model, including its configuration TOML and optional template.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelAssets {
    /// Parsed model configuration.
    pub config: HashMap<String, serde_json::Value>,
    /// Optional path to a Jinja template.
    pub jinja_template: Option<PathBuf>,
}

/// Dynamic settings overridden by the user on the dashboard.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UserSettings {
    /// Context size in tokens (`0` defers to TOML / variant override / default).
    pub ctx: usize,
    /// GPU offload layer specification (empty defers to TOML / variant override / `"auto"`).
    pub ngl: String,
    /// Optional path to the vision projector model.
    pub mmproj: Option<PathBuf>,
    /// Optional path to the speculative draft model.
    pub draft_model: Option<PathBuf>,
    /// GPU offload layer specification for the draft model.
    pub draft_ngl: String,
    /// Optional model alias / display name to pass to `llama-server` via `--alias`.
    pub model_alias: Option<String>,
    /// Whether speculative decoding using a draft model is active for the selected variant.
    pub use_draft: bool,
    /// Explicit variant key (`"base"`, `"draft"`, `"vision"`, `"draft-vision"`) when launching from TUI.
    pub variant_key: Option<String>,
    /// Optional total layer count override for `--N` GPU layer delta calculations.
    pub total_layers: Option<usize>,
    /// Explicitly clears any TOML/variant `mmproj-device` override (e.g. Dashboard reset to Inherit before saving).
    pub clear_mmproj_device: bool,
    /// Full `[llama-server-long]` overrides from the Dashboard for Single Mode CLI parity.
    pub override_params: LlamaServerLongConfig,
}

/// Applies variant-specific TOML overrides onto a model configuration map.
///
/// Resolves `[llama-herd.variant-overrides.<variant_id>]` (and root `variant-overrides`)
/// so both Router INI generation and Single Mode parameter construction match.
pub fn apply_variant_overrides_to_toml<S: std::hash::BuildHasher>(
    config: &mut HashMap<String, serde_json::Value, S>,
    variant_id: &str,
) {
    const HERD_ONLY_KEYS: &[&str] = &[
        "mmproj",
        "draft",
        "draft-ngl",
        "gpu-layers-draft",
        "ngld",
        "total-layers",
        "custom-name",
        "hidden",
        "is-hidden",
    ];

    let override_map = config
        .get("llama-herd")
        .and_then(|lh| lh.get("variant-overrides"))
        .and_then(|vo| vo.get(variant_id))
        .and_then(serde_json::Value::as_object)
        .or_else(|| {
            config
                .get("variant-overrides")
                .and_then(|vo| vo.get(variant_id))
                .and_then(serde_json::Value::as_object)
        })
        .cloned();

    let Some(overrides) = override_map else {
        return;
    };

    for (key, val) in overrides {
        if HERD_ONLY_KEYS.contains(&key.as_str()) {
            let lh = config
                .entry("llama-herd".to_owned())
                .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
            if let Some(obj) = lh.as_object_mut() {
                obj.insert(key, val);
            }
            continue;
        }

        // Remove stale copies from [llama-herd] and root so server-level lookups observe the override.
        if let Some(lh) = config
            .get_mut("llama-herd")
            .and_then(serde_json::Value::as_object_mut)
        {
            lh.remove(&key);
            if key == "ngl" || key == "n-gpu-layers" {
                lh.remove("ngl");
                lh.remove("n-gpu-layers");
            }
        }
        config.remove(&key);
        if key == "ngl" || key == "n-gpu-layers" {
            config.remove("ngl");
            config.remove("n-gpu-layers");
        }

        let long_table = config
            .entry("llama-server-long".to_owned())
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        if let Some(obj) = long_table.as_object_mut() {
            if key == "ngl" || key == "n-gpu-layers" {
                obj.insert("ngl".to_owned(), val.clone());
                obj.insert("n-gpu-layers".to_owned(), val);
            } else {
                obj.insert(key, val);
            }
        }
    }
}

// --- PURE PARSERS & HELPERS ---

/// Parses context size from a JSON value, supporting strings with 'k'/'K' suffixes and numbers.
///
/// # Errors
///
/// Returns an error if the value is not a string or number, or if the number is zero, negative, non-finite, or unparseable.
pub fn parse_ctx(value: &serde_json::Value) -> Result<usize, String> {
    match value {
        serde_json::Value::Number(num) => num.as_u64().map_or_else(
            || {
                num.as_f64().map_or_else(
                    || Err(format!("Invalid number format for context size: {num}")),
                    |f| {
                        if !f.is_finite() || f <= 0.0 {
                            Err(format!("Invalid context size: {f}"))
                        } else {
                            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                            let val = f as usize;
                            if val == 0 {
                                Err("Context size must be greater than zero".to_owned())
                            } else {
                                Ok(val)
                            }
                        }
                    },
                )
            },
            |i| {
                let val = usize::try_from(i).map_err(|e| format!("Context size overflow: {e}"))?;
                if val == 0 {
                    Err("Context size must be greater than zero".to_owned())
                } else {
                    Ok(val)
                }
            },
        ),
        serde_json::Value::String(s) => parse_ctx_str(s),
        _ => Err(format!("Invalid type for context size: {value:?}")),
    }
}

/// Parses context size from a string, allowing optional 'k' or 'K' suffix for multipliers.
///
/// # Errors
///
/// Returns an error if the string is empty, zero, negative, non-finite, contains invalid digits, or overflows.
pub fn parse_ctx_str(s: &str) -> Result<usize, String> {
    let s_trimmed = s.trim();
    if s_trimmed.is_empty() {
        return Err("Context size cannot be empty".to_owned());
    }
    let s_lower = s_trimmed.to_ascii_lowercase();

    let val = if let Some(prefix) = s_lower.strip_suffix('k') {
        let base = prefix
            .trim()
            .parse::<usize>()
            .map_err(|e| format!("Failed to parse context size digits: {e}"))?;
        base.checked_mul(1024)
            .ok_or_else(|| "Context size overflowed".to_owned())?
    } else {
        s_trimmed
            .parse::<usize>()
            .map_err(|e| format!("Failed to parse context size: {e}"))?
    };

    if val == 0 {
        return Err("Context size must be greater than zero".to_owned());
    }

    Ok(val)
}

/// Formats a context size string (number or string with 'k'/'K' suffix) into a human-readable display string
/// showing both token count and k-approximation (without decimals).
///
/// # Examples
/// - "131072" -> "131072 (128k)"
/// - "128000" -> "128000 (125k)"
/// - "131584" -> "131584 (~128k)"
/// - "130560" -> "130560 (~127k)"
/// - "128k"   -> "131072 (128k)"
#[must_use]
pub fn format_ctx_display(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed == "0" {
        return "0 (0k)".to_owned();
    }
    parse_ctx_str(trimmed).map_or_else(
        |_| raw.to_owned(),
        |tokens| {
            let k = tokens / 1024;
            if tokens % 1024 == 0 {
                format!("{tokens} ({k}k)")
            } else {
                format!("{tokens} (~{k}k)")
            }
        },
    )
}

/// Validates that a setting value does not contain injection attempts, shell metacharacters, or control characters.
#[must_use]
pub fn is_safe_value(val: &serde_json::Value) -> bool {
    match val {
        serde_json::Value::String(s) => {
            if s.chars().any(|c| {
                matches!(
                    c,
                    ';' | '&' | '|' | '`' | '$' | '<' | '>' | '\r' | '\n' | '\0'
                ) || c.is_control()
            }) {
                return false;
            }
            let trimmed = s.trim();
            if trimmed.starts_with("--") {
                return false;
            }
            if let Some(after_dash) = trimmed.strip_prefix('-')
                && (after_dash.is_empty()
                    || !after_dash.bytes().all(|b| b.is_ascii_digit() || b == b'.')
                    || after_dash.starts_with('.')
                    || after_dash.ends_with('.')
                    || after_dash.bytes().filter(|&b| b == b'.').count() > 1
                    || !trimmed.parse::<f64>().is_ok_and(f64::is_finite))
            {
                return false;
            }
            true
        }
        serde_json::Value::Array(arr) => arr.iter().all(is_safe_value),
        serde_json::Value::Number(n) => n.as_f64().is_none_or(f64::is_finite),
        serde_json::Value::Bool(_) => true,
        serde_json::Value::Null | serde_json::Value::Object(_) => false,
    }
}

/// Returns the optimal CPU thread count based on physical cores.
#[must_use]
pub fn get_optimal_threads() -> String {
    std::thread::available_parallelism().map_or_else(
        |_| "4".to_owned(),
        |cores| {
            let logical = cores.get();
            let physical = std::cmp::max(1, logical / 2);
            physical.to_string()
        },
    )
}

/// Computes the GPU offload layers if delta syntax (e.g., `--4`) is provided.
///
/// Rejects negative numbers, `NaN`, `inf`, and unrecognized tokens by falling back to `default_val`.
#[must_use]
pub fn calculate_ngl(input_str: &str, default_val: &str, total_layers: Option<usize>) -> String {
    let trimmed = input_str.trim();
    if trimmed.is_empty() {
        return default_val.to_owned();
    }
    if let Some(stripped) = trimmed.strip_prefix("--") {
        if let Ok(delta) = stripped.parse::<usize>() {
            if let Some(layers) = total_layers {
                return layers.saturating_sub(delta).to_string();
            }
            return trimmed.to_owned();
        }
        return default_val.to_owned();
    }
    if trimmed.eq_ignore_ascii_case("auto") || trimmed.eq_ignore_ascii_case("all") {
        return trimmed.to_owned();
    }
    if trimmed.parse::<usize>().is_ok() {
        return trimmed.to_owned();
    }
    default_val.to_owned()
}

// --- TOML LOADERS ---

/// Restricted long CLI option keys that cannot be passed through to llama-server.
pub const RESTRICTED_LONG: &[&str] = &[
    "ctx-size",
    "total-layers",
    "n-gpu-layers",
    "kv-quant",
    "kv-unified",
    "cache-type-k",
    "cache-type-v",
    "cache-ram",
    "ngl",
    "threads",
    "ngld",
    "gpu-layers-draft",
    "draft",
    "draft-ngl",
    "draft-model",
    "spec-draft-ngl",
    "model-draft",
    "spec-draft-model",
    "spec-type",
    "spec-draft-max",
    "spec-draft-n-max",
    "spec-draft-p-min",
    "is-draft",
    "is-draft-only",
    "custom-name",
    "custom-names",
    "ui",
    "webui",
    "model",
    "chat-template-file",
    "mmproj",
    "mmproj-device",
    "jinja",
    "flash-attn",
    "version",
    "tools",
    "batch-size",
    "ubatch-size",
    "log-colors",
    "host",
    "port",
    "np",
    "parallel",
    "models-preset",
    "models-max",
    "models-autoload",
    "models-path",
    "props",
    "temp",
    "top-p",
    "top-k",
    "reasoning",
    "reasoning-format",
    "ctx-checkpoints",
    "checkpoint-min-step",
    "no-mmap",
    "log-verbosity",
    "verbosity",
    "lv",
    "min-p",
    "repeat-penalty",
    "repeat-last-n",
    "dry-multiplier",
    "dry-base",
    "dry-allowed-length",
    "dry-penalty-last-n",
    "dry-sequence-breaker",
    "reasoning-budget",
    "cache-prompt",
    "no-cache-prompt",
    "context-shift",
    "no-context-shift",
    "mlock",
    "load-mode",
    "spec-draft-n-ubatch",
    "spec-draft-sampling",
    "moe-cache-mib",
    "numa",
    "split-mode",
    "device",
    "api-key",
    "api-key-file",
    "llama-server",
    "server-path",
    "ssl-key-file",
    "ssl-cert-file",
    "tensor-split",
    "fit",
    "fit-on",
    "fitt",
    "variants",
    "variant-overrides",
    "is-default",
    "hidden",
    "is-hidden",
    "alias",
    "sleep-idle-seconds",
    "n-cpu-moe",
    "models-memory-margin",
    "models-dir",
    "theme",
    "theme-transparent",
    "reasoning-effort",
    "reasoning-preserve",
    "no-reasoning-preserve",
    "connect",
    "connect-code",
];

/// Alias for `RESTRICTED_LONG` option keys.
pub const RESTRICTED_KEYS: &[&str] = RESTRICTED_LONG;

const RESTRICTED_SHORT: &[&str] = &[
    "c", "ngl", "ngld", "t", "md", "m", "mm", "np", "b", "ub", "fa", "kvu", "h", "lv", "a", "lm",
    "ncmoe", "rea", "fit", "fitt",
];

fn invalid_key_reason(k: &str) -> Option<&'static str> {
    if k.is_empty() {
        Some("is empty")
    } else if k.trim() != k {
        Some("has leading or trailing whitespace")
    } else if k.starts_with('-') {
        Some("starts with a dash '-'")
    } else if k.contains('_') {
        Some("contains an underscore '_'")
    } else if k.contains('=') {
        Some("contains '='")
    } else if k.contains('[') || k.contains(']') {
        Some("contains '[' or ']'")
    } else if k.contains('.') {
        Some("contains '.'")
    } else if k.contains('"') || k.contains('\'') {
        Some("contains quotes")
    } else if k
        .chars()
        .any(|c| matches!(c, '\r' | '\n' | '\0') || c.is_control())
    {
        Some("contains control characters")
    } else {
        None
    }
}

/// Checks whether a TOML/INI option key is malformed or unsafe.
#[must_use]
pub fn is_invalid_key(key: &str) -> bool {
    invalid_key_reason(key).is_some()
}

/// Checks if a long option key is restricted.
#[must_use]
pub fn is_restricted_key(key: &str) -> bool {
    let trimmed = key.trim();
    RESTRICTED_LONG
        .iter()
        .any(|&restricted| restricted.eq_ignore_ascii_case(trimmed))
}

/// Checks if a short option key is restricted.
#[must_use]
pub fn is_restricted_short_key(key: &str) -> bool {
    let trimmed = key.trim();
    RESTRICTED_SHORT.contains(&trimmed)
}

/// Formats a key name to double-dash CLI option style.
#[must_use]
pub fn format_arg_name(key: &str) -> Option<String> {
    Some(format!("--{key}"))
}

/// Formats a key name to INI format.
#[must_use]
pub fn format_ini_key(key: &str) -> Option<String> {
    Some(key.to_owned())
}

/// Loads a TOML configuration silently, returning an empty `HashMap` on failure.
#[must_use]
pub fn load_toml_silent(path: &Path) -> HashMap<String, serde_json::Value> {
    if let Ok(contents) = std::fs::read_to_string(path)
        && let Ok(value) = toml::from_str::<toml::Value>(&contents)
    {
        return toml_to_json(value, false);
    }
    HashMap::new()
}

/// Loads a model configuration silently into a strongly-typed `ModelTomlConfig`, returning a default instance on failure.
#[must_use]
pub fn load_model_toml_silent(path: &Path) -> ModelTomlConfig {
    load_model_toml_with_status(path).0
}

/// Custom error enum representing orchestration and config errors in llama-herd.
#[derive(thiserror::Error, Debug)]
pub enum HerdError {
    /// An input/output operation failed.
    #[error("I/O error at {path}: {source}")]
    Io {
        /// The file path where the error occurred.
        path: PathBuf,
        /// The underlying I/O error source.
        source: std::io::Error,
    },
    /// A configuration file parsing error.
    #[error("TOML parsing error in {path}: {source}")]
    TomlParse {
        /// The file path where the error occurred.
        path: PathBuf,
        /// The underlying TOML deserialization error.
        source: toml::de::Error,
    },
}

/// Safely loads a TOML configuration from the filesystem, validating keys
/// and converting TOML values to generic JSON values.
///
/// # Errors
///
/// Returns a `HerdError` if the file cannot be opened, read, or if the TOML content is invalid.
pub fn load_toml_safe(path: &Path) -> Result<HashMap<String, serde_json::Value>, HerdError> {
    let contents = std::fs::read_to_string(path).map_err(|e| HerdError::Io {
        path: path.to_path_buf(),
        source: e,
    })?;

    let value = toml::from_str::<toml::Value>(&contents).map_err(|e| HerdError::TomlParse {
        path: path.to_path_buf(),
        source: e,
    })?;

    Ok(toml_to_json(value, true))
}

fn toml_to_json(toml: toml::Value, warn: bool) -> HashMap<String, serde_json::Value> {
    let mut map = HashMap::new();
    if let toml::Value::Table(table) = toml {
        for (k, v) in table {
            if let Some(reason) = invalid_key_reason(&k) {
                if warn {
                    println!("[!] Warning: Key '{k}' is invalid ({reason}) and was skipped.");
                }
                continue;
            }
            map.insert(k, convert_toml_val(v, warn));
        }
    }
    map
}

fn convert_toml_val(v: toml::Value, warn: bool) -> serde_json::Value {
    match v {
        toml::Value::String(s) => serde_json::Value::String(s),
        toml::Value::Integer(i) => serde_json::Value::Number(i.into()),
        toml::Value::Float(f) => serde_json::Number::from_f64(f)
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        toml::Value::Boolean(b) => serde_json::Value::Bool(b),
        toml::Value::Array(arr) => serde_json::Value::Array(
            arr.into_iter()
                .map(|item| convert_toml_val(item, warn))
                .collect(),
        ),
        toml::Value::Table(table) => {
            let mut map = serde_json::Map::new();
            for (k, v) in table {
                if let Some(reason) = invalid_key_reason(&k) {
                    if warn {
                        println!("[!] Warning: Key '{k}' is invalid ({reason}) and was skipped.");
                    }
                    continue;
                }
                map.insert(k, convert_toml_val(v, warn));
            }
            serde_json::Value::Object(map)
        }
        toml::Value::Datetime(_) => serde_json::Value::Null,
    }
}

// --- INI PARSING & MERGING ---

/// Parses a raw INI file string into nested section maps, merging duplicate section blocks.
#[must_use]
pub fn parse_settings_ini(content: &str) -> HashMap<String, HashMap<String, String>> {
    let mut sections: HashMap<String, HashMap<String, String>> = HashMap::new();
    let mut current_section: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }

        if line.starts_with('[') && line.ends_with(']') && line.len() >= 2 {
            let sec_name = line[1..line.len() - 1].trim();
            if sec_name.is_empty() {
                current_section = None;
            } else {
                let sec_owned = sec_name.to_owned();
                sections.entry(sec_owned.clone()).or_default();
                current_section = Some(sec_owned);
            }
        } else if let Some(ref sec_name) = current_section
            && let Some(pos) = line.find('=')
        {
            let key = line[..pos].trim();
            if !key.is_empty() {
                let value = line[pos + 1..].trim().to_owned();
                sections
                    .entry(sec_name.clone())
                    .or_default()
                    .insert(key.to_owned(), value);
            }
        }
    }

    sections
}

/// Loads and merges the preset-specific and global configurations from a preset INI file.
#[must_use]
pub fn load_settings_from_ini(
    preset_name: &str,
    preset_path: &Path,
) -> Option<HashMap<String, String>> {
    if !preset_path.exists() {
        return None;
    }
    if let Ok(content) = std::fs::read_to_string(preset_path) {
        let mut sections = parse_settings_ini(&content);

        let mut merged = HashMap::new();
        if let Some(global) = sections.remove("*") {
            merged.extend(global);
        }
        if let Some(preset) = sections.remove(preset_name) {
            merged.extend(preset);
            return Some(merged);
        }
    }
    None
}

fn is_contained_in_dir(path: &Path, dir: &Path) -> bool {
    if let (Ok(canon_dir), Ok(canon_path)) =
        (std::fs::canonicalize(dir), std::fs::canonicalize(path))
    {
        return canon_path.starts_with(&canon_dir);
    }
    !path.components().any(|c| matches!(c, Component::ParentDir)) && path.starts_with(dir)
}

fn safe_fallback_stem(selected_model: &Path) -> String {
    let raw = selected_model
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("model");
    let stripped =
        if raw.len() > 5 && raw.as_bytes()[raw.len() - 5..].eq_ignore_ascii_case(b".gguf") {
            &raw[..raw.len() - 5]
        } else {
            raw
        };
    let sanitized: String = stripped
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0'))
        .collect();
    if sanitized.is_empty() || sanitized == "." || sanitized == ".." {
        "model".to_owned()
    } else {
        sanitized
    }
}

/// Scans the models directory for configuration TOML files matching the chosen GGUF model name.
#[must_use]
pub fn discover_assets(selected_model: &Path, models_dir: &Path) -> ModelAssets {
    let stem = selected_model
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let mut toml_files = Vec::new();
    let mut jinja_files = Vec::new();

    if let Ok(entries) = std::fs::read_dir(models_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || !is_contained_in_dir(&path, models_dir) {
                continue;
            }
            if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                if ext.eq_ignore_ascii_case("toml") {
                    toml_files.push(path);
                } else if ext.eq_ignore_ascii_case("jinja") {
                    jinja_files.push(path);
                }
            }
        }
    }

    // Sort descending by length of file name
    toml_files.sort_by_key(|p| std::cmp::Reverse(p.file_name().unwrap_or_default().len()));
    jinja_files.sort_by_key(|p| std::cmp::Reverse(p.file_name().unwrap_or_default().len()));

    let mut config_data = HashMap::new();
    if !stem.is_empty() {
        for f in toml_files {
            let f_stem = f
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            if !f_stem.is_empty() && stem.starts_with(&f_stem) {
                config_data = load_toml_silent(&f);
                break;
            }
        }
    }

    let mut jinja_template = None;
    if !stem.is_empty() {
        for f in jinja_files {
            let f_stem = f
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            if !f_stem.is_empty() && stem.starts_with(&f_stem) {
                jinja_template = Some(f);
                break;
            }
        }
    }

    ModelAssets {
        config: config_data,
        jinja_template,
    }
}

/// Resolves the file path of the TOML configuration file corresponding to a selected model.
#[must_use]
pub fn resolve_toml_path(selected_model: &Path, models_dir: &Path) -> PathBuf {
    let stem = selected_model
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let mut toml_files = Vec::new();

    if let Ok(entries) = std::fs::read_dir(models_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || !is_contained_in_dir(&path, models_dir) {
                continue;
            }
            if let Some(ext) = path.extension().and_then(|s| s.to_str())
                && ext.eq_ignore_ascii_case("toml")
            {
                toml_files.push(path);
            }
        }
    }

    // Sort descending by length of file name
    toml_files.sort_by_key(|p| std::cmp::Reverse(p.file_name().unwrap_or_default().len()));

    if !stem.is_empty() {
        for f in toml_files {
            let f_stem = f
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            if !f_stem.is_empty() && stem.starts_with(&f_stem) {
                return f;
            }
        }
    }

    // Default fallback: exact model name with .toml extension contained inside models_dir
    let safe_stem = safe_fallback_stem(selected_model);
    models_dir.join(format!("{safe_stem}.toml"))
}

use std::cell::RefCell;

thread_local! {
    static LLAMA_HERD_DIR_OVERRIDE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static HOME_DIR_OVERRIDE: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Sets a thread-local override path for the llama-herd application directory.
/// Useful for isolating filesystem path resolution during integration testing.
pub fn set_llama_herd_dir_override(path: Option<PathBuf>) {
    LLAMA_HERD_DIR_OVERRIDE.with(|cell| {
        *cell.borrow_mut() = path;
    });
}

/// Sets a thread-local override path for the user's home directory.
/// Useful for isolating user home path checks during integration testing.
pub fn set_home_dir_override(path: Option<PathBuf>) {
    HOME_DIR_OVERRIDE.with(|cell| {
        *cell.borrow_mut() = path;
    });
}

/// Returns the path to the user's home directory.
#[must_use]
pub fn get_home_dir() -> Option<PathBuf> {
    if let Some(path) = HOME_DIR_OVERRIDE.with(|cell| cell.borrow().clone()) {
        return Some(path);
    }

    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .ok()
        .map(PathBuf::from)
}

/// Returns the configuration directory path for llama-herd.
#[must_use]
pub fn get_llama_herd_dir() -> PathBuf {
    if let Some(path) = LLAMA_HERD_DIR_OVERRIDE.with(|cell| cell.borrow().clone()) {
        return path;
    }
    if cfg!(target_os = "windows") {
        if let Ok(appdata) = std::env::var("APPDATA")
            && !appdata.trim().is_empty()
        {
            return PathBuf::from(appdata).join("llama-herd");
        }
    } else {
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
            && !xdg.trim().is_empty()
        {
            return PathBuf::from(xdg).join("llama-herd");
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home).join(".config").join("llama-herd");
        }
    }
    PathBuf::from(".")
}

static TMP_SAVE_SEQ: AtomicU64 = AtomicU64::new(0);

fn strip_nulls_for_toml(val: &serde_json::Value) -> Option<serde_json::Value> {
    match val {
        serde_json::Value::Null => None,
        serde_json::Value::Array(arr) => Some(serde_json::Value::Array(
            arr.iter().filter_map(strip_nulls_for_toml).collect(),
        )),
        serde_json::Value::Object(obj) => {
            let cleaned: serde_json::Map<String, serde_json::Value> = obj
                .iter()
                .filter_map(|(k, v)| strip_nulls_for_toml(v).map(|cv| (k.clone(), cv)))
                .collect();
            Some(serde_json::Value::Object(cleaned))
        }
        _ => Some(val.clone()),
    }
}

/// Saves the global configuration atomically and deterministically back to its TOML file.
///
/// # Errors
///
/// Returns an `std::io::Error` if the directory cannot be created, serialization fails, or the file cannot be written.
pub fn save_config<S: std::hash::BuildHasher>(
    path: &Path,
    config: &HashMap<String, serde_json::Value, S>,
) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }

    let sorted: BTreeMap<&str, serde_json::Value> = config
        .iter()
        .filter_map(|(k, v)| strip_nulls_for_toml(v).map(|cv| (k.as_str(), cv)))
        .collect();

    let toml_string = toml::to_string(&sorted)
        .map_err(|e| std::io::Error::other(format!("TOML serialization error: {e}")))?;

    let seq = TMP_SAVE_SEQ.fetch_add(1, Ordering::Relaxed);
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.toml");
    let tmp_name = format!(".{file_name}.{}.{seq}.tmp", std::process::id());
    let tmp_path = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(&tmp_name),
        _ => PathBuf::from(&tmp_name),
    };

    let write_res = (|| -> Result<(), std::io::Error> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(toml_string.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }

    if let Err(e) = std::fs::rename(&tmp_path, path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }

    Ok(())
}

/// Locates the llama-server executable path, checking both config and search paths.
#[must_use]
pub fn resolve_server_executable<S: std::hash::BuildHasher>(
    global_config: &HashMap<String, serde_json::Value, S>,
) -> Option<PathBuf> {
    // 1. Check config
    if let Some(s) = global_config
        .get("llama-herd")
        .and_then(|lh| lh.get("llama-server").or_else(|| lh.get("server-path")))
        .or_else(|| global_config.get("llama-server"))
        .or_else(|| global_config.get("server-path"))
        .and_then(|v| v.as_str())
    {
        let p = PathBuf::from(s);
        if p.is_file() {
            return Some(p);
        }
    }

    // 2. Search PATH
    let bin_name = if cfg!(target_os = "windows") {
        "llama-server.exe"
    } else {
        "llama-server"
    };

    if let Ok(paths) = std::env::var("PATH") {
        for path in std::env::split_paths(&paths) {
            let full_path = path.join(bin_name);
            if full_path.is_file() {
                return Some(full_path);
            }
        }
    }

    None
}

/// Resolves the models directory path.
#[must_use]
pub fn resolve_models_dir<S: std::hash::BuildHasher>(
    global_config: &HashMap<String, serde_json::Value, S>,
) -> Option<PathBuf> {
    // 1. Check config
    if let Some(s) = global_config
        .get("llama-herd")
        .and_then(|lh| lh.get("models-dir").or_else(|| lh.get("models-path")))
        .or_else(|| global_config.get("models-dir"))
        .or_else(|| global_config.get("models-path"))
        .and_then(|v| v.as_str())
    {
        let p = PathBuf::from(s);
        if p.is_dir() {
            return Some(p);
        }
    }

    // 2. Check current dir
    let local_models = PathBuf::from("models");
    if local_models.is_dir() {
        return Some(local_models);
    }

    None
}

/// Parsed command-line options for `llama-herd`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CliArgs {
    /// Whether to display CLI help and exit.
    pub show_help: bool,
    /// Whether to generate `models-preset.ini` and exit.
    pub generate_ini: bool,
    /// Whether to start Router Mode immediately upon entering the TUI.
    pub start_router: bool,
}

/// Parses command-line arguments into structured CLI flags.
#[must_use]
pub fn parse_cli_args(args: &[String]) -> CliArgs {
    let mut parsed = CliArgs::default();

    for arg in args.iter().skip(1) {
        if arg == "-h" || arg == "--help" {
            parsed.show_help = true;
        }
        if arg == "--ini" {
            parsed.generate_ini = true;
        }
        if arg == "--router" {
            parsed.start_router = true;
        }
    }

    parsed
}

/// Parses command-line arguments to check for help flag or ini-generation requests.
#[must_use]
pub fn parse_args(args: &[String]) -> (bool, bool) {
    let parsed = parse_cli_args(args);
    (parsed.show_help, parsed.generate_ini)
}

/// Helper function to retrieve a configuration value as a String from config hierarchy.
#[must_use]
pub fn get_global_config_string<S: std::hash::BuildHasher>(
    global_config: &HashMap<String, serde_json::Value, S>,
    key: &str,
    default_val: &str,
) -> String {
    let val = global_config
        .get("llama-server-long")
        .and_then(|obj| obj.get(key))
        .or_else(|| global_config.get("llama-herd").and_then(|obj| obj.get(key)))
        .or_else(|| global_config.get(key));

    match val {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        Some(serde_json::Value::Bool(b)) => {
            if *b {
                "true".to_owned()
            } else {
                "false".to_owned()
            }
        }
        _ => {
            if key == "load-mode" {
                let mlock = global_config
                    .get("llama-server-long")
                    .and_then(|obj| obj.get("mlock"))
                    .or_else(|| {
                        global_config
                            .get("llama-herd")
                            .and_then(|obj| obj.get("mlock"))
                    })
                    .or_else(|| global_config.get("mlock"))
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                let no_mmap = global_config
                    .get("llama-server-long")
                    .and_then(|obj| obj.get("no-mmap"))
                    .or_else(|| {
                        global_config
                            .get("llama-herd")
                            .and_then(|obj| obj.get("no-mmap"))
                    })
                    .or_else(|| global_config.get("no-mmap"))
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false);
                if let Some(resolved) = crate::launcher::resolve_load_mode(None, mlock, no_mmap) {
                    return resolved;
                }
            }
            default_val.to_owned()
        }
    }
}

/// Updates a configuration value in the global config nested maps.
pub fn update_global_config_value<S: std::hash::BuildHasher>(
    global_config: &mut HashMap<String, serde_json::Value, S>,
    key: &str,
    value: serde_json::Value,
) {
    if let Some(serde_json::Value::Object(long_obj)) = global_config.get_mut("llama-server-long")
        && long_obj.contains_key(key)
    {
        long_obj.insert(key.to_owned(), value);
        return;
    }

    if let Some(serde_json::Value::Object(lh_obj)) = global_config.get_mut("llama-herd")
        && lh_obj.contains_key(key)
    {
        lh_obj.insert(key.to_owned(), value);
        return;
    }

    global_config.insert(key.to_owned(), value);
}

/// Removes a configuration value from the global configuration nested maps.
pub fn remove_global_config_value<S: std::hash::BuildHasher>(
    global_config: &mut HashMap<String, serde_json::Value, S>,
    key: &str,
) {
    let mut remove_long = false;
    if let Some(serde_json::Value::Object(long_obj)) = global_config.get_mut("llama-server-long") {
        long_obj.remove(key);
        if long_obj.is_empty() {
            remove_long = true;
        }
    }
    if remove_long {
        global_config.remove("llama-server-long");
    }

    let mut remove_lh = false;
    if let Some(serde_json::Value::Object(lh_obj)) = global_config.get_mut("llama-herd") {
        lh_obj.remove(key);
        if lh_obj.is_empty() {
            remove_lh = true;
        }
    }
    if remove_lh {
        global_config.remove("llama-herd");
    }

    global_config.remove(key);
}

/// Finds files that are named similarly to the specified model inside the models directory.
#[must_use]
pub fn find_similar_config_files(model_path: &Path, models_dir: &Path) -> Vec<String> {
    let mut results = Vec::new();
    let stem = model_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if stem.is_empty() {
        return results;
    }

    // Determine prefix by taking first non-empty hyphenated/underscored parts
    let parts: Vec<&str> = stem.split(['-', '_']).filter(|p| !p.is_empty()).collect();
    let prefix = if parts.len() >= 2 {
        format!("{}-{}", parts[0], parts[1])
    } else if let Some(first) = parts.first() {
        (*first).to_owned()
    } else {
        String::new()
    };

    if let Ok(entries) = std::fs::read_dir(models_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() || !is_contained_in_dir(&path, models_dir) {
                continue;
            }
            if path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
                && let Some(name) = path.file_name().and_then(|s| s.to_str())
            {
                let name_lower = name.to_lowercase();
                let toml_stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if (!prefix.is_empty()
                    && (name_lower.starts_with(&prefix) || name_lower.contains(&prefix)))
                    || (!toml_stem.is_empty() && stem.starts_with(&toml_stem))
                {
                    results.push(name.to_owned());
                }
            }
        }
    }
    results.sort();
    results
}
