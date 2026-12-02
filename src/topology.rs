//! GPU topology discovery, driver parsing, and tensor split calculations.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Represents the GPU driver/subsystem framework.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DriverType {
    /// NVIDIA CUDA driver interface.
    Cuda,
    /// AMD `ROCm` driver interface.
    Rocm,
    /// Windows Display Driver Model interface.
    Wddm,
    /// Unknown or unsupported driver.
    Unknown,
}

/// Represents details of a scanned GPU device in the system topology.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct GpuDevice {
    /// Device index relative to driver/system enumeration.
    pub index: usize,
    /// Device product or model name.
    pub name: String,
    /// Total VRAM capacity in Megabytes (MiB).
    pub total_vram_mb: u64,
    /// Free/available VRAM capacity in Megabytes (MiB).
    pub free_vram_mb: u64,
    /// Detected driver framework type.
    pub driver_type: DriverType,
}

/// Represents a backend compute device reported by `llama-server --list-devices`
/// or mapped from system GPU topology.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ServerDevice {
    /// Backend device identifier (e.g. `"CUDA0"`, `"Vulkan0"`, `"ROCm1"`).
    pub id: String,
    /// Human-readable device product or adapter name.
    pub name: String,
    /// Total device VRAM in Megabytes (MiB), if reported.
    pub total_vram_mb: Option<u64>,
    /// Free/available device VRAM in Megabytes (MiB), if reported.
    pub free_vram_mb: Option<u64>,
}

impl ServerDevice {
    /// Formats a human-readable selector label: `"{id} — {name} ({total} MiB)"`
    /// when total VRAM is known, or `"{id} — {name}"` otherwise.
    #[must_use]
    pub fn display_label(&self) -> String {
        self.total_vram_mb.map_or_else(
            || format!("{} — {}", self.id, self.name),
            |total| format!("{} — {} ({total} MiB)", self.id, self.name),
        )
    }
}

/// Parses a string representation of VRAM capacity into Megabytes (MiB),
/// optionally using bytes as the default unit if no unit suffix is present.
///
/// Supported units (case-insensitive):
/// - `TiB`, `TB` -> converted to MiB (* 1024 * 1024)
/// - `GiB`, `GB` -> converted to MiB (* 1024)
/// - `MiB`, `MB` -> preserved as MiB
/// - `KiB`, `KB` -> converted to MiB (/ 1024)
/// - `B`, `Bytes` -> converted to MiB (/ (1024 * 1024))
///
/// If no unit suffix is present:
/// - If `default_is_bytes` is true: value is treated as bytes (/ (1024 * 1024)).
/// - If `default_is_bytes` is false: values > `100_000_000` are treated as bytes (/ (1024 * 1024)),
///   otherwise treated as MiB.
#[must_use]
pub fn parse_vram_with_unit(s: &str, default_is_bytes: bool) -> Option<u64> {
    let s_clean = s.trim().to_lowercase();
    if s_clean.is_empty() {
        return None;
    }

    let num_str: String = s_clean
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();

    let val = num_str.parse::<f64>().ok()?;
    if val < 0.0 || val.is_nan() || val.is_infinite() {
        return None;
    }

    let multiplier: f64 = if s_clean.contains("tib") || s_clean.contains("tb") {
        1024.0 * 1024.0
    } else if s_clean.contains("gib") || s_clean.contains("gb") {
        1024.0
    } else if s_clean.contains("mib") || s_clean.contains("mb") {
        1.0
    } else if s_clean.contains("kib") || s_clean.contains("kb") {
        1.0 / 1024.0
    } else if default_is_bytes
        || val > 100_000_000.0
        || s_clean.contains("bytes")
        || s_clean.contains("byte")
        || s_clean.ends_with('b')
        || s_clean.split_whitespace().any(|w| w == "b")
    {
        1.0 / (1024.0 * 1024.0)
    } else {
        1.0
    };

    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some((val * multiplier).round() as u64)
}

/// Parses a string representation of VRAM capacity into Megabytes (MiB).
///
/// See [`parse_vram_with_unit`] with `default_is_bytes = false`.
#[must_use]
pub fn parse_vram_mb(s: &str) -> Option<u64> {
    parse_vram_with_unit(s, false)
}

/// Parses CSV output from `nvidia-smi`.
///
/// Expects lines formatted as: `index, name, memory.total, memory.free`
#[must_use]
pub fn parse_nvidia_smi_output(output: &str) -> Vec<GpuDevice> {
    let mut devices = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split(',').collect();
        if parts.len() < 4 {
            continue;
        }
        let index_str = parts[0].trim();
        if index_str.to_lowercase().starts_with("index") {
            continue;
        }
        let Ok(index) = index_str.parse::<usize>() else {
            continue;
        };
        let name = parts[1].trim().to_owned();
        let total_vram_mb = parse_vram_mb(parts[2]).unwrap_or(0);
        let free_vram_mb = parse_vram_mb(parts[3]).unwrap_or(0);

        devices.push(GpuDevice {
            index,
            name,
            total_vram_mb,
            free_vram_mb,
            driver_type: DriverType::Cuda,
        });
    }
    devices
}

/// Parses CLI or CSV output from `rocm-smi`.
#[allow(
    clippy::too_many_lines,
    clippy::items_after_statements,
    clippy::manual_let_else,
    clippy::collapsible_if
)]
#[must_use]
pub fn parse_rocm_smi_output(output: &str) -> Vec<GpuDevice> {
    let mut csv_devices = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('=') {
            continue;
        }
        let parts: Vec<&str> = trimmed.split(',').collect();
        if parts.len() >= 4 {
            let index_str = parts[0].trim();
            if index_str.to_lowercase().starts_with("gpu")
                || index_str.to_lowercase().starts_with("index")
            {
                if index_str.parse::<usize>().is_err() {
                    continue;
                }
            }
            if let Ok(index) = index_str.parse::<usize>() {
                let name = parts[1].trim().to_owned();
                let total_vram_mb = parse_vram_with_unit(parts[2], true).unwrap_or(0);
                let free_vram_mb = parse_vram_with_unit(parts[3], true).unwrap_or(0);
                csv_devices.push(GpuDevice {
                    index,
                    name,
                    total_vram_mb,
                    free_vram_mb,
                    driver_type: DriverType::Rocm,
                });
            }
        }
    }

    if !csv_devices.is_empty() {
        return csv_devices;
    }

    struct RocmEntry {
        name: Option<String>,
        total: Option<u64>,
        free: Option<u64>,
        used: Option<u64>,
    }

    let mut map: HashMap<usize, RocmEntry> = HashMap::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('=') {
            continue;
        }

        let Some(colon_pos) = trimmed.find(':') else {
            continue;
        };
        let prefix = trimmed[..colon_pos].trim();
        let rest = trimmed[colon_pos + 1..].trim();

        let clean_prefix = prefix.replace(' ', "");
        let gpu_idx = if let Some(rest_prefix) = clean_prefix.strip_prefix("GPU[") {
            let Some(bracket_pos) = rest_prefix.find(']') else {
                continue;
            };
            let Ok(idx) = rest_prefix[..bracket_pos].trim().parse::<usize>() else {
                continue;
            };
            idx
        } else if let Some(rest_prefix) = clean_prefix.strip_prefix("card") {
            let Ok(idx) = rest_prefix.trim().parse::<usize>() else {
                continue;
            };
            idx
        } else if let Some(rest_prefix) = clean_prefix.strip_prefix('[') {
            let Some(bracket_pos) = rest_prefix.find(']') else {
                continue;
            };
            let Ok(idx) = rest_prefix[..bracket_pos].trim().parse::<usize>() else {
                continue;
            };
            idx
        } else {
            continue;
        };

        let entry = map.entry(gpu_idx).or_insert_with(|| RocmEntry {
            name: None,
            total: None,
            free: None,
            used: None,
        });

        if let Some(sub_colon) = rest.find(':') {
            let key = rest[..sub_colon].trim().to_lowercase();
            let val = rest[sub_colon + 1..].trim();

            if key.contains("device name") || (key.contains("card series") && entry.name.is_none())
            {
                entry.name = Some(val.to_owned());
            } else if key.contains("vram total memory") {
                entry.total = parse_vram_with_unit(val, true);
            } else if key.contains("vram total free") || key.contains("vram free") {
                entry.free = parse_vram_with_unit(val, true);
            } else if key.contains("vram total used") || key.contains("vram used") {
                entry.used = parse_vram_with_unit(val, true);
            }
        } else {
            let lower_rest = rest.to_lowercase();
            if lower_rest.contains("device name") || lower_rest.contains("card series") {
                let parts: Vec<&str> = rest.split_whitespace().collect();
                if parts.len() > 2 {
                    entry.name = Some(parts[2..].join(" "));
                }
            }
        }
    }

    let mut devices = Vec::new();
    let mut indices: Vec<usize> = map.keys().copied().collect();
    indices.sort_unstable();

    for idx in indices {
        if let Some(entry) = map.remove(&idx) {
            let total = entry.total.unwrap_or(0);
            let free = match (entry.free, entry.used) {
                (Some(f), _) => f,
                (None, Some(u)) => total.saturating_sub(u),
                (None, None) => total,
            };
            let name = entry.name.unwrap_or_else(|| format!("AMD GPU {idx}"));

            devices.push(GpuDevice {
                index: idx,
                name,
                total_vram_mb: total,
                free_vram_mb: free,
                driver_type: DriverType::Rocm,
            });
        }
    }

    devices
}

/// Checks if an adapter is a virtual or zero-VRAM display adapter that should be excluded.
fn is_virtual_or_ignored_adapter(name: &str, total_vram_mb: u64) -> bool {
    if total_vram_mb == 0 {
        return true;
    }
    let lower = name.to_lowercase();
    lower.contains("microsoft basic display")
        || lower.contains("remote display")
        || lower.contains("hyper-v")
        || lower.contains("virtual")
}

/// Parses Windows WDDM video controller information (from JSON, structured pipe `|`, CSV, or key-value format).
#[allow(
    clippy::too_many_lines,
    clippy::manual_let_else,
    clippy::collapsible_if
)]
#[must_use]
pub fn parse_wddm_output(output: &str) -> Vec<GpuDevice> {
    let mut devices = Vec::new();

    // 1. JSON parsing: array of objects or single object
    let trimmed_output = output.trim();
    if (trimmed_output.starts_with('[') && trimmed_output.ends_with(']'))
        || (trimmed_output.starts_with('{') && trimmed_output.ends_with('}'))
    {
        if let Ok(json_val) = serde_json::from_str::<serde_json::Value>(trimmed_output) {
            let entries = match json_val {
                serde_json::Value::Array(arr) => arr,
                obj @ serde_json::Value::Object(_) => vec![obj],
                _ => Vec::new(),
            };

            for entry in entries {
                if let serde_json::Value::Object(map) = entry {
                    let name = map
                        .get("DriverDesc")
                        .or_else(|| map.get("Name"))
                        .or_else(|| map.get("name"))
                        .or_else(|| map.get("caption"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();

                    let vram_raw = map
                        .get("qwMemorySize")
                        .or_else(|| map.get("HardwareInformation.qwMemorySize"))
                        .or_else(|| map.get("AdapterRAM"))
                        .or_else(|| map.get("adapter_ram"));

                    let total_mb = match vram_raw {
                        Some(serde_json::Value::Number(n)) => n.as_u64().map_or(0, |u| {
                            parse_vram_with_unit(&u.to_string(), true).unwrap_or(0)
                        }),
                        Some(serde_json::Value::String(s)) => {
                            parse_vram_with_unit(s, true).unwrap_or(0)
                        }
                        _ => 0,
                    };

                    if !name.is_empty() && !is_virtual_or_ignored_adapter(name, total_mb) {
                        devices.push(GpuDevice {
                            index: devices.len(),
                            name: name.to_owned(),
                            total_vram_mb: total_mb,
                            free_vram_mb: total_mb,
                            driver_type: DriverType::Wddm,
                        });
                    }
                }
            }
            if !devices.is_empty() {
                return devices;
            }
        }
    }

    // 2. Structured lines: check if lines contain '|'
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        if let Some((name_part, vram_part)) = trimmed.split_once('|') {
            let name = name_part.trim();
            if name.is_empty()
                || name.eq_ignore_ascii_case("name")
                || name.eq_ignore_ascii_case("driverdesc")
            {
                continue;
            }
            let total = parse_vram_with_unit(vram_part.trim(), true).unwrap_or(0);
            if !is_virtual_or_ignored_adapter(name, total) {
                devices.push(GpuDevice {
                    index: devices.len(),
                    name: name.to_owned(),
                    total_vram_mb: total,
                    free_vram_mb: total,
                    driver_type: DriverType::Wddm,
                });
            }
        }
    }

    if !devices.is_empty() {
        return devices;
    }

    // 3. CSV parsing
    let mut auto_idx = 0;
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        let parts: Vec<String> = if trimmed.contains('"') {
            let mut items = Vec::new();
            let mut current = String::new();
            let mut in_quotes = false;
            for c in trimmed.chars() {
                if c == '"' {
                    in_quotes = !in_quotes;
                } else if c == ',' && !in_quotes {
                    items.push(current.trim().to_owned());
                    current.clear();
                } else {
                    current.push(c);
                }
            }
            items.push(current.trim().to_owned());
            items
        } else {
            trimmed.split(',').map(|s| s.trim().to_owned()).collect()
        };

        if parts.len() >= 3 {
            let index_str = &parts[0];
            if index_str.to_lowercase().starts_with("name") {
                continue;
            }
            if let Ok(_index) = index_str.parse::<usize>() {
                let name = parts[1].clone();
                let total = parse_vram_with_unit(&parts[2], true).unwrap_or(0);
                if !is_virtual_or_ignored_adapter(&name, total) {
                    devices.push(GpuDevice {
                        index: auto_idx,
                        name,
                        total_vram_mb: total,
                        free_vram_mb: total,
                        driver_type: DriverType::Wddm,
                    });
                    auto_idx += 1;
                }
            } else {
                let name = parts[0].clone();
                let total = parse_vram_with_unit(&parts[1], true).unwrap_or(0);
                let free = parse_vram_with_unit(&parts[2], true).unwrap_or(total);
                if !is_virtual_or_ignored_adapter(&name, total) {
                    devices.push(GpuDevice {
                        index: auto_idx,
                        name,
                        total_vram_mb: total,
                        free_vram_mb: free,
                        driver_type: DriverType::Wddm,
                    });
                    auto_idx += 1;
                }
            }
        } else if parts.len() == 2 {
            let name = parts[0].clone();
            let total = parse_vram_with_unit(&parts[1], true).unwrap_or(0);
            if !name.is_empty()
                && !name.to_lowercase().contains("name")
                && !is_virtual_or_ignored_adapter(&name, total)
            {
                devices.push(GpuDevice {
                    index: auto_idx,
                    name,
                    total_vram_mb: total,
                    free_vram_mb: total,
                    driver_type: DriverType::Wddm,
                });
                auto_idx += 1;
            }
        }
    }

    if !devices.is_empty() {
        return devices;
    }

    // 4. Key-Value parsing
    let mut current_name: Option<String> = None;
    let mut current_ram: Option<u64> = None;
    let mut kv_idx = 0;

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            if let Some(name) = current_name.take() {
                let total = current_ram.take().unwrap_or(0);
                if !is_virtual_or_ignored_adapter(&name, total) {
                    devices.push(GpuDevice {
                        index: kv_idx,
                        name,
                        total_vram_mb: total,
                        free_vram_mb: total,
                        driver_type: DriverType::Wddm,
                    });
                    kv_idx += 1;
                }
            }
            continue;
        }

        if let Some((key, val)) = trimmed.split_once(':') {
            let k = key.trim().to_lowercase();
            let v = val.trim();
            if k == "name" || k == "caption" {
                if let Some(name) = current_name.take() {
                    let total = current_ram.take().unwrap_or(0);
                    if !is_virtual_or_ignored_adapter(&name, total) {
                        devices.push(GpuDevice {
                            index: kv_idx,
                            name,
                            total_vram_mb: total,
                            free_vram_mb: total,
                            driver_type: DriverType::Wddm,
                        });
                        kv_idx += 1;
                    }
                }
                current_name = Some(v.to_owned());
            } else if k == "adapterram" || k == "dedicatedvideomemory" || k == "qwmemorysize" {
                current_ram = parse_vram_with_unit(v, true);
            }
        }
    }

    if let Some(name) = current_name {
        let total = current_ram.unwrap_or(0);
        if !is_virtual_or_ignored_adapter(&name, total) {
            devices.push(GpuDevice {
                index: kv_idx,
                name,
                total_vram_mb: total,
                free_vram_mb: total,
                driver_type: DriverType::Wddm,
            });
        }
    }

    devices
}

struct CachedTopology {
    devices: Vec<GpuDevice>,
    cached_at: Instant,
}

static TOPOLOGY_CACHE: Mutex<Option<CachedTopology>> = Mutex::new(None);
const TOPOLOGY_CACHE_TTL: Duration = Duration::from_secs(30);

/// Scans the system GPU topology directly without cache query.
///
/// Hardware probes queried in order:
/// 1. `nvidia-smi`
/// 2. `rocm-smi` (`["--showid", "--showmeminfo", "vram"]`)
/// 3. Windows WDDM 64-bit registry (`qwMemorySize` with CIM fallback)
/// 4. Fallback (empty `Vec`)
#[must_use]
pub fn scan_gpu_topology_uncached() -> Vec<GpuDevice> {
    #[cfg(target_os = "windows")]
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut nvidia_cmd = std::process::Command::new("nvidia-smi");
    nvidia_cmd.args([
        "--query-gpu=index,name,memory.total,memory.free",
        "--format=csv,noheader,nounits",
    ]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        nvidia_cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if let Ok(output) = nvidia_cmd.output()
        && output.status.success()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let devices = parse_nvidia_smi_output(&stdout);
        if !devices.is_empty() {
            return devices;
        }
    }

    let mut rocm_cmd = std::process::Command::new("rocm-smi");
    rocm_cmd.args(["--showid", "--showmeminfo", "vram"]);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        rocm_cmd.creation_flags(CREATE_NO_WINDOW);
    }
    if let Ok(output) = rocm_cmd.output()
        && output.status.success()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let devices = parse_rocm_smi_output(&stdout);
        if !devices.is_empty() {
            return devices;
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;

        // 1. Try 64-bit registry query for qwMemorySize
        let mut reg_cmd = std::process::Command::new("powershell");
        reg_cmd.args([
            "-NoProfile",
            "-Command",
            "Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Control\\Class\\{4d36e968-e325-11ce-bfc1-08002be10318}\\000*' -ErrorAction SilentlyContinue | Where-Object { $_.DriverDesc } | ForEach-Object { $mem = $_.'HardwareInformation.qwMemorySize'; if (-not $mem) { $mem = $_.qwMemorySize }; if (-not $mem) { $mem = 0 }; \"$($_.DriverDesc)|$mem\" }",
        ]);
        reg_cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(output) = reg_cmd.output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let devices = parse_wddm_output(&stdout);
            if !devices.is_empty() {
                return devices;
            }
        }

        // 2. Fallback to Win32_VideoController
        let mut cim_cmd = std::process::Command::new("powershell");
        cim_cmd.args([
            "-NoProfile",
            "-Command",
            "Get-CimInstance Win32_VideoController | Select-Object Name, AdapterRAM | ConvertTo-Csv -NoTypeInformation",
        ]);
        cim_cmd.creation_flags(CREATE_NO_WINDOW);
        if let Ok(output) = cim_cmd.output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let devices = parse_wddm_output(&stdout);
            if !devices.is_empty() {
                return devices;
            }
        }
    }

    Vec::new()
}

/// Scans the system GPU topology, caching the result for 30 seconds to prevent
/// spawning redundant driver CLI processes.
#[must_use]
pub fn scan_gpu_topology() -> Vec<GpuDevice> {
    if let Ok(guard) = TOPOLOGY_CACHE.lock()
        && let Some(ref entry) = *guard
        && entry.cached_at.elapsed() < TOPOLOGY_CACHE_TTL
    {
        return entry.devices.clone();
    }

    let fresh = scan_gpu_topology_uncached();

    if let Ok(mut guard) = TOPOLOGY_CACHE.lock() {
        *guard = Some(CachedTopology {
            devices: fresh.clone(),
            cached_at: Instant::now(),
        });
    }

    fresh
}

fn is_valid_server_device_id(id: &str) -> bool {
    !id.is_empty()
        && id != "Available"
        && !id.starts_with("ggml_")
        && !id.starts_with("load_")
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && id.as_bytes().last().is_some_and(u8::is_ascii_digit)
}

fn parse_vram_suffix(inside: &str) -> Option<(Option<u64>, Option<u64>)> {
    if let Some((total_part, free_part)) = inside.split_once(',') {
        let total = parse_vram_mb(total_part)?;
        let free_trimmed = free_part.trim();
        let free_clean = if free_trimmed.to_ascii_lowercase().ends_with("free") {
            free_trimmed[..free_trimmed.len() - 4].trim()
        } else {
            free_trimmed
        };
        let free = parse_vram_mb(free_clean);
        Some((Some(total), free))
    } else {
        let total = parse_vram_mb(inside)?;
        Some((Some(total), None))
    }
}

fn parse_device_name_and_vram(rest: &str) -> (String, Option<u64>, Option<u64>) {
    if let Some(without_close) = rest.strip_suffix(')')
        && let Some(open_idx) = without_close.rfind('(')
    {
        let candidate_name = without_close[..open_idx].trim();
        let inside = &without_close[open_idx + 1..];
        if !candidate_name.is_empty()
            && let Some((total, free)) = parse_vram_suffix(inside)
        {
            return (candidate_name.to_owned(), total, free);
        }
    }
    (rest.to_owned(), None, None)
}

/// Parses stdout/stderr output from `llama-server --list-devices` into [`ServerDevice`] entries.
#[must_use]
pub fn parse_list_devices_output(output: &str) -> Vec<ServerDevice> {
    let mut devices = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        let Some((raw_id, raw_rest)) = trimmed.split_once(':') else {
            continue;
        };
        let id = raw_id.trim();
        if !is_valid_server_device_id(id) {
            continue;
        }
        let rest = raw_rest.trim();
        if rest.is_empty() {
            continue;
        }
        let (name, total_vram_mb, free_vram_mb) = parse_device_name_and_vram(rest);
        devices.push(ServerDevice {
            id: id.to_owned(),
            name,
            total_vram_mb,
            free_vram_mb,
        });
    }
    devices
}

/// Converts hardware [`GpuDevice`] topology entries into [`ServerDevice`] entries
/// using `llama-server` backend identifier prefixes (`CUDA`, `ROCm`, `Vulkan`).
#[must_use]
pub fn convert_gpu_topology_to_server_devices(gpus: &[GpuDevice]) -> Vec<ServerDevice> {
    gpus.iter()
        .map(|gpu| {
            let prefix = match gpu.driver_type {
                DriverType::Cuda => "CUDA",
                DriverType::Rocm => "ROCm",
                DriverType::Wddm | DriverType::Unknown => "Vulkan",
            };
            ServerDevice {
                id: format!("{prefix}{}", gpu.index),
                name: gpu.name.clone(),
                total_vram_mb: Some(gpu.total_vram_mb),
                free_vram_mb: Some(gpu.free_vram_mb),
            }
        })
        .collect()
}

struct CachedServerDevices {
    server_exe: std::path::PathBuf,
    devices: Vec<ServerDevice>,
    cached_at: Instant,
}

static SERVER_DEVICES_CACHE: Mutex<Option<CachedServerDevices>> = Mutex::new(None);
const SERVER_DEVICES_CACHE_TTL: Duration = Duration::from_secs(30);

/// Probes `llama-server --list-devices` directly without querying the cache,
/// falling back to [`convert_gpu_topology_to_server_devices`] if probing fails
/// or returns no devices.
#[must_use]
pub fn scan_server_devices_uncached(server_exe: &std::path::Path) -> Vec<ServerDevice> {
    if !server_exe.as_os_str().is_empty() {
        let mut cmd = std::process::Command::new(server_exe);
        cmd.arg("--list-devices");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        if let Ok(output) = cmd.output() {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let combined = format!("{stdout}\n{stderr}");
            let parsed = parse_list_devices_output(&combined);
            if !parsed.is_empty() {
                return parsed;
            }
        }
    }

    convert_gpu_topology_to_server_devices(&scan_gpu_topology())
}

/// Probes `llama-server --list-devices` with a 30-second TTL cache keyed by `server_exe`,
/// falling back to hardware GPU topology conversion when probing fails or returns no devices.
#[must_use]
pub fn scan_server_devices(server_exe: &std::path::Path) -> Vec<ServerDevice> {
    if let Ok(guard) = SERVER_DEVICES_CACHE.lock()
        && let Some(ref entry) = *guard
        && entry.server_exe == server_exe
        && entry.cached_at.elapsed() < SERVER_DEVICES_CACHE_TTL
    {
        return entry.devices.clone();
    }

    let fresh = scan_server_devices_uncached(server_exe);

    if let Ok(mut guard) = SERVER_DEVICES_CACHE.lock() {
        *guard = Some(CachedServerDevices {
            server_exe: server_exe.to_path_buf(),
            devices: fresh.clone(),
            cached_at: Instant::now(),
        });
    }

    fresh
}

/// Clears the cached `llama-server --list-devices` discovery results.
pub fn invalidate_server_devices_cache() {
    if let Ok(mut guard) = SERVER_DEVICES_CACHE.lock() {
        *guard = None;
    }
}

/// Formats a relative tensor split weight ratio cleanly.
/// Exact integer multiples are formatted without decimals (e.g. `"1"`, `"2"`).
/// Fractional ratios are preserved with up to 2 decimal places (e.g. `"1.5"` for 24GB + 16GB).
fn format_split_weight(ratio: f64) -> String {
    let rounded = ratio.round();
    if (ratio - rounded).abs() < 0.01 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let int_val = (rounded as u64).max(1);
        format!("{int_val}")
    } else {
        let s = format!("{ratio:.2}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        trimmed.to_owned()
    }
}

/// Calculates the multi-GPU tensor split ratio string based on effective VRAM and headroom percentage.
///
/// Filters out virtual and zero-VRAM adapters. If fewer than 2 GPUs with positive VRAM remain, returns `None`.
/// Fractional ratios are preserved (e.g. 24 GB + 16 GB produces `"1.5,1"`).
#[allow(clippy::cast_precision_loss)]
#[must_use]
pub fn calculate_tensor_split(gpus: &[GpuDevice], headroom_pct: f64) -> Option<String> {
    let active_gpus: Vec<&GpuDevice> = gpus.iter().filter(|g| g.total_vram_mb > 0).collect();
    if active_gpus.len() < 2 {
        return None;
    }

    let headroom = if headroom_pct <= 0.0 || headroom_pct >= 1.0 || headroom_pct.is_nan() {
        0.12
    } else {
        headroom_pct.clamp(0.05, 0.25)
    };

    let effective_vrams: Vec<f64> = active_gpus
        .iter()
        .map(|g| (g.total_vram_mb as f64) * (1.0 - headroom))
        .collect();

    let min_vram = effective_vrams
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min);
    if min_vram <= 0.0 || min_vram.is_infinite() {
        return None;
    }

    let weights: Vec<String> = effective_vrams
        .iter()
        .map(|&vram| format_split_weight(vram / min_vram))
        .collect();

    Some(weights.join(","))
}
