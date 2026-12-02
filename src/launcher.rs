use crate::config::{ModelAssets, UserSettings};
pub use crate::tui::logs::SupervisorConfig;
use std::collections::HashMap;
use std::path::Path;

use std::sync::{LazyLock, Mutex};

static PIDS_FILE_LOCK: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));

fn lock_pids_mutex() -> std::sync::MutexGuard<'static, ()> {
    PIDS_FILE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn acquire_pids_file_lock(pids_path: &Path) -> std::io::Result<std::fs::File> {
    if let Some(parent) = pids_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let lock_path = pids_path.with_extension("lock");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)?;
    file.lock()?;
    Ok(file)
}

fn write_pids_atomic(pids_path: &Path, lines: &[String]) -> std::io::Result<()> {
    if let Some(parent) = pids_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let content = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    };
    let file_stem = pids_path
        .file_name()
        .and_then(|f| f.to_str())
        .unwrap_or("active_pids.txt");
    let temp_file_name = format!("{file_stem}.tmp.{}", std::process::id());
    let temp_path = pids_path.with_file_name(temp_file_name);
    std::fs::write(&temp_path, content.as_bytes())?;
    std::fs::rename(&temp_path, pids_path)?;
    Ok(())
}

/// Helper exposed for testing atomic PID file writes with locks.
///
/// # Errors
///
/// Returns an [`std::io::Error`] if the file lock cannot be acquired or file write fails.
#[doc(hidden)]
pub fn write_pids_lines_for_test(pids_path: &Path, lines: &[String]) -> std::io::Result<()> {
    let _guard = lock_pids_mutex();
    let _file_lock = acquire_pids_file_lock(pids_path)?;
    write_pids_atomic(pids_path, lines)
}

/// Appends a new owner:server PID entry to the specified active PIDs file.
///
/// # Errors
///
/// Returns an [`std::io::Error`] if the file lock cannot be acquired or file I/O fails.
pub fn append_pid_to_file(pids_path: &Path, owner_pid: u32, child_pid: u32) -> std::io::Result<()> {
    let _guard = lock_pids_mutex();
    let _file_lock = acquire_pids_file_lock(pids_path)?;
    let mut lines = Vec::new();
    if pids_path.exists() {
        let content = std::fs::read_to_string(pids_path)?;
        for line in content.lines() {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                lines.push(trimmed.to_owned());
            }
        }
    }
    lines.push(format!("{owner_pid}:{child_pid}"));
    write_pids_atomic(pids_path, &lines)
}

/// Removes all entries matching `child_pid` from the specified active PIDs file.
///
/// # Errors
///
/// Returns an [`std::io::Error`] if the file lock cannot be acquired or file I/O fails.
pub fn remove_pid_from_file(pids_path: &Path, child_pid: u32) -> std::io::Result<()> {
    let _guard = lock_pids_mutex();
    let _file_lock = acquire_pids_file_lock(pids_path)?;
    if !pids_path.exists() {
        return Ok(());
    }
    let content = std::fs::read_to_string(pids_path)?;
    let mut new_lines = Vec::new();
    for line in content.lines() {
        if let Some((_owner, server_pid)) = parse_pid_entry(line)
            && server_pid != child_pid
        {
            new_lines.push(line.trim().to_owned());
        }
    }
    if new_lines.is_empty() {
        if pids_path.exists() {
            let _ = std::fs::remove_file(pids_path);
        }
        Ok(())
    } else {
        write_pids_atomic(pids_path, &new_lines)
    }
}

/// Parses a line from `active_pids.txt` into an optional owner PID and server PID.
fn parse_pid_entry(line: &str) -> Option<(Option<u32>, u32)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some((owner_str, server_str)) = trimmed.split_once(':') {
        let owner = owner_str.trim().parse::<u32>().ok();
        let server = server_str.trim().parse::<u32>().ok()?;
        Some((owner, server))
    } else {
        let server = trimmed.parse::<u32>().ok()?;
        Some((None, server))
    }
}

/// Appends a new server subprocess PID to the active PIDs tracking file.
pub fn add_active_pid(pid: u32) {
    let lh_dir = crate::config::get_llama_herd_dir();
    let pids_file = lh_dir.join("active_pids.txt");
    let owner_pid = std::process::id();
    let _ = append_pid_to_file(&pids_file, owner_pid, pid);
}

/// Removes a server subprocess PID from the active PIDs tracking file.
pub fn remove_active_pid(pid: u32) {
    let pids_file = crate::config::get_llama_herd_dir().join("active_pids.txt");
    let _ = remove_pid_from_file(&pids_file, pid);
}

/// Checks whether a process with the given PID is alive and its process name
/// matches any of the given expected fragments.
///
/// If `expected_fragments` is empty, returns `true` if the process exists.
#[must_use]
pub fn is_expected_process_alive(pid: u32, expected_fragments: &[&str]) -> bool {
    if pid <= 1 {
        return false;
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("tasklist");
        cmd.args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"]);
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let output = match cmd.output() {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
            _ => return false,
        };

        if output.contains("No tasks are running") || output.trim().is_empty() {
            return false;
        }

        for line in output.lines() {
            let trimmed = line.trim();
            if !trimmed.starts_with('"') {
                continue;
            }
            let image_name = trimmed
                .strip_prefix('"')
                .and_then(|s| s.split('"').next())
                .unwrap_or("");
            if image_name.is_empty() {
                continue;
            }
            if expected_fragments.is_empty() {
                return true;
            }
            let lower_name = image_name.to_lowercase();
            if expected_fragments
                .iter()
                .any(|frag| lower_name.contains(&frag.to_lowercase()))
            {
                return true;
            }
        }
        false
    }

    #[cfg(not(target_os = "windows"))]
    {
        let comm_path = format!("/proc/{pid}/comm");
        let cmdline_path = format!("/proc/{pid}/cmdline");

        let mut combined = String::new();
        if let Ok(comm) = std::fs::read_to_string(&comm_path) {
            combined.push_str(&comm);
            combined.push(' ');
        }
        if let Ok(cmdline) = std::fs::read(&cmdline_path) {
            let s = String::from_utf8_lossy(&cmdline).replace('\0', " ");
            combined.push_str(&s);
        }

        if !combined.is_empty() {
            if expected_fragments.is_empty() {
                return true;
            }
            let lower = combined.to_lowercase();
            return expected_fragments
                .iter()
                .any(|frag| lower.contains(&frag.to_lowercase()));
        }

        let mut cmd = std::process::Command::new("ps");
        cmd.args(["-p", &pid.to_string(), "-o", "comm="]);
        if let Ok(output) = cmd.output()
            && output.status.success()
        {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let trimmed = stdout.trim();
            if trimmed.is_empty() {
                return false;
            }
            if expected_fragments.is_empty() {
                return true;
            }
            let lower = trimmed.to_lowercase();
            return expected_fragments
                .iter()
                .any(|frag| lower.contains(&frag.to_lowercase()));
        }
        false
    }
}

/// Terminates a process and all of its descendants recursively across Windows and Unix platforms.
#[allow(unused_variables)]
pub fn terminate_process_tree(pid: u32) {
    if pid <= 1 || pid == std::process::id() {
        return;
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        let mut cmd = std::process::Command::new("taskkill");
        cmd.args(["/F", "/PID", &pid.to_string(), "/T"]);
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        let _ = cmd.output();
    }
    #[cfg(not(target_os = "windows"))]
    {
        use sysinfo::{Pid, ProcessesToUpdate, RefreshKind, System};
        let root_pid = Pid::from_u32(pid);
        let mut targets_to_kill = Vec::new();

        if let Ok(mut sys) = System::new_with_specifics(RefreshKind::nothing()) {
            sys.refresh_processes(ProcessesToUpdate::All, true);
            let mut descendants = Vec::new();
            let mut queue = vec![root_pid];

            while let Some(parent) = queue.pop() {
                for (p_pid, p_proc) in sys.processes() {
                    if p_proc.parent() == Some(parent) && !descendants.contains(p_pid) {
                        descendants.push(*p_pid);
                        queue.push(*p_pid);
                    }
                }
            }

            for desc_pid in descendants.iter().rev() {
                targets_to_kill.push(desc_pid.as_u32());
            }
        }
        targets_to_kill.push(pid);

        // Send SIGTERM bottom-up
        for &target in &targets_to_kill {
            let _ = std::process::Command::new("kill")
                .args(["-15", &target.to_string()])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }

        // Wait briefly (up to ~150 ms via kill -0 polling)
        let start = std::time::Instant::now();
        let max_wait = std::time::Duration::from_millis(150);
        let sleep_step = std::time::Duration::from_millis(10);

        while start.elapsed() < max_wait {
            let any_alive = targets_to_kill.iter().any(|&target| {
                std::process::Command::new("kill")
                    .args(["-0", &target.to_string()])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            });
            if !any_alive {
                break;
            }
            std::thread::sleep(sleep_step);
        }

        // Send SIGKILL to remaining survivors bottom-up
        for &target in &targets_to_kill {
            let is_alive = std::process::Command::new("kill")
                .args(["-0", &target.to_string()])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if is_alive {
                let _ = std::process::Command::new("kill")
                    .args(["-9", &target.to_string()])
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        }
    }
}

/// Terminates any stray or active servers tracked in the active PIDs file.
///
/// Preserves active servers owned by other currently running `LlamaHerd` instances,
/// while cleaning up orphaned servers whose owner instances have terminated.
pub fn kill_existing_servers() {
    let pids_file = crate::config::get_llama_herd_dir().join("active_pids.txt");
    let _guard = lock_pids_mutex();
    let Ok(_file_lock) = acquire_pids_file_lock(&pids_file) else {
        return;
    };
    if !pids_file.exists() {
        return;
    }
    if let Ok(content) = std::fs::read_to_string(&pids_file) {
        let current_pid = std::process::id();
        let entries: Vec<(Option<u32>, u32)> =
            content.lines().filter_map(parse_pid_entry).collect();

        if entries.is_empty() {
            let _ = std::fs::remove_file(&pids_file);
            return;
        }

        let mut retained_lines = Vec::new();

        for (owner_opt, server_pid) in entries {
            let should_terminate = match owner_opt {
                None => true,
                Some(owner) if owner == current_pid => true,
                Some(owner) => {
                    let owner_is_llama_herd = is_expected_process_alive(owner, &["llama-herd"]);
                    if owner_is_llama_herd {
                        retained_lines.push(format!("{owner}:{server_pid}"));
                        false
                    } else {
                        true
                    }
                }
            };

            if should_terminate && is_expected_process_alive(server_pid, &["llama-server", "llama"])
            {
                terminate_process_tree(server_pid);
            }
        }

        if retained_lines.is_empty() {
            let _ = std::fs::remove_file(&pids_file);
        } else {
            let _ = write_pids_atomic(&pids_file, &retained_lines);
        }
    }
}

static BUILD_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)(?:\bbuild[:=\s]+b?|\(b)(\d+)\b").expect("invalid build regex")
});

/// Parses the raw output from `llama-server --version` or `llama-cli --version` to extract the version and build number.
///
/// If both semver and build number are present (e.g. `"version: 0.4.0-dev (build 10894, commit d344123fe)"`),
/// formats as `"0.4.0-dev b10894"`. If only build number is present (e.g. `"version: 4567"`), formats as `"b4567"`.
///
/// # Panics
///
/// Panics if the internal regex pattern fails to compile.
#[must_use]
pub fn parse_server_version(raw: &str) -> String {
    for line in raw.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }

        let is_version_line = line.starts_with("version:")
            || line.starts_with("llama version")
            || line.contains("build =");

        if is_version_line {
            let build_num = BUILD_RE
                .captures(line)
                .and_then(|caps| caps.get(1))
                .map(|m| format!("b{}", m.as_str()));

            // Extract the first token after "version:" or "llama version"
            let rest = line
                .strip_prefix("version:")
                .or_else(|| line.strip_prefix("llama version"))
                .unwrap_or("")
                .trim();

            let token = rest
                .split_whitespace()
                .next()
                .map(|t| t.trim_matches(|c: char| !c.is_alphanumeric() && c != '.' && c != '-'))
                .filter(|t| !t.is_empty());

            match (token, build_num) {
                (Some(ver), Some(build)) => {
                    // If the first token is already just the build number (e.g. "4567" or "b10894"),
                    // don't duplicate it.
                    if ver.chars().all(|c| c.is_ascii_digit())
                        || (ver.starts_with(['b', 'B'])
                            && ver.len() > 1
                            && ver[1..].chars().all(|c| c.is_ascii_digit()))
                    {
                        return build;
                    }
                    let clean_ver = ver.strip_prefix(['v', 'V']).unwrap_or(ver);
                    return format!("{clean_ver} {build}");
                }
                (Some(ver), None) => {
                    if ver.chars().all(|c| c.is_ascii_digit()) {
                        return format!("b{ver}");
                    }
                    if ver.starts_with(['b', 'B'])
                        && ver.len() > 1
                        && ver[1..].chars().all(|c| c.is_ascii_digit())
                    {
                        return ver.to_lowercase();
                    }
                    let clean_ver = ver.strip_prefix(['v', 'V']).unwrap_or(ver);
                    return clean_ver.to_owned();
                }
                (None, Some(build)) => return build,
                (None, None) => {}
            }
        }
    }

    // Global scan for build number across any line if not found in a specific version line
    if let Some(caps) = BUILD_RE.captures(raw)
        && let Some(m) = caps.get(1)
    {
        return format!("b{}", m.as_str());
    }

    // Fallback: take the first 20 chars of the first non-empty line
    if let Some(first_line) = raw.lines().find(|l| !l.trim().is_empty()) {
        let truncated: String = first_line.trim().chars().take(20).collect();
        return truncated;
    }

    "Unknown".to_owned()
}

/// Checks the server version by running the executable with the `--version` flag.
#[must_use]
pub fn get_server_version(executable_path: &Path) -> String {
    #[cfg(windows)]
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let mut cmd = Command::new(executable_path);
    cmd.arg("--version");
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    if let Ok(output) = cmd.output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let combined = format!("{stdout}\n{stderr}");
        return parse_server_version(&combined);
    }
    "Unknown".to_owned()
}

fn json_to_i64(val: &serde_json::Value) -> Option<i64> {
    val.as_str().map_or_else(
        || {
            val.as_i64()
                .or_else(|| val.as_u64().and_then(|u| i64::try_from(u).ok()))
        },
        |s| s.trim().parse::<i64>().ok(),
    )
}

fn json_to_u64(val: &serde_json::Value) -> Option<u64> {
    val.as_str().map_or_else(
        || {
            val.as_u64()
                .or_else(|| val.as_i64().and_then(|i| u64::try_from(i).ok()))
        },
        |s| s.trim().parse::<u64>().ok(),
    )
}

fn json_to_f64(val: &serde_json::Value) -> Option<f64> {
    val.as_str().map_or_else(
        || {
            val.as_f64()
                .filter(|f| f.is_finite())
                .or_else(|| {
                    val.as_i64()
                        .and_then(|i| i32::try_from(i).ok())
                        .map(f64::from)
                })
                .or_else(|| {
                    val.as_u64()
                        .and_then(|u| u32::try_from(u).ok())
                        .map(f64::from)
                })
        },
        |s| s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
    )
}

fn safe_str_val(val: &serde_json::Value) -> Option<String> {
    if !crate::config::is_safe_value(val) {
        return None;
    }
    val.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn safe_scalar_or_int(val: &serde_json::Value) -> Option<String> {
    if !crate::config::is_safe_value(val) {
        return None;
    }
    val.as_i64()
        .map(|i| i.to_string())
        .or_else(|| val.as_u64().map(|u| u.to_string()))
        .or_else(|| safe_str_val(val))
}

/// Extracts an NGL setting, additionally permitting `--<digits>` delta expressions
/// that `is_safe_value` rejects for generic flags.
fn ngl_scalar_or_int(val: &serde_json::Value) -> Option<String> {
    if let Some(s) = val.as_str() {
        let trimmed = s.trim();
        if let Some(delta) = trimmed.strip_prefix("--")
            && !delta.is_empty()
            && delta.bytes().all(|b| b.is_ascii_digit())
        {
            return Some(trimmed.to_owned());
        }
    }
    safe_scalar_or_int(val)
}

fn cfg_lh<'a, S: std::hash::BuildHasher>(
    config: &'a HashMap<String, serde_json::Value, S>,
    key: &str,
) -> Option<&'a serde_json::Value> {
    config.get("llama-herd").and_then(|lh| lh.get(key))
}

fn cfg_long<'a, S: std::hash::BuildHasher>(
    config: &'a HashMap<String, serde_json::Value, S>,
    key: &str,
) -> Option<&'a serde_json::Value> {
    config
        .get("llama-server-long")
        .and_then(|l| l.get(key))
        .or_else(|| config.get(key))
}

fn cfg_merged<'a, S: std::hash::BuildHasher>(
    config: &'a HashMap<String, serde_json::Value, S>,
    key: &str,
) -> Option<&'a serde_json::Value> {
    cfg_lh(config, key).or_else(|| cfg_long(config, key))
}

fn set_effective_long_override(
    config: &mut HashMap<String, serde_json::Value>,
    key: &str,
    val: serde_json::Value,
) {
    remove_effective_override(config, key);
    let long_table = config
        .entry("llama-server-long".to_owned())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    if let Some(obj) = long_table.as_object_mut() {
        obj.insert(key.to_owned(), val);
    }
}

fn remove_effective_override(config: &mut HashMap<String, serde_json::Value>, key: &str) {
    if let Some(lh) = config
        .get_mut("llama-herd")
        .and_then(serde_json::Value::as_object_mut)
    {
        lh.remove(key);
    }
    if let Some(long_table) = config
        .get_mut("llama-server-long")
        .and_then(serde_json::Value::as_object_mut)
    {
        long_table.remove(key);
    }
    config.remove(key);
}

fn normalize_device_arg(dev: String) -> String {
    if dev.eq_ignore_ascii_case("none") {
        "none".to_owned()
    } else {
        dev
    }
}

fn apply_sampling_and_reasoning_overrides(
    config: &mut HashMap<String, serde_json::Value>,
    p: &crate::config::model::LlamaServerLongConfig,
) {
    if let Some(v) = p.temp.filter(|f| f.is_finite()) {
        set_effective_long_override(config, "temp", serde_json::json!(v));
    }
    if let Some(v) = p.top_p.filter(|f| f.is_finite()) {
        set_effective_long_override(config, "top-p", serde_json::json!(v));
    }
    if let Some(v) = p.top_k {
        set_effective_long_override(config, "top-k", serde_json::json!(v));
    }
    if let Some(v) = p.min_p.filter(|f| f.is_finite()) {
        set_effective_long_override(config, "min-p", serde_json::json!(v));
    }
    if let Some(v) = p.repeat_penalty.filter(|f| f.is_finite()) {
        set_effective_long_override(config, "repeat-penalty", serde_json::json!(v));
    }
    if let Some(v) = p.repeat_last_n {
        set_effective_long_override(config, "repeat-last-n", serde_json::json!(v));
    }
    if let Some(v) = p.dry_multiplier.filter(|f| f.is_finite()) {
        set_effective_long_override(config, "dry-multiplier", serde_json::json!(v));
    }
    if let Some(v) = p.dry_base.filter(|f| f.is_finite()) {
        set_effective_long_override(config, "dry-base", serde_json::json!(v));
    }
    if let Some(v) = p.dry_allowed_length {
        set_effective_long_override(config, "dry-allowed-length", serde_json::json!(v));
    }
    if let Some(v) = p.dry_penalty_last_n {
        set_effective_long_override(config, "dry-penalty-last-n", serde_json::json!(v));
    }
    if let Some(ref v) = p.dry_sequence_breaker {
        set_effective_long_override(config, "dry-sequence-breaker", serde_json::json!(v));
    }
    if let Some(ref v) = p.reasoning {
        set_effective_long_override(config, "reasoning", serde_json::json!(v));
    }
    if let Some(ref v) = p.reasoning_format {
        set_effective_long_override(config, "reasoning-format", serde_json::json!(v));
    }
    if let Some(v) = p.reasoning_budget {
        set_effective_long_override(config, "reasoning-budget", serde_json::json!(v));
    }
    if let Some(ref v) = p.reasoning_effort {
        set_effective_long_override(config, "reasoning-effort", serde_json::json!(v));
    }
    if let Some(ref v) = p.reasoning_preserve {
        set_effective_long_override(config, "reasoning-preserve", serde_json::json!(v));
    }
}

fn apply_spec_and_moe_overrides(
    config: &mut HashMap<String, serde_json::Value>,
    p: &crate::config::model::LlamaServerLongConfig,
) {
    if let Some(ref v) = p.spec_type {
        set_effective_long_override(config, "spec-type", serde_json::json!(v));
    }
    if let Some(v) = p.spec_draft_n_max.or(p.spec_draft_max) {
        set_effective_long_override(config, "spec-draft-n-max", serde_json::json!(v));
    }
    if let Some(v) = p.spec_draft_p_min.filter(|f| f.is_finite()) {
        set_effective_long_override(config, "spec-draft-p-min", serde_json::json!(v));
    }
    if let Some(v) = p.spec_draft_n_ubatch
        && let Ok(n_i64) = i64::try_from(v)
    {
        set_effective_long_override(config, "spec-draft-n-ubatch", serde_json::json!(n_i64));
    }
    if let Some(ref v) = p.spec_draft_sampling {
        set_effective_long_override(config, "spec-draft-sampling", serde_json::json!(v));
    }
    if let Some(v) = p.n_cpu_moe
        && let Ok(n_i64) = i64::try_from(v)
    {
        set_effective_long_override(config, "n-cpu-moe", serde_json::json!(n_i64));
    }
    if let Some(v) = p.moe_cache_mib
        && let Ok(n_i64) = i64::try_from(v)
    {
        set_effective_long_override(config, "moe-cache-mib", serde_json::json!(n_i64));
    }
    if let Some(ref v) = p.mmproj_device {
        let trimmed = v.trim();
        if trimmed.is_empty() {
            remove_effective_override(config, "mmproj-device");
        } else {
            set_effective_long_override(config, "mmproj-device", serde_json::json!(trimmed));
        }
    }
    for (k, v) in &p.extra {
        set_effective_long_override(config, k, v.clone());
    }
}

fn apply_user_settings_overrides(
    config: &mut HashMap<String, serde_json::Value>,
    settings: &UserSettings,
) {
    if settings.ctx > 0
        && let Ok(ctx_i64) = i64::try_from(settings.ctx)
    {
        set_effective_long_override(
            config,
            "ctx-size",
            serde_json::Value::Number(ctx_i64.into()),
        );
    } else if let Some(ref ctx_val) = settings.override_params.ctx_size {
        set_effective_long_override(config, "ctx-size", ctx_val.clone());
    }

    if !settings.ngl.trim().is_empty() {
        let ngl_val = serde_json::Value::String(settings.ngl.trim().to_owned());
        set_effective_long_override(config, "ngl", ngl_val.clone());
        set_effective_long_override(config, "n-gpu-layers", ngl_val);
    } else if let Some(ngl_val) = settings
        .override_params
        .ngl
        .as_ref()
        .or(settings.override_params.n_gpu_layers.as_ref())
    {
        set_effective_long_override(config, "ngl", ngl_val.clone());
        set_effective_long_override(config, "n-gpu-layers", ngl_val.clone());
    }

    if let Some(total) = settings.total_layers
        && let Ok(total_i64) = i64::try_from(total)
    {
        let lh = config
            .entry("llama-herd".to_owned())
            .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
        if let Some(obj) = lh.as_object_mut() {
            obj.insert(
                "total-layers".to_owned(),
                serde_json::Value::Number(total_i64.into()),
            );
        }
    }

    apply_sampling_and_reasoning_overrides(config, &settings.override_params);
    apply_spec_and_moe_overrides(config, &settings.override_params);
    if settings.clear_mmproj_device {
        remove_effective_override(config, "mmproj-device");
    }
}

fn resolve_single_model_alias<S: std::hash::BuildHasher>(
    model_path: &Path,
    config: &HashMap<String, serde_json::Value, S>,
    settings: &UserSettings,
    variant_key: &str,
) -> Option<String> {
    if let Some(ref explicit) = settings.model_alias {
        return Some(explicit.clone());
    }
    let custom_names_val = cfg_lh(config, "custom-name")
        .or_else(|| cfg_lh(config, "custom-names"))
        .or_else(|| cfg_long(config, "custom-name"))
        .or_else(|| cfg_long(config, "custom-names"));
    let mut custom = None;
    if let Some(val) = custom_names_val {
        if let Some(obj) = val.as_object() {
            if let Some(s) = obj.get(variant_key).and_then(|v| v.as_str()) {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    custom = Some(trimmed.to_owned());
                }
            }
        } else if variant_key == "base"
            && let Some(s) = val.as_str()
        {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                custom = Some(trimmed.to_owned());
            }
        }
    }
    custom.or_else(|| {
        let clean = crate::discovery::clean_model_id(model_path);
        let name = match variant_key {
            "draft" => crate::discovery::insert_variant_suffix(&clean, "draft"),
            "vision" => crate::discovery::insert_variant_suffix(&clean, "vision"),
            "draft-vision" => crate::discovery::insert_variant_suffix(&clean, "draft-vision"),
            _ => clean,
        };
        Some(name)
    })
}

/// Returns `true` when global `device` suppresses automatic multi-GPU `tensor-split`.
///
/// Any single non-empty token without `,` other than `"auto"` or `"all"` (including `"none"`)
/// is treated as single-device or non-GPU, preventing multi-GPU tensor splitting.
#[must_use]
pub fn is_single_gpu_device<S: std::hash::BuildHasher>(
    global_config: &HashMap<String, serde_json::Value, S>,
) -> bool {
    cfg_long(global_config, "device")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .is_some_and(|d| {
            !d.is_empty()
                && !d.eq_ignore_ascii_case("auto")
                && !d.eq_ignore_ascii_case("all")
                && !d.contains(',')
        })
}

fn append_common_security_and_device_flags<S: std::hash::BuildHasher>(
    params: &mut Vec<String>,
    global_config: &HashMap<String, serde_json::Value, S>,
    include_load_mode: bool,
) {
    if include_load_mode {
        let explicit_load_mode = cfg_long(global_config, "load-mode").and_then(|v| v.as_str());
        let mlock = cfg_long(global_config, "mlock")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let no_mmap = cfg_long(global_config, "no-mmap")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if let Some(lm) = resolve_load_mode(explicit_load_mode, mlock, no_mmap)
            && crate::config::is_safe_value(&serde_json::Value::String(lm.clone()))
        {
            params.push("--load-mode".to_owned());
            params.push(lm);
        }
    }

    if let Some(numa) = cfg_long(global_config, "numa").and_then(safe_str_val)
        && numa != "none"
    {
        params.push("--numa".to_owned());
        params.push(numa);
    }

    let split_mode = cfg_long(global_config, "split-mode")
        .and_then(safe_str_val)
        .unwrap_or_else(|| "layer".to_owned());
    params.push("--split-mode".to_owned());
    params.push(split_mode);

    if let Some(device) = cfg_long(global_config, "device").and_then(safe_str_val)
        && !device.eq_ignore_ascii_case("auto")
    {
        params.push("--device".to_owned());
        params.push(normalize_device_arg(device));
    }

    if let Some(api_key_file) = cfg_long(global_config, "api-key-file").and_then(safe_str_val)
        && api_key_file != "none"
    {
        params.push("--api-key-file".to_owned());
        params.push(api_key_file);
    }

    let ssl_key = cfg_long(global_config, "ssl-key-file")
        .and_then(safe_str_val)
        .filter(|s| !s.eq_ignore_ascii_case("none"));
    let ssl_cert = cfg_long(global_config, "ssl-cert-file")
        .and_then(safe_str_val)
        .filter(|s| !s.eq_ignore_ascii_case("none"));
    if let (Some(key), Some(cert)) = (ssl_key, ssl_cert) {
        params.push("--ssl-key-file".to_owned());
        params.push(key);
        params.push("--ssl-cert-file".to_owned());
        params.push(cert);
    }
}

fn append_common_global_flags<S: std::hash::BuildHasher>(
    params: &mut Vec<String>,
    global_config: &HashMap<String, serde_json::Value, S>,
    resolved_port: u16,
    include_load_mode: bool,
) {
    let host = cfg_long(global_config, "host")
        .and_then(safe_str_val)
        .unwrap_or_else(|| "127.0.0.1".to_owned());
    params.push("--host".to_owned());
    params.push(host);

    params.push("--port".to_owned());
    params.push(resolved_port.to_string());

    params.push("--log-colors".to_owned());
    params.push("on".to_owned());

    let flash_attn = cfg_long(global_config, "flash-attn")
        .and_then(safe_str_val)
        .unwrap_or_else(|| "auto".to_owned());
    params.push("--flash-attn".to_owned());
    params.push(flash_attn);

    let cache_ram = cfg_long(global_config, "cache-ram")
        .and_then(safe_scalar_or_int)
        .unwrap_or_else(|| "-1".to_owned());
    params.push("--cache-ram".to_owned());
    params.push(cache_ram);

    let np = cfg_long(global_config, "np")
        .and_then(safe_scalar_or_int)
        .unwrap_or_else(|| "-1".to_owned());
    params.push("-np".to_owned());
    params.push(np);

    match cfg_long(global_config, "threads").and_then(safe_scalar_or_int) {
        Some(t) if t.eq_ignore_ascii_case("auto") => {
            // Omit -t when "auto" so llama-server uses its native automatic thread count.
        }
        Some(t) => {
            params.push("-t".to_owned());
            params.push(t);
        }
        None => {
            params.push("-t".to_owned());
            params.push("-1".to_owned());
        }
    }

    if let Some(bs) = cfg_long(global_config, "batch-size").and_then(json_to_i64) {
        params.push("-b".to_owned());
        params.push(bs.to_string());
    }
    if let Some(ubs) = cfg_long(global_config, "ubatch-size").and_then(json_to_i64) {
        params.push("-ub".to_owned());
        params.push(ubs.to_string());
    }
    if let Some(tools) = cfg_long(global_config, "tools").and_then(safe_str_val) {
        params.push("--tools".to_owned());
        params.push(tools);
    }

    let kv_unified = cfg_long(global_config, "kv-unified")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    params.push(if kv_unified {
        "--kv-unified".to_owned()
    } else {
        "--no-kv-unified".to_owned()
    });

    let ui_enabled = cfg_lh(global_config, "ui")
        .or_else(|| global_config.get("ui"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    if !ui_enabled {
        params.push("--no-ui".to_owned());
    }

    if let Some(api_key) = cfg_long(global_config, "api-key").and_then(safe_str_val)
        && api_key != "disabled"
    {
        params.push("--api-key".to_owned());
        params.push(api_key);
    }

    if cfg_long(global_config, "metrics")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        params.push("--metrics".to_owned());
    }

    let log_verbosity = cfg_long(global_config, "log-verbosity")
        .and_then(safe_scalar_or_int)
        .unwrap_or_else(|| "3".to_owned());
    params.push("--log-verbosity".to_owned());
    params.push(log_verbosity);

    if !cfg_long(global_config, "cache-prompt")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true)
    {
        params.push("--no-cache-prompt".to_owned());
    }

    if cfg_long(global_config, "context-shift")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false)
    {
        params.push("--context-shift".to_owned());
    }

    append_common_security_and_device_flags(params, global_config, include_load_mode);
}

fn append_passthrough_options<S: std::hash::BuildHasher>(
    params: &mut Vec<String>,
    config: &HashMap<String, serde_json::Value, S>,
) {
    let add_long_param = |arg: &str, val: &serde_json::Value, out: &mut Vec<String>| {
        if crate::config::is_restricted_key(arg) || !crate::config::is_safe_value(val) {
            return;
        }
        let arg_name = format!("--{arg}");
        if let Some(b) = val.as_bool() {
            if b {
                out.push(arg_name);
            }
        } else if let Some(i) = val.as_i64() {
            out.push(arg_name);
            out.push(i.to_string());
        } else if let Some(u) = val.as_u64() {
            out.push(arg_name);
            out.push(u.to_string());
        } else if let Some(f) = val.as_f64() {
            if f.is_finite() {
                out.push(arg_name);
                out.push(f.to_string());
            }
        } else if let Some(s) = val.as_str() {
            out.push(arg_name);
            out.push(s.to_owned());
        } else if let Some(arr) = val.as_array() {
            let items: Vec<String> = arr
                .iter()
                .map(|v| v.as_str().map_or_else(|| v.to_string(), ToOwned::to_owned))
                .collect();
            out.push(arg_name);
            out.push(items.join(","));
        }
    };

    let mut sorted_root_keys: Vec<&String> = config.keys().collect();
    sorted_root_keys.sort();
    for k in sorted_root_keys {
        if k == "llama-herd" || k == "llama-server-short" || k == "llama-server-long" {
            continue;
        }
        add_long_param(k, &config[k], params);
    }

    if let Some(long_obj) = config.get("llama-server-long").and_then(|v| v.as_object()) {
        let mut sorted_long_keys: Vec<&String> = long_obj.keys().collect();
        sorted_long_keys.sort();
        for k in sorted_long_keys {
            add_long_param(k, &long_obj[k], params);
        }
    }

    if let Some(short_obj) = config.get("llama-server-short").and_then(|v| v.as_object()) {
        let mut sorted_short_keys: Vec<&String> = short_obj.keys().collect();
        sorted_short_keys.sort();
        for k in sorted_short_keys {
            if crate::config::is_restricted_short_key(k) {
                continue;
            }
            let val = &short_obj[k];
            if !crate::config::is_safe_value(val) {
                continue;
            }
            let arg_name = format!("-{k}");
            if let Some(b) = val.as_bool() {
                if b {
                    params.push(arg_name);
                }
            } else if let Some(i) = val.as_i64() {
                params.push(arg_name);
                params.push(i.to_string());
            } else if let Some(u) = val.as_u64() {
                params.push(arg_name);
                params.push(u.to_string());
            } else if let Some(f) = val.as_f64() {
                if f.is_finite() {
                    params.push(arg_name);
                    params.push(f.to_string());
                }
            } else if let Some(s) = val.as_str() {
                params.push(arg_name);
                params.push(s.to_owned());
            }
        }
    }
}

fn append_single_speculative_flags<S: std::hash::BuildHasher, GS: std::hash::BuildHasher>(
    params: &mut Vec<String>,
    config: &HashMap<String, serde_json::Value, S>,
    global_config: &HashMap<String, serde_json::Value, GS>,
    settings: &UserSettings,
) {
    if let Some(ref draft) = settings.draft_model {
        params.push("-md".to_owned());
        params.push(draft.to_string_lossy().into_owned());

        let (resolved_draft_ngl, draft_assets_opt) = draft.parent().map_or_else(
            || (settings.draft_ngl.clone(), None),
            |parent| {
                let draft_assets = crate::config::discover_assets(draft, parent);
                let draft_total_layers = cfg_merged(&draft_assets.config, "total-layers")
                    .and_then(|v| v.as_u64().and_then(|i| usize::try_from(i).ok()));
                let resolved =
                    crate::config::calculate_ngl(&settings.draft_ngl, "auto", draft_total_layers);
                (resolved, Some(draft_assets))
            },
        );

        params.push("-ngld".to_owned());
        params.push(resolved_draft_ngl);

        if let Some(draft_assets) = draft_assets_opt {
            let default_spec = crate::discovery::default_spec_type_for_draft(draft);
            let mut spec_type = cfg_merged(config, "spec-type")
                .or_else(|| cfg_merged(&draft_assets.config, "spec-type"))
                .and_then(safe_str_val)
                .unwrap_or_else(|| default_spec.to_owned());
            if spec_type == "mtp" {
                "draft-mtp".clone_into(&mut spec_type);
            }

            let spec_draft_n_max = cfg_merged(config, "spec-draft-n-max")
                .or_else(|| cfg_merged(&draft_assets.config, "spec-draft-n-max"))
                .or_else(|| cfg_long(global_config, "spec-draft-n-max"))
                .and_then(json_to_u64)
                .unwrap_or(4);

            let spec_draft_p_min = cfg_merged(config, "spec-draft-p-min")
                .or_else(|| cfg_merged(&draft_assets.config, "spec-draft-p-min"))
                .or_else(|| cfg_long(global_config, "spec-draft-p-min"))
                .and_then(json_to_f64)
                .unwrap_or(0.0);

            params.push("--spec-type".to_owned());
            params.push(spec_type);
            params.push("--spec-draft-n-max".to_owned());
            params.push(spec_draft_n_max.to_string());
            params.push("--spec-draft-p-min".to_owned());
            params.push(spec_draft_p_min.to_string());

            if let Some(n_ubatch) = cfg_merged(config, "spec-draft-n-ubatch")
                .or_else(|| cfg_merged(&draft_assets.config, "spec-draft-n-ubatch"))
                .or_else(|| cfg_long(global_config, "spec-draft-n-ubatch"))
                .and_then(json_to_u64)
            {
                params.push("--spec-draft-n-ubatch".to_owned());
                params.push(n_ubatch.to_string());
            }

            if let Some(sampling) = cfg_merged(config, "spec-draft-sampling")
                .or_else(|| cfg_merged(&draft_assets.config, "spec-draft-sampling"))
                .or_else(|| cfg_long(global_config, "spec-draft-sampling"))
                .and_then(safe_str_val)
            {
                params.push("--spec-draft-sampling".to_owned());
                params.push(sampling);
            }
        }
        return;
    }

    // Draftless speculative decoding (ngram-* algorithms)
    if let Some(spec_type) = cfg_merged(config, "spec-type")
        .or_else(|| cfg_long(global_config, "spec-type"))
        .and_then(safe_str_val)
        .filter(|s| s.to_ascii_lowercase().starts_with("ngram-"))
    {
        params.push("--spec-type".to_owned());
        params.push(spec_type);

        if let Some(n_max) = cfg_merged(config, "spec-draft-n-max")
            .or_else(|| cfg_long(global_config, "spec-draft-n-max"))
            .and_then(json_to_u64)
        {
            params.push("--spec-draft-n-max".to_owned());
            params.push(n_max.to_string());
        }
        if let Some(p_min) = cfg_merged(config, "spec-draft-p-min")
            .or_else(|| cfg_long(global_config, "spec-draft-p-min"))
            .and_then(json_to_f64)
        {
            params.push("--spec-draft-p-min".to_owned());
            params.push(p_min.to_string());
        }
        if let Some(n_ubatch) = cfg_merged(config, "spec-draft-n-ubatch")
            .or_else(|| cfg_long(global_config, "spec-draft-n-ubatch"))
            .and_then(json_to_u64)
        {
            params.push("--spec-draft-n-ubatch".to_owned());
            params.push(n_ubatch.to_string());
        }
        if let Some(sampling) = cfg_merged(config, "spec-draft-sampling")
            .or_else(|| cfg_long(global_config, "spec-draft-sampling"))
            .and_then(safe_str_val)
        {
            params.push("--spec-draft-sampling".to_owned());
            params.push(sampling);
        }
    }
}

fn append_tensor_split_and_fit<S: std::hash::BuildHasher, GS: std::hash::BuildHasher>(
    params: &mut Vec<String>,
    model_config: Option<&HashMap<String, serde_json::Value, S>>,
    global_config: &HashMap<String, serde_json::Value, GS>,
) {
    let config_ts = model_config
        .and_then(|c| cfg_merged(c, "tensor-split"))
        .or_else(|| cfg_lh(global_config, "tensor-split"))
        .or_else(|| cfg_long(global_config, "tensor-split"))
        .and_then(safe_str_val)
        .filter(|s| !s.eq_ignore_ascii_case("auto"));

    let tensor_split = config_ts.or_else(|| {
        if is_single_gpu_device(global_config) {
            None
        } else {
            let gpus = crate::discovery::scan_gpu_topology();
            crate::discovery::calculate_tensor_split(&gpus, 0.12)
        }
    });

    let resolve_fit = |default_val: Option<&str>| -> Option<String> {
        model_config
            .and_then(|c| cfg_merged(c, "fit"))
            .or_else(|| cfg_lh(global_config, "fit"))
            .or_else(|| cfg_long(global_config, "fit"))
            .and_then(|v| {
                v.as_bool().map_or_else(
                    || safe_str_val(v),
                    |b| Some(if b { "on".to_owned() } else { "off".to_owned() }),
                )
            })
            .or_else(|| default_val.map(ToOwned::to_owned))
    };

    let resolve_fitt = || -> String {
        model_config
            .and_then(|c| cfg_merged(c, "fitt"))
            .or_else(|| cfg_lh(global_config, "fitt"))
            .or_else(|| cfg_long(global_config, "fitt"))
            .and_then(safe_scalar_or_int)
            .unwrap_or_else(|| "1024".to_owned())
    };

    if let Some(ref ts) = tensor_split
        && !ts.is_empty()
        && ts != "none"
    {
        params.push("--tensor-split".to_owned());
        params.push(ts.clone());

        if let Some(fit_val) = resolve_fit(Some("on")) {
            params.push("-fit".to_owned());
            params.push(fit_val);
            params.push("-fitt".to_owned());
            params.push(resolve_fitt());
        }
    } else if let Some(fit_val) = resolve_fit(None) {
        params.push("-fit".to_owned());
        params.push(fit_val);
        params.push("-fitt".to_owned());
        params.push(resolve_fitt());
    }
}

fn append_single_sampling_and_reasoning<S: std::hash::BuildHasher, GS: std::hash::BuildHasher>(
    params: &mut Vec<String>,
    config: &HashMap<String, serde_json::Value, S>,
    global_config: &HashMap<String, serde_json::Value, GS>,
) {
    for (key, flag) in [
        ("temp", "--temp"),
        ("top-p", "--top-p"),
        ("min-p", "--min-p"),
        ("repeat-penalty", "--repeat-penalty"),
    ] {
        if let Some(val) = cfg_merged(config, key).and_then(json_to_f64) {
            params.push(flag.to_owned());
            params.push(val.to_string());
        }
    }

    for (key, flag) in [("top-k", "--top-k"), ("repeat-last-n", "--repeat-last-n")] {
        if let Some(val) = cfg_merged(config, key).and_then(json_to_i64) {
            params.push(flag.to_owned());
            params.push(val.to_string());
        }
    }

    for (key, flag) in [
        ("dry-multiplier", "--dry-multiplier"),
        ("dry-base", "--dry-base"),
    ] {
        if let Some(val) = cfg_merged(config, key)
            .or_else(|| cfg_long(global_config, key))
            .and_then(json_to_f64)
        {
            params.push(flag.to_owned());
            params.push(val.to_string());
        }
    }

    for (key, flag) in [
        ("dry-allowed-length", "--dry-allowed-length"),
        ("dry-penalty-last-n", "--dry-penalty-last-n"),
    ] {
        if let Some(val) = cfg_merged(config, key)
            .or_else(|| cfg_long(global_config, key))
            .and_then(json_to_i64)
        {
            params.push(flag.to_owned());
            params.push(val.to_string());
        }
    }

    if let Some(dsb) = cfg_merged(config, "dry-sequence-breaker")
        .or_else(|| cfg_long(global_config, "dry-sequence-breaker"))
        .and_then(safe_str_val)
    {
        params.push("--dry-sequence-breaker".to_owned());
        params.push(dsb);
    }

    if let Some(r) = cfg_merged(config, "reasoning").and_then(safe_str_val) {
        params.push("--reasoning".to_owned());
        params.push(r);
    }
    if let Some(rf) = cfg_merged(config, "reasoning-format").and_then(safe_str_val) {
        params.push("--reasoning-format".to_owned());
        params.push(rf);
    }
    if let Some(rb) = cfg_merged(config, "reasoning-budget").and_then(json_to_i64) {
        params.push("--reasoning-budget".to_owned());
        params.push(rb.to_string());
    }
    if let Some(re) = cfg_merged(config, "reasoning-effort").and_then(safe_str_val) {
        params.push("--reasoning-effort".to_owned());
        params.push(re);
    }
    if let Some(rp_val) = cfg_merged(config, "reasoning-preserve") {
        if let Some(b) = rp_val.as_bool() {
            params.push(if b {
                "--reasoning-preserve".to_owned()
            } else {
                "--no-reasoning-preserve".to_owned()
            });
        } else if let Some(s) = rp_val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            match s.to_lowercase().as_str() {
                "true" | "on" | "1" => params.push("--reasoning-preserve".to_owned()),
                "false" | "off" | "0" => params.push("--no-reasoning-preserve".to_owned()),
                _ => {}
            }
        }
    }
}

fn append_single_runtime_flags<S: std::hash::BuildHasher>(
    params: &mut Vec<String>,
    effective_config: &HashMap<String, serde_json::Value>,
    global_config: &HashMap<String, serde_json::Value, S>,
    assets: &ModelAssets,
) {
    if let Some(checkpoints) = cfg_long(global_config, "ctx-checkpoints")
        .or_else(|| cfg_merged(effective_config, "ctx-checkpoints"))
        .and_then(json_to_i64)
    {
        params.push("--ctx-checkpoints".to_owned());
        params.push(checkpoints.to_string());
    }

    if let Some(step) = cfg_long(global_config, "checkpoint-min-step")
        .or_else(|| cfg_merged(effective_config, "checkpoint-min-step"))
        .and_then(json_to_i64)
    {
        params.push("--checkpoint-min-step".to_owned());
        params.push(step.to_string());
    }

    let explicit_load_mode = cfg_long(global_config, "load-mode")
        .or_else(|| cfg_merged(effective_config, "load-mode"))
        .and_then(|v| v.as_str());
    let mlock = cfg_long(global_config, "mlock")
        .or_else(|| cfg_merged(effective_config, "mlock"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let no_mmap = cfg_long(global_config, "no-mmap")
        .or_else(|| cfg_merged(effective_config, "no-mmap"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if let Some(load_mode) = resolve_load_mode(explicit_load_mode, mlock, no_mmap)
        && crate::config::is_safe_value(&serde_json::Value::String(load_mode.clone()))
    {
        params.push("--load-mode".to_owned());
        params.push(load_mode);
    }

    if let Some(ref template) = assets.jinja_template {
        params.push("--jinja".to_owned());
        params.push("--chat-template-file".to_owned());
        params.push(template.to_string_lossy().into_owned());
    }

    if let Some(secs) = cfg_merged(effective_config, "sleep-idle-seconds")
        .or_else(|| cfg_long(global_config, "sleep-idle-seconds"))
        .and_then(json_to_i64)
    {
        params.push("--sleep-idle-seconds".to_owned());
        params.push(secs.to_string());
    }

    if let Some(mib) = cfg_merged(effective_config, "moe-cache-mib")
        .or_else(|| cfg_long(global_config, "moe-cache-mib"))
        .and_then(json_to_u64)
    {
        params.push("--moe-cache-mib".to_owned());
        params.push(mib.to_string());
    }

    if let Some(ncmoe) = cfg_merged(effective_config, "n-cpu-moe").and_then(json_to_u64) {
        params.push("--n-cpu-moe".to_owned());
        params.push(ncmoe.to_string());
    }

    append_tensor_split_and_fit(params, Some(effective_config), global_config);
}

/// Builds command-line parameters to launch llama-server for a single model preset.
#[must_use]
pub fn build_launch_parameters<S: std::hash::BuildHasher>(
    executable_path: &Path,
    model_path: &Path,
    assets: &ModelAssets,
    settings: &UserSettings,
    global_config: &HashMap<String, serde_json::Value, S>,
    resolved_port: u16,
) -> Vec<String> {
    let mut effective_config = assets.config.clone();
    let variant_key = settings.variant_key.as_deref().unwrap_or_else(|| {
        match (
            settings.use_draft || settings.draft_model.is_some(),
            settings.mmproj.is_some(),
        ) {
            (true, true) => "draft-vision",
            (true, false) => "draft",
            (false, true) => "vision",
            (false, false) => "base",
        }
    });
    crate::config::apply_variant_overrides_to_toml(&mut effective_config, variant_key);
    apply_user_settings_overrides(&mut effective_config, settings);

    let mut params = Vec::new();
    params.push(executable_path.to_string_lossy().into_owned());

    params.push("-m".to_owned());
    params.push(model_path.to_string_lossy().into_owned());

    if let Some(alias) =
        resolve_single_model_alias(model_path, &effective_config, settings, variant_key)
    {
        params.push("--alias".to_owned());
        params.push(alias);
    }

    append_common_global_flags(&mut params, global_config, resolved_port, false);

    let total_layers = cfg_merged(&effective_config, "total-layers")
        .and_then(|v| v.as_u64().and_then(|i| usize::try_from(i).ok()));
    let ngl_input = if settings.ngl.trim().is_empty() {
        cfg_merged(&effective_config, "n-gpu-layers")
            .or_else(|| cfg_merged(&effective_config, "ngl"))
            .and_then(ngl_scalar_or_int)
            .unwrap_or_else(|| "auto".to_owned())
    } else {
        settings.ngl.clone()
    };
    let resolved_ngl = crate::config::calculate_ngl(&ngl_input, "auto", total_layers);
    params.push("-ngl".to_owned());
    params.push(resolved_ngl);

    let resolved_ctx = if settings.ctx > 0 {
        settings.ctx
    } else {
        cfg_merged(&effective_config, "ctx-size")
            .and_then(|v| crate::config::parse_ctx(v).ok())
            .unwrap_or(131_072)
    };
    params.push("--ctx-size".to_owned());
    params.push(resolved_ctx.to_string());

    let cache_type_k = cfg_long(global_config, "cache-type-k")
        .or_else(|| cfg_merged(&effective_config, "cache-type-k"))
        .or_else(|| cfg_long(global_config, "kv-quant"))
        .or_else(|| cfg_merged(&effective_config, "kv-quant"))
        .and_then(safe_str_val)
        .unwrap_or_else(|| "f16".to_owned());
    params.push("-ctk".to_owned());
    params.push(cache_type_k);

    let cache_type_v = cfg_long(global_config, "cache-type-v")
        .or_else(|| cfg_merged(&effective_config, "cache-type-v"))
        .or_else(|| cfg_long(global_config, "kv-quant"))
        .or_else(|| cfg_merged(&effective_config, "kv-quant"))
        .and_then(safe_str_val)
        .unwrap_or_else(|| "f16".to_owned());
    params.push("-ctv".to_owned());
    params.push(cache_type_v);

    append_passthrough_options(&mut params, &effective_config);

    if let Some(ref mmproj) = settings.mmproj {
        params.push("--mmproj".to_owned());
        params.push(mmproj.to_string_lossy().into_owned());
        if let Some(dev) = cfg_merged(&effective_config, "mmproj-device")
            .filter(|v| v.as_str().is_none_or(|s| !s.trim().is_empty()))
            .or_else(|| cfg_long(global_config, "mmproj-device"))
            .and_then(safe_str_val)
            && !dev.eq_ignore_ascii_case("auto")
        {
            params.push("--mmproj-device".to_owned());
            params.push(normalize_device_arg(dev));
        }
    }

    append_single_speculative_flags(&mut params, &effective_config, global_config, settings);
    append_single_sampling_and_reasoning(&mut params, &effective_config, global_config);

    append_single_runtime_flags(&mut params, &effective_config, global_config, assets);
    params
}

/// Builds command-line parameters to launch llama-server in Router Mode.
#[must_use]
pub fn build_router_launch_parameters<S: std::hash::BuildHasher>(
    executable_path: &Path,
    preset_path: &Path,
    global_config: &HashMap<String, serde_json::Value, S>,
    resolved_port: u16,
) -> Vec<String> {
    let mut params = Vec::new();
    params.push(executable_path.to_string_lossy().into_owned());

    params.push("--models-preset".to_owned());
    params.push(preset_path.to_string_lossy().into_owned());

    append_common_global_flags(&mut params, global_config, resolved_port, true);

    let models_max = cfg_lh(global_config, "models-max")
        .or_else(|| global_config.get("models-max"))
        .and_then(safe_scalar_or_int)
        .unwrap_or_else(|| "1".to_owned());
    params.push("--models-max".to_owned());
    params.push(models_max);

    if let Some(margin) = cfg_long(global_config, "models-memory-margin")
        .or_else(|| cfg_lh(global_config, "models-memory-margin"))
        .or_else(|| global_config.get("models-memory-margin"))
        .and_then(json_to_i64)
        && margin > 0
    {
        params.push("--models-memory-margin".to_owned());
        params.push(margin.to_string());
    }

    params.push("--props".to_owned());

    if let Some(secs) = cfg_long(global_config, "sleep-idle-seconds")
        .or_else(|| cfg_lh(global_config, "sleep-idle-seconds"))
        .or_else(|| global_config.get("sleep-idle-seconds"))
        .and_then(json_to_i64)
    {
        params.push("--sleep-idle-seconds".to_owned());
        params.push(secs.to_string());
    }

    if let Some(mib) = cfg_long(global_config, "moe-cache-mib").and_then(json_to_u64) {
        params.push("--moe-cache-mib".to_owned());
        params.push(mib.to_string());
    }

    for (key, flag) in [
        ("dry-multiplier", "--dry-multiplier"),
        ("dry-base", "--dry-base"),
    ] {
        if let Some(val) = cfg_long(global_config, key).and_then(json_to_f64) {
            params.push(flag.to_owned());
            params.push(val.to_string());
        }
    }

    for (key, flag) in [
        ("dry-allowed-length", "--dry-allowed-length"),
        ("dry-penalty-last-n", "--dry-penalty-last-n"),
    ] {
        if let Some(val) = cfg_long(global_config, key).and_then(json_to_i64) {
            params.push(flag.to_owned());
            params.push(val.to_string());
        }
    }

    if let Some(dsb) = cfg_long(global_config, "dry-sequence-breaker").and_then(safe_str_val) {
        params.push("--dry-sequence-breaker".to_owned());
        params.push(dsb);
    }

    append_tensor_split_and_fit(
        &mut params,
        None::<&HashMap<String, serde_json::Value>>,
        global_config,
    );
    params
}

fn normalize_probe_host(host: &str) -> &str {
    let trimmed = host.trim();
    if trimmed.is_empty() || trimmed == "0.0.0.0" {
        "127.0.0.1"
    } else if trimmed == "::" || trimmed == "[::]" {
        "::1"
    } else {
        trimmed.trim_start_matches('[').trim_end_matches(']')
    }
}

/// Checks if a TCP port is available to bind on the configured host (normalizing wildcards).
#[must_use]
pub fn is_port_available_on_host(host: &str, port: u16) -> bool {
    let bind_host = normalize_probe_host(host);
    std::net::TcpListener::bind((bind_host, port)).is_ok()
}

/// Checks if a TCP port is available to bind locally (`127.0.0.1`).
#[must_use]
pub fn is_port_available(port: u16) -> bool {
    is_port_available_on_host("127.0.0.1", port)
}

/// Resolves the port to use on a specific configured host, supporting `"auto"` binding
/// or fallback probing (+10 ports up to `65535`). Disallows port `"0"`.
///
/// # Errors
///
/// Returns an error if the port string is invalid, `"0"`, or if the requested port
/// (and retries) are already in use.
pub fn resolve_port_for_host(port_str: &str, host: &str) -> Result<u16, std::io::Error> {
    let trimmed = port_str.trim();
    if trimmed.eq_ignore_ascii_case("auto") {
        for port in 9931..=65_535 {
            if is_port_available_on_host(host, port) {
                return Ok(port);
            }
        }
        return Err(std::io::Error::new(
            std::io::ErrorKind::AddrInUse,
            "No available ports found in range 9931-65535".to_owned(),
        ));
    }

    let parsed: u16 = trimmed.parse().map_err(|e| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Failed to parse port: {e}"),
        )
    })?;

    if parsed == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Port 0 is not allowed".to_owned(),
        ));
    }

    if is_port_available_on_host(host, parsed) {
        return Ok(parsed);
    }

    if parsed < u16::MAX {
        let max_limit = parsed.saturating_add(10);
        for port in (parsed + 1)..=max_limit {
            if is_port_available_on_host(host, port) {
                return Ok(port);
            }
        }
    }

    Err(std::io::Error::new(
        std::io::ErrorKind::AddrInUse,
        format!("Requested port {parsed} and its subsequent retries (+10) are all occupied."),
    ))
}

/// Resolves the port to use on localhost (`127.0.0.1`), supporting `"auto"` binding or fallback probing (+10 ports).
///
/// # Errors
///
/// Returns an error if the port string is invalid, `"0"`, or if the requested port (and retries) are already in use.
pub fn resolve_port(port_str: &str) -> Result<u16, std::io::Error> {
    resolve_port_for_host(port_str, "127.0.0.1")
}

/// Resolves the effective `--load-mode` value for `llama-server`.
///
/// Upstream `llama.cpp` deprecated and removed `--mlock`, `--mmap`, and `--no-mmap`
/// in favor of `-lm, --load-mode <auto|none|mmap|mlock|mmap+mlock|dio>`.
/// This helper respects explicit `load-mode` settings and translates legacy `mlock`
/// and `no-mmap` settings safely without passing invalid flags.
#[must_use]
pub fn resolve_load_mode(
    explicit_load_mode: Option<&str>,
    mlock: bool,
    no_mmap: bool,
) -> Option<String> {
    if let Some(mode) = explicit_load_mode {
        let trimmed = mode.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    match (mlock, no_mmap) {
        (true, _) => Some("mlock".to_owned()),
        (false, true) => Some("none".to_owned()),
        (false, false) => None,
    }
}
