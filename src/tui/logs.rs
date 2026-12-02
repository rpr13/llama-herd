use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use ratatui::style::{Color, Modifier, Style};

/// The maximum number of log lines preserved in the memory buffer.
pub const MAX_LOGS: usize = 5000;

const CRASH_LOOP_WINDOW: Duration = Duration::from_secs(120);
const MAX_CRASH_RESTARTS: usize = 4;
const HEALTHY_RESET_DURATION: Duration = Duration::from_secs(30);
const MONITOR_EXIT_WAIT_TIMEOUT: Duration = Duration::from_millis(500);
const MAX_LOG_LINE_BYTES: usize = 65_536;
const VRAM_PROBE_TIMEOUT: Duration = Duration::from_millis(1500);

fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn push_bounded<T>(buf: &Mutex<VecDeque<T>>, item: T) {
    let mut lock = lock_or_recover(buf);
    while lock.len() >= MAX_LOGS {
        lock.pop_front();
    }
    lock.push_back(item);
    drop(lock);
}

/// Appends a sanitized raw log line and its parsed ANSI representation into the bounded log
/// buffers, evicting oldest entries when reaching [`MAX_LOGS`].
pub fn push_log_line(
    raw_history: &Mutex<VecDeque<String>>,
    logs: &Mutex<VecDeque<LogLine>>,
    line: String,
) {
    let parsed = parse_ansi_line(&line);
    let sanitized = if line.bytes().any(|b| b == 0x1b || b < 0x20 || b == 0x7F) {
        strip_ansi_sequences(&line)
    } else {
        line
    };
    push_bounded(raw_history, sanitized);
    push_bounded(logs, parsed);
}

struct MonitorFinishedGuard<'a>(&'a Arc<(Mutex<bool>, Condvar)>);

impl Drop for MonitorFinishedGuard<'_> {
    fn drop(&mut self) {
        let (lock, cvar) = &**self.0;
        let mut finished = lock_or_recover(lock);
        *finished = true;
        drop(finished);
        cvar.notify_all();
    }
}

/// Process supervisor configuration holding original launch parameters and target endpoint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupervisorConfig {
    /// Original command line parameters used to spawn llama-server.
    pub params: Vec<String>,
    /// Working directory for the process.
    pub cwd: PathBuf,
    /// Optional model name associated with this process.
    pub model_name: Option<String>,
    /// Server endpoint host address.
    pub host: String,
    /// Server endpoint port.
    pub port: u16,
    /// Whether TLS (`https`) is enabled for the server endpoint.
    pub use_tls: bool,
    /// Optional path to the SSL certificate file configured for the server.
    pub ssl_cert_file: Option<PathBuf>,
    /// Optional API key configured for the server.
    pub api_key: Option<String>,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            params: Vec::new(),
            cwd: PathBuf::new(),
            model_name: None,
            host: "127.0.0.1".to_owned(),
            port: 9931,
            use_tls: false,
            ssl_cert_file: None,
            api_key: None,
        }
    }
}

impl SupervisorConfig {
    /// Constructs a `SupervisorConfig` from parameters, working directory, and optional model name,
    /// parsing `--host`, `--port`, TLS flags, and `--api-key` if present in `params`.
    #[must_use]
    pub fn new(params: Vec<String>, cwd: PathBuf, model_name: Option<String>) -> Self {
        let mut host = "127.0.0.1".to_owned();
        let mut port = 9931;
        let mut use_tls = false;
        let mut ssl_cert_file = None;
        let mut api_key = None;

        let mut idx = 0;
        while idx < params.len() {
            if params[idx] == "--host" && idx + 1 < params.len() {
                host.clone_from(&params[idx + 1]);
            } else if params[idx] == "--port"
                && idx + 1 < params.len()
                && let Ok(p) = params[idx + 1].parse::<u16>()
            {
                port = p;
            } else if params[idx] == "--ssl-cert-file" && idx + 1 < params.len() {
                let val = params[idx + 1].trim();
                if !val.is_empty() && val != "none" {
                    ssl_cert_file = Some(PathBuf::from(val));
                    use_tls = true;
                }
            } else if params[idx] == "--ssl-key-file" && idx + 1 < params.len() {
                let val = params[idx + 1].trim();
                if !val.is_empty() && val != "none" {
                    use_tls = true;
                }
            } else if params[idx] == "--api-key" && idx + 1 < params.len() {
                let val = params[idx + 1].trim();
                if !val.is_empty() && val != "disabled" {
                    api_key = Some(val.to_owned());
                }
            } else if params[idx] == "--api-key-file" && idx + 1 < params.len() {
                let val = params[idx + 1].trim();
                if !val.is_empty()
                    && val != "none"
                    && api_key.is_none()
                    && let Some(resolved) = crate::control::read_api_key_file(Path::new(val))
                {
                    api_key = Some(resolved);
                }
            }
            idx += 1;
        }

        Self {
            params,
            cwd,
            model_name,
            host,
            port,
            use_tls,
            ssl_cert_file,
            api_key,
        }
    }

    /// Constructs a `SupervisorConfig` from launch parameters and a `global_config` snapshot.
    #[must_use]
    pub fn from_launch<S: std::hash::BuildHasher>(
        params: Vec<String>,
        cwd: PathBuf,
        model_name: Option<String>,
        global_config: &std::collections::HashMap<String, serde_json::Value, S>,
    ) -> Self {
        let mut config = Self::new(params, cwd, model_name);
        let get_global_long = |key: &str| -> Option<&serde_json::Value> {
            global_config
                .get("llama-server-long")
                .and_then(|l| l.get(key))
                .or_else(|| global_config.get(key))
        };

        let has_host_arg = config.params.windows(2).any(|w| w[0] == "--host");
        if !has_host_arg
            && let Some(h) = get_global_long("host").and_then(|v| v.as_str())
            && !h.trim().is_empty()
        {
            config.host = h.trim().to_owned();
        }

        let has_port_arg = config
            .params
            .windows(2)
            .any(|w| w[0] == "--port" && w[1].parse::<u16>().is_ok());
        if !has_port_arg && let Some(p_val) = get_global_long("port") {
            if let Some(p) = p_val.as_u64().and_then(|n| u16::try_from(n).ok()) {
                config.port = p;
            } else if let Some(p_str) = p_val.as_str()
                && let Ok(p) = p_str.trim().parse::<u16>()
            {
                config.port = p;
            }
        }

        if config.ssl_cert_file.is_none()
            && let Some(cert) = get_global_long("ssl-cert-file").and_then(|v| v.as_str())
        {
            let trimmed = cert.trim();
            if !trimmed.is_empty() && trimmed != "none" {
                config.ssl_cert_file = Some(PathBuf::from(trimmed));
                config.use_tls = true;
            }
        }

        if !config.use_tls
            && let Some(key) = get_global_long("ssl-key-file").and_then(|v| v.as_str())
        {
            let trimmed = key.trim();
            if !trimmed.is_empty() && trimmed != "none" {
                config.use_tls = true;
            }
        }

        if config.api_key.is_none() {
            config.api_key = crate::control::resolve_api_key_from_config(global_config);
        }

        config
    }
}

/// A single styled fragment within a log line.
#[derive(Clone, Debug)]
pub struct StyledSpan {
    /// String slice text.
    pub text: String,
    /// Terminal character style details.
    pub style: Style,
}

/// A parsed log line containing one or more styled spans.
#[derive(Clone, Debug)]
pub struct LogLine {
    /// The constituent styled spans.
    pub spans: Vec<StyledSpan>,
}

/// Runtime indicators and resource utilization metrics of the active llama-server.
#[derive(Clone, Debug, Default)]
pub struct ServerMetrics {
    /// Server status string (e.g., "LOADING", "RUNNING", "HEALTHY", "UNHEALTHY", "RECOVERING", "STOPPED", "ERROR").
    pub status: String,
    /// Subprocess PID if available.
    pub pid: Option<u32>,
    /// Flag indicating if server is running in Router Mode.
    pub is_router: bool,
    /// Maximum models capacity configured in Router Mode.
    pub max_models: Option<usize>,
    /// Name of the active model currently routed.
    pub active_model: Option<String>,
    /// Port number the server is listening on.
    pub active_port: Option<u16>,
    /// Used and total VRAM in MiB.
    pub vram_usage: Option<(u64, u64)>,
    /// Used and total system RAM in MiB.
    pub ram_usage: Option<(u64, u64)>,
}

/// Subprocess manager wrapper orchestrating log streaming and metric updates.
pub struct ActiveServer {
    /// Shared reference to the child subprocess.
    pub child: Arc<Mutex<Child>>,
    /// Shared buffer of parsed log lines.
    pub logs: Arc<Mutex<VecDeque<LogLine>>>,
    /// Shared buffer of raw stdout/stderr outputs.
    pub raw_history: Arc<Mutex<VecDeque<String>>>,
    /// Shared running state indicator.
    pub is_running: Arc<Mutex<bool>>,
    /// Shared metrics instance.
    pub metrics: Arc<Mutex<ServerMetrics>>,
    /// Process supervisor configuration holding original launch parameters and target endpoint.
    pub config: SupervisorConfig,
    /// Flag indicating whether server stop was manually requested.
    pub manual_stop: Arc<Mutex<bool>>,
    /// Flag indicating whether a cancellation request (F4) is currently in progress.
    pub cancel_in_progress: Arc<std::sync::atomic::AtomicBool>,
    /// Flag indicating whether an unrecoverable CLI/config error was detected in log output.
    pub fatal_error_detected: Arc<std::sync::atomic::AtomicBool>,
    /// Synchronization flag notified when the `monitor_status` background thread exits.
    pub monitor_finished: Arc<(Mutex<bool>, Condvar)>,
}

/// Type alias for [`ActiveServer`].
pub type LogStream = ActiveServer;

impl std::fmt::Debug for ActiveServer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActiveServer")
            .field("logs", &self.logs)
            .field("raw_history", &self.raw_history)
            .field("is_running", &self.is_running)
            .field("metrics", &self.metrics)
            .field("config", &self.config)
            .field("manual_stop", &self.manual_stop)
            .field("cancel_in_progress", &self.cancel_in_progress)
            .field("fatal_error_detected", &self.fatal_error_detected)
            .field("monitor_finished", &self.monitor_finished)
            .finish_non_exhaustive()
    }
}

impl Drop for ActiveServer {
    fn drop(&mut self) {
        self.kill();
    }
}

impl ActiveServer {
    /// Spawns a new llama-server subprocess and launches streaming threads.
    ///
    /// # Errors
    ///
    /// Returns `std::io::Error` if command parameters are empty, the subprocess fails to spawn,
    /// or IO pipes cannot be captured.
    pub fn spawn(
        params: &[String],
        cwd: &Path,
        model_name: Option<String>,
        event_tx: Option<std::sync::mpsc::Sender<crate::tui::TuiEvent>>,
    ) -> Result<Self, std::io::Error> {
        let config = SupervisorConfig::new(params.to_vec(), cwd.to_path_buf(), model_name);
        Self::spawn_supervised(config, event_tx)
    }

    /// Spawns a new process managed by the process supervisor using the provided [`SupervisorConfig`].
    ///
    /// # Errors
    ///
    /// Returns `std::io::Error` if `config.params` is empty, the subprocess fails to spawn,
    /// or IO pipes cannot be captured.
    pub fn spawn_supervised(
        config: SupervisorConfig,
        event_tx: Option<std::sync::mpsc::Sender<crate::tui::TuiEvent>>,
    ) -> Result<Self, std::io::Error> {
        if config.params.is_empty() || config.params[0].trim().is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Cannot spawn server: empty command parameters",
            ));
        }

        let mut cmd = Command::new(&config.params[0]);
        cmd.args(&config.params[1..])
            .current_dir(&config.cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mut child = cmd.spawn()?;
        crate::launcher::add_active_pid(child.id());

        let stdout = if let Some(out) = child.stdout.take() {
            out
        } else {
            let _ = child.kill();
            let _ = child.wait();
            crate::launcher::remove_active_pid(child.id());
            return Err(std::io::Error::other("Failed to capture stdout"));
        };
        let stderr = if let Some(err) = child.stderr.take() {
            err
        } else {
            let _ = child.kill();
            let _ = child.wait();
            crate::launcher::remove_active_pid(child.id());
            return Err(std::io::Error::other("Failed to capture stderr"));
        };

        let logs = Arc::new(Mutex::new(VecDeque::new()));
        let raw_history = Arc::new(Mutex::new(VecDeque::new()));
        let is_running = Arc::new(Mutex::new(true));
        let manual_stop = Arc::new(Mutex::new(false));
        let cancel_in_progress = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let fatal_error_detected = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let monitor_finished = Arc::new((Mutex::new(false), Condvar::new()));
        let is_router = config.params.iter().any(|arg| arg == "--models-preset");

        let mut max_models = None;
        let mut idx = 0;
        while idx < config.params.len() {
            if config.params[idx] == "--models-max" && idx + 1 < config.params.len() {
                max_models = config.params[idx + 1].parse().ok();
            }
            idx += 1;
        }

        let metrics = Arc::new(Mutex::new(ServerMetrics {
            status: "LOADING".to_owned(),
            pid: Some(child.id()),
            is_router,
            max_models,
            active_model: if is_router {
                None
            } else {
                config.model_name.clone()
            },
            active_port: Some(config.port),
            vram_usage: None,
            ram_usage: None,
        }));

        let child = Arc::new(Mutex::new(child));
        let port_to_model = Arc::new(Mutex::new(std::collections::HashMap::new()));

        // Spawn status monitoring thread
        {
            let is_running = Arc::clone(&is_running);
            let metrics = Arc::clone(&metrics);
            let child_ref = Arc::clone(&child);
            let config_clone = config.clone();
            let manual_stop_clone = Arc::clone(&manual_stop);
            let fatal_error_clone = Arc::clone(&fatal_error_detected);
            let logs_clone = Arc::clone(&logs);
            let raw_history_clone = Arc::clone(&raw_history);
            let monitor_finished_clone = Arc::clone(&monitor_finished);
            let port_to_model_clone = Arc::clone(&port_to_model);
            let event_tx_clone = event_tx.clone();
            thread::spawn(move || {
                Self::monitor_status(
                    &is_running,
                    &metrics,
                    &child_ref,
                    &config_clone,
                    &manual_stop_clone,
                    &fatal_error_clone,
                    &logs_clone,
                    &raw_history_clone,
                    &monitor_finished_clone,
                    &port_to_model_clone,
                    event_tx_clone,
                );
            });
        }

        // Spawn stdout thread
        {
            let logs = Arc::clone(&logs);
            let raw_history = Arc::clone(&raw_history);
            let event_tx = event_tx.clone();
            let metrics = Arc::clone(&metrics);
            let fatal_error = Arc::clone(&fatal_error_detected);
            let port_to_model = Arc::clone(&port_to_model);
            thread::spawn(move || {
                let reader = BufReader::new(stdout);
                consume_log_reader(
                    reader,
                    &metrics,
                    &logs,
                    &raw_history,
                    &fatal_error,
                    &port_to_model,
                    event_tx.as_ref(),
                );
            });
        }

        // Spawn stderr thread
        {
            let logs = Arc::clone(&logs);
            let raw_history = Arc::clone(&raw_history);
            let event_tx = event_tx;
            let metrics = Arc::clone(&metrics);
            let fatal_error = Arc::clone(&fatal_error_detected);
            let port_to_model = Arc::clone(&port_to_model);
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                consume_log_reader(
                    reader,
                    &metrics,
                    &logs,
                    &raw_history,
                    &fatal_error,
                    &port_to_model,
                    event_tx.as_ref(),
                );
            });
        }

        Ok(Self {
            child,
            logs,
            raw_history,
            is_running,
            metrics,
            config,
            manual_stop,
            cancel_in_progress,
            fatal_error_detected,
            monitor_finished,
        })
    }

    #[allow(
        clippy::too_many_lines,
        clippy::too_many_arguments,
        clippy::needless_pass_by_value
    )]
    fn monitor_status(
        is_running: &Arc<Mutex<bool>>,
        metrics: &Arc<Mutex<ServerMetrics>>,
        child_ref: &Arc<Mutex<Child>>,
        config: &SupervisorConfig,
        manual_stop: &Arc<Mutex<bool>>,
        fatal_error_detected: &Arc<std::sync::atomic::AtomicBool>,
        logs: &Arc<Mutex<VecDeque<LogLine>>>,
        raw_history: &Arc<Mutex<VecDeque<String>>>,
        monitor_finished: &Arc<(Mutex<bool>, Condvar)>,
        port_to_model: &Arc<Mutex<std::collections::HashMap<u16, String>>>,
        event_tx: Option<std::sync::mpsc::Sender<crate::tui::TuiEvent>>,
    ) {
        let _finished_guard = MonitorFinishedGuard(monitor_finished);
        let mut sys = sysinfo::System::new_with_specifics(sysinfo::RefreshKind::nothing()).ok();
        let mut vram_counter = 0u64;
        let mut detected_backend: Option<VramBackend> = None;
        let mut backend_failures: usize = 0;
        let mut crash_times: VecDeque<Instant> = VecDeque::new();
        let mut healthy_since: Option<Instant> = None;
        let mut consecutive_unhealthy: u32 = 0;

        while *lock_or_recover(is_running) {
            let exit_status = {
                let mut child_lock = lock_or_recover(child_ref);
                child_lock.try_wait()
            };

            let exit_occurred = match exit_status {
                Ok(Some(_status)) => true,
                Err(_) => true,
                Ok(None) => false,
            };

            if exit_occurred {
                if *lock_or_recover(manual_stop) {
                    let pid = lock_or_recover(child_ref).id();
                    crate::launcher::remove_active_pid(pid);
                    "STOPPED".clone_into(&mut lock_or_recover(metrics).status);
                    *lock_or_recover(is_running) = false;
                    break;
                }

                // Allow stdout/stderr reader threads a brief moment to flush trailing diagnostics
                thread::sleep(Duration::from_millis(50));

                if *lock_or_recover(manual_stop) {
                    let pid = lock_or_recover(child_ref).id();
                    crate::launcher::remove_active_pid(pid);
                    "STOPPED".clone_into(&mut lock_or_recover(metrics).status);
                    *lock_or_recover(is_running) = false;
                    break;
                }

                // Check for fatal configuration / CLI arguments / model loading error
                let fatal_in_logs = lock_or_recover(logs)
                    .iter()
                    .any(log_line_is_fatal_cli_error);
                if fatal_error_detected.load(std::sync::atomic::Ordering::SeqCst) || fatal_in_logs {
                    fatal_error_detected.store(true, std::sync::atomic::Ordering::SeqCst);
                    let pid = lock_or_recover(child_ref).id();
                    crate::launcher::remove_active_pid(pid);

                    let fatal_msg =
                        "[SUPERVISOR] Fatal configuration or model loading error detected. Auto-restart aborted."
                            .to_owned();
                    push_log_line(raw_history, logs, fatal_msg);
                    "ERROR".clone_into(&mut lock_or_recover(metrics).status);
                    if let Some(ref tx) = event_tx {
                        let _ = tx.send(crate::tui::TuiEvent::LogReceived);
                    }
                    *lock_or_recover(is_running) = false;
                    break;
                }

                healthy_since = None;
                consecutive_unhealthy = 0;

                if record_crash_and_check_limit(
                    &mut crash_times,
                    Instant::now(),
                    CRASH_LOOP_WINDOW,
                    MAX_CRASH_RESTARTS,
                ) {
                    let pid = lock_or_recover(child_ref).id();
                    crate::launcher::remove_active_pid(pid);

                    let loop_msg =
                        "[SUPERVISOR] Process crashed repeatedly within seconds. Auto-restart aborted to prevent crash loop."
                            .to_owned();
                    push_log_line(raw_history, logs, loop_msg);
                    "ERROR".clone_into(&mut lock_or_recover(metrics).status);
                    if let Some(ref tx) = event_tx {
                        let _ = tx.send(crate::tui::TuiEvent::LogReceived);
                    }
                    *lock_or_recover(is_running) = false;
                    break;
                }

                // Unexpected process exit & manual_stop == false => Auto-recovery!
                "RECOVERING".clone_into(&mut lock_or_recover(metrics).status);

                let supervisor_msg =
                    "[SUPERVISOR] Process crash detected. Auto-restarting with original parameters..."
                        .to_owned();
                push_log_line(raw_history, logs, supervisor_msg);
                if let Some(ref tx) = event_tx {
                    let _ = tx.send(crate::tui::TuiEvent::LogReceived);
                }

                let old_pid = lock_or_recover(child_ref).id();
                crate::launcher::remove_active_pid(old_pid);

                if *lock_or_recover(manual_stop) || !*lock_or_recover(is_running) {
                    break;
                }

                // Re-spawn process using EXACT original parameters (`params` and `cwd`) stored in `SupervisorConfig`
                let mut cmd = Command::new(&config.params[0]);
                cmd.args(&config.params[1..])
                    .current_dir(&config.cwd)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped());

                match cmd.spawn() {
                    Ok(mut new_child) => {
                        let new_pid = new_child.id();
                        let stdout = new_child.stdout.take();
                        let stderr = new_child.stderr.take();

                        {
                            let mut child_lock = lock_or_recover(child_ref);
                            if *lock_or_recover(manual_stop) || !*lock_or_recover(is_running) {
                                drop(child_lock);
                                crate::launcher::terminate_process_tree(new_pid);
                                let _ = new_child.wait();
                                break;
                            }
                            crate::launcher::add_active_pid(new_pid);
                            lock_or_recover(metrics).pid = Some(new_pid);
                            *child_lock = new_child;
                        }

                        lock_or_recover(port_to_model).clear();

                        // Re-attach stdout stream reader
                        if let Some(out) = stdout {
                            let logs_c = Arc::clone(logs);
                            let raw_history_c = Arc::clone(raw_history);
                            let fatal_error_c = Arc::clone(fatal_error_detected);
                            let port_to_model_c = Arc::clone(port_to_model);
                            let event_tx_c = event_tx.clone();
                            let metrics_c = Arc::clone(metrics);
                            thread::spawn(move || {
                                let reader = BufReader::new(out);
                                consume_log_reader(
                                    reader,
                                    &metrics_c,
                                    &logs_c,
                                    &raw_history_c,
                                    &fatal_error_c,
                                    &port_to_model_c,
                                    event_tx_c.as_ref(),
                                );
                            });
                        }

                        // Re-attach stderr stream reader
                        if let Some(err) = stderr {
                            let logs_c = Arc::clone(logs);
                            let raw_history_c = Arc::clone(raw_history);
                            let fatal_error_c = Arc::clone(fatal_error_detected);
                            let port_to_model_c = Arc::clone(port_to_model);
                            let event_tx_c = event_tx.clone();
                            let metrics_c = Arc::clone(metrics);
                            thread::spawn(move || {
                                let reader = BufReader::new(err);
                                consume_log_reader(
                                    reader,
                                    &metrics_c,
                                    &logs_c,
                                    &raw_history_c,
                                    &fatal_error_c,
                                    &port_to_model_c,
                                    event_tx_c.as_ref(),
                                );
                            });
                        }
                    }
                    Err(e) => {
                        let err_msg = format!("[SUPERVISOR] Auto-restart failed: {e}");
                        push_log_line(raw_history, logs, err_msg);
                        "ERROR".clone_into(&mut lock_or_recover(metrics).status);
                        *lock_or_recover(is_running) = false;
                        break;
                    }
                }
                // Sleep briefly before resuming monitoring loop, waking early on stop
                for _ in 0..5 {
                    if !*lock_or_recover(is_running) || *lock_or_recover(manual_stop) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(100));
                }
                continue;
            }

            if !*lock_or_recover(is_running) {
                break;
            }

            // Child is alive and running: query health status via REST API polling
            let health_target = crate::control::EndpointTarget {
                host: config.host.clone(),
                port: config.port,
                use_tls: config.use_tls,
                ssl_cert_file: config.ssl_cert_file.clone(),
                api_key: config.api_key.clone(),
            };
            let health = crate::health::check_health_target(&health_target);
            // Guard against race: kill() may have set is_running=false and status="STOPPED"
            // while check_health_target() was blocking. Do not overwrite "STOPPED" in that case.
            if *lock_or_recover(is_running) {
                let mut m_lock = lock_or_recover(metrics);
                match health {
                    crate::health::HealthState::Healthy => {
                        consecutive_unhealthy = 0;
                        let started = *healthy_since.get_or_insert_with(Instant::now);
                        if started.elapsed() >= HEALTHY_RESET_DURATION {
                            crash_times.clear();
                        }
                        "HEALTHY".clone_into(&mut m_lock.status);
                    }
                    crate::health::HealthState::Loading => {
                        consecutive_unhealthy = 0;
                        healthy_since = None;
                        "LOADING".clone_into(&mut m_lock.status);
                    }
                    crate::health::HealthState::Unhealthy => {
                        consecutive_unhealthy = consecutive_unhealthy.saturating_add(1);
                        if m_lock.status != "LOADING"
                            && m_lock.status != "RECOVERING"
                            && (m_lock.status != "HEALTHY" || consecutive_unhealthy >= 3)
                        {
                            healthy_since = None;
                            "UNHEALTHY".clone_into(&mut m_lock.status);
                        }
                    }
                    crate::health::HealthState::Recovering => {
                        consecutive_unhealthy = 0;
                        healthy_since = None;
                        "RECOVERING".clone_into(&mut m_lock.status);
                    }
                }
            }

            // Query RAM and VRAM usage every 2 seconds
            if vram_counter.is_multiple_of(2) {
                let ram_usage = sys.as_mut().map(|s| {
                    s.refresh_memory();
                    let total_ram = s.total_memory() / 1024 / 1024;
                    let used_ram = s.used_memory() / 1024 / 1024;
                    (used_ram, total_ram)
                });
                let vram = match detected_backend {
                    Some(VramBackend::Disabled) => {
                        // Retry probing every 60 seconds (30 * 2s ticks) in case a driver recovered
                        if vram_counter.is_multiple_of(60) {
                            detected_backend = None;
                            backend_failures = 0;
                        }
                        None
                    }
                    Some(b) => {
                        let res = query_vram_from_backend(b);
                        if res.is_none() {
                            backend_failures += 1;
                            if backend_failures >= 3 {
                                detected_backend = Some(VramBackend::Disabled);
                            }
                        } else {
                            backend_failures = 0;
                        }
                        res
                    }
                    None => {
                        let (res, b) = probe_and_query_vram();
                        if let Some(backend) = b {
                            detected_backend = Some(backend);
                            backend_failures = 0;
                        } else {
                            backend_failures += 1;
                            if backend_failures >= 3 {
                                detected_backend = Some(VramBackend::Disabled);
                            }
                        }
                        res
                    }
                };
                if *lock_or_recover(is_running) {
                    let mut m_lock = lock_or_recover(metrics);
                    m_lock.ram_usage = ram_usage;
                    m_lock.vram_usage = vram;
                }
            }
            vram_counter = vram_counter.wrapping_add(1);

            for _ in 0..10 {
                if !*lock_or_recover(is_running) {
                    break;
                }
                thread::sleep(Duration::from_millis(100));
            }
        }
    }

    /// Kills the active server subprocess, waits briefly for the monitor thread to exit,
    /// and cleans up its tracking PID.
    pub fn kill(&mut self) {
        *lock_or_recover(&self.manual_stop) = true;

        let was_running = {
            let mut running = lock_or_recover(&self.is_running);
            let prev = *running;
            *running = false;
            prev
        };
        if !was_running {
            return;
        }

        "STOPPED".clone_into(&mut lock_or_recover(&self.metrics).status);

        let pid = {
            let mut child = lock_or_recover(&self.child);
            let pid = child.id();
            if matches!(child.try_wait(), Ok(None)) {
                crate::launcher::terminate_process_tree(pid);
                let _ = child.wait();
            }
            pid
        };
        crate::launcher::remove_active_pid(pid);

        let (lock, cvar) = &*self.monitor_finished;
        let guard = lock_or_recover(lock);
        let _ = cvar.wait_timeout_while(guard, MONITOR_EXIT_WAIT_TIMEOUT, |finished| !*finished);
    }
}

fn read_lossy_line<R: BufRead>(reader: &mut R, buf: &mut Vec<u8>) -> std::io::Result<usize> {
    buf.clear();
    let mut total_read = 0usize;
    let mut discarding = false;

    loop {
        let available = match reader.fill_buf() {
            Ok([]) => break,
            Ok(slice) => slice,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };

        if let Some(newline_pos) = available.iter().position(|&b| b == b'\n') {
            let chunk_len = newline_pos + 1;
            if !discarding {
                let remaining = MAX_LOG_LINE_BYTES.saturating_sub(buf.len());
                let to_take = chunk_len.min(remaining);
                buf.extend_from_slice(&available[..to_take]);
            }
            reader.consume(chunk_len);
            total_read = total_read.saturating_add(chunk_len);
            break;
        }

        let chunk_len = available.len();
        if !discarding {
            let remaining = MAX_LOG_LINE_BYTES.saturating_sub(buf.len());
            let to_take = chunk_len.min(remaining);
            buf.extend_from_slice(&available[..to_take]);
            if buf.len() >= MAX_LOG_LINE_BYTES {
                discarding = true;
            }
        }
        reader.consume(chunk_len);
        total_read = total_read.saturating_add(chunk_len);
    }

    Ok(total_read)
}

fn consume_log_reader<R: BufRead>(
    mut reader: R,
    metrics: &Mutex<ServerMetrics>,
    logs: &Mutex<VecDeque<LogLine>>,
    raw_history: &Mutex<VecDeque<String>>,
    fatal_error_detected: &std::sync::atomic::AtomicBool,
    port_to_model: &Mutex<std::collections::HashMap<u16, String>>,
    event_tx: Option<&std::sync::mpsc::Sender<crate::tui::TuiEvent>>,
) {
    let mut buf = Vec::with_capacity(512);
    while let Ok(read_bytes) = read_lossy_line(&mut reader, &mut buf) {
        if read_bytes == 0 {
            break;
        }
        while buf.last().is_some_and(|&b| b == b'\n' || b == b'\r') {
            buf.pop();
        }
        let line = String::from_utf8_lossy(&buf).into_owned();
        let clean_line = strip_ansi_sequences(&line);

        if is_fatal_cli_error(&clean_line) {
            fatal_error_detected.store(true, std::sync::atomic::Ordering::SeqCst);
        }

        if clean_line.contains("update_slots: all slots are idle") {
            continue;
        }

        let startup = parse_startup_status(&clean_line);
        let instance = parse_spawning_instance(&clean_line);
        let active = parse_active_model(&clean_line);
        let child_activity = {
            let map = lock_or_recover(port_to_model);
            parse_child_port_activity(&clean_line, &map)
        };

        if startup || instance.is_some() || active.is_some() || child_activity.is_some() {
            let mut m_lock = lock_or_recover(metrics);
            if startup && m_lock.status == "LOADING" {
                "HEALTHY".clone_into(&mut m_lock.status);
            }
            if let Some((model, port)) = instance {
                if port > 0 {
                    lock_or_recover(port_to_model).insert(port, model.clone());
                }
                m_lock.active_model = Some(model);
                m_lock.active_port = Some(port);
                "HEALTHY".clone_into(&mut m_lock.status);
            } else if let Some(model) = active {
                m_lock.active_model = Some(model);
                if m_lock.status == "LOADING" {
                    "HEALTHY".clone_into(&mut m_lock.status);
                }
            } else if let Some((model, port)) = child_activity {
                m_lock.active_model = Some(model);
                m_lock.active_port = Some(port);
                if m_lock.status == "LOADING" {
                    "HEALTHY".clone_into(&mut m_lock.status);
                }
            }
        }

        if clean_line.contains("proxy_reques: proxying request to model") {
            continue;
        }
        push_log_line(raw_history, logs, line);
        if let Some(tx) = event_tx {
            let _ = tx.send(crate::tui::TuiEvent::LogReceived);
        }
    }
}

/// Consumes a buffered log reader synchronously into `logs`, `raw_history`, and `metrics`
/// for integration testing.
pub fn consume_log_reader_for_test<R: BufRead>(
    reader: R,
    logs: &Mutex<VecDeque<LogLine>>,
    raw_history: &Mutex<VecDeque<String>>,
    metrics: &Mutex<ServerMetrics>,
) {
    let fatal_error_detected = std::sync::atomic::AtomicBool::new(false);
    let port_to_model = Mutex::new(std::collections::HashMap::new());
    consume_log_reader(
        reader,
        metrics,
        logs,
        raw_history,
        &fatal_error_detected,
        &port_to_model,
        None,
    );
}

/// Records a crash timestamp into `crash_times`, evicts timestamps older than `window`,
/// and returns `true` when the restart budget (`max_restarts`) is exhausted.
#[must_use]
pub fn record_crash_and_check_limit(
    crash_times: &mut VecDeque<Instant>,
    now: Instant,
    window: Duration,
    max_restarts: usize,
) -> bool {
    while let Some(&oldest) = crash_times.front() {
        if now.saturating_duration_since(oldest) > window {
            crash_times.pop_front();
        } else {
            break;
        }
    }
    crash_times.push_back(now);
    crash_times.len() >= max_restarts
}

enum SanitizedToken<'a> {
    Text(&'a str),
    Tab,
    Csi { params: &'a str, final_byte: u8 },
}

fn scan_sanitized_tokens(input: &str, mut on_token: impl FnMut(SanitizedToken<'_>)) {
    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    let mut text_start = 0;

    while i < len {
        let b = bytes[i];
        if b == 0x1b {
            if i > text_start {
                on_token(SanitizedToken::Text(&input[text_start..i]));
            }
            if i + 1 >= len {
                i += 1;
            } else {
                match bytes[i + 1] {
                    b'[' => {
                        i += 2;
                        let params_start = i;
                        while i < len && !(0x40..=0x7E).contains(&bytes[i]) {
                            i += 1;
                        }
                        if i < len {
                            let final_byte = bytes[i];
                            let params = &input[params_start..i];
                            i += 1;
                            on_token(SanitizedToken::Csi { params, final_byte });
                        }
                    }
                    b']' => {
                        i += 2;
                        while i < len {
                            if bytes[i] == 0x07 {
                                i += 1;
                                break;
                            }
                            if bytes[i] == 0x1b && i + 1 < len && bytes[i + 1] == b'\\' {
                                i += 2;
                                break;
                            }
                            i += 1;
                        }
                    }
                    b'P' | b'X' | b'^' | b'_' => {
                        i += 2;
                        while i < len {
                            if bytes[i] == 0x1b && i + 1 < len && bytes[i + 1] == b'\\' {
                                i += 2;
                                break;
                            }
                            i += 1;
                        }
                    }
                    next if (0x20..=0x2F).contains(&next) => {
                        i += 2;
                        while i < len && (0x20..=0x2F).contains(&bytes[i]) {
                            i += 1;
                        }
                        if i < len && (0x30..=0x7E).contains(&bytes[i]) {
                            i += 1;
                        }
                    }
                    next if next < 0x80 => {
                        i += 2;
                    }
                    _ => {
                        i += 1;
                    }
                }
            }
            text_start = i;
        } else if b == b'\t' {
            if i > text_start {
                on_token(SanitizedToken::Text(&input[text_start..i]));
            }
            on_token(SanitizedToken::Tab);
            i += 1;
            text_start = i;
        } else if b < 0x20 || b == 0x7F {
            if i > text_start {
                on_token(SanitizedToken::Text(&input[text_start..i]));
            }
            i += 1;
            text_start = i;
        } else {
            i += 1;
        }
    }

    if len > text_start {
        on_token(SanitizedToken::Text(&input[text_start..len]));
    }
}

/// Strips CSI, OSC, DCS/SOS/PM/APC, 2-byte ESC sequences, and unsafe C0 control characters
/// from a string slice (expanding tabs to 4 spaces).
#[must_use]
pub fn strip_ansi_sequences(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    scan_sanitized_tokens(input, |tok| match tok {
        SanitizedToken::Text(s) => out.push_str(s),
        SanitizedToken::Tab => out.push_str("    "),
        SanitizedToken::Csi { .. } => {}
    });
    out
}

/// Checks if a log line indicates an unrecoverable configuration or CLI error that cannot succeed on auto-restart.
#[must_use]
pub fn is_fatal_cli_error(line: &str) -> bool {
    let stripped = strip_ansi_sequences(line);
    let lower = stripped.to_lowercase();
    lower.contains("error: invalid argument")
        || lower.contains("error: unknown option")
        || lower.contains("error: unrecognized option")
        || lower.contains("unrecognized command line option")
        || lower.contains("unknown argument")
        || lower.contains("failed to open gguf file")
        || lower.contains("error loading model")
        || lower.contains("failed to load model")
}

fn log_line_is_fatal_cli_error(line: &LogLine) -> bool {
    let total_len: usize = line.spans.iter().map(|s| s.text.len()).sum();
    let mut plain = String::with_capacity(total_len);
    for span in &line.spans {
        plain.push_str(&span.text);
    }
    is_fatal_cli_error(&plain)
}

/// Checks if any parsed [`LogLine`] contains an unrecoverable CLI or model loading error.
#[must_use]
pub fn logs_contain_fatal_cli_error(logs: &[LogLine]) -> bool {
    logs.iter().any(log_line_is_fatal_cli_error)
}

/// Parse a line containing ANSI escape sequences into styled spans.
///
/// Supports SGR codes: reset (0), bold/attributes, basic colors 30-37/40-47/90-97,
/// 256-color (`38;5;N` / `48;5;N`), and `TrueColor` (`38;2;R;G;B` / `48;2;R;G;B`),
/// while neutralizing non-SGR CSI, OSC, DCS/SOS/PM/APC, 2-byte ESC, and unsafe C0 control chars.
#[must_use]
pub fn parse_ansi_line(input: &str) -> LogLine {
    let mut spans = Vec::new();
    let mut current_style = Style::default();
    let mut current_text = String::new();

    scan_sanitized_tokens(input, |tok| match tok {
        SanitizedToken::Text(s) => current_text.push_str(s),
        SanitizedToken::Tab => current_text.push_str("    "),
        SanitizedToken::Csi { params, final_byte } => {
            if final_byte == b'm' {
                if !current_text.is_empty() {
                    spans.push(StyledSpan {
                        text: std::mem::take(&mut current_text),
                        style: current_style,
                    });
                }
                current_style = apply_sgr(params, current_style);
            }
        }
    });

    if !current_text.is_empty() {
        spans.push(StyledSpan {
            text: current_text,
            style: current_style,
        });
    }

    // If the line was completely empty (no text at all), push an empty span
    if spans.is_empty() {
        spans.push(StyledSpan {
            text: String::new(),
            style: Style::default(),
        });
    }

    LogLine { spans }
}

/// Apply SGR (Select Graphic Rendition) parameter codes to an existing style.
#[must_use]
pub fn apply_sgr(params: &str, base: Style) -> Style {
    let mut style = base;
    let codes: Vec<&str> = params.split(';').collect();
    let mut idx = 0;

    while idx < codes.len() {
        let code = codes[idx].parse::<u16>().unwrap_or(0);
        match code {
            0 => style = Style::default(),
            1 => style = style.add_modifier(Modifier::BOLD),
            2 => style = style.add_modifier(Modifier::DIM),
            3 => style = style.add_modifier(Modifier::ITALIC),
            4 => style = style.add_modifier(Modifier::UNDERLINED),
            7 => style = style.add_modifier(Modifier::REVERSED),
            9 => style = style.add_modifier(Modifier::CROSSED_OUT),

            // Standard foreground colors
            30 => style = style.fg(Color::Black),
            31 => style = style.fg(Color::Red),
            32 => style = style.fg(Color::Green),
            33 => style = style.fg(Color::Yellow),
            34 => style = style.fg(Color::Blue),
            35 => style = style.fg(Color::Magenta),
            36 => style = style.fg(Color::Cyan),
            37 | 97 => style = style.fg(Color::White),
            39 => style = style.fg(Color::Reset),

            // Bright foreground colors
            90 => style = style.fg(Color::DarkGray),
            91 => style = style.fg(Color::LightRed),
            92 => style = style.fg(Color::LightGreen),
            93 => style = style.fg(Color::LightYellow),
            94 => style = style.fg(Color::LightBlue),
            95 => style = style.fg(Color::LightMagenta),
            96 => style = style.fg(Color::LightCyan),

            // Standard background colors
            40 => style = style.bg(Color::Black),
            41 => style = style.bg(Color::Red),
            42 => style = style.bg(Color::Green),
            43 => style = style.bg(Color::Yellow),
            44 => style = style.bg(Color::Blue),
            45 => style = style.bg(Color::Magenta),
            46 => style = style.bg(Color::Cyan),
            47 => style = style.bg(Color::White),
            49 => style = style.bg(Color::Reset),

            // 256-color: 38;5;N (fg) or 48;5;N (bg)
            38 if idx + 2 < codes.len() && codes[idx + 1] == "5" => {
                if let Ok(n) = codes[idx + 2].parse::<u8>() {
                    style = style.fg(Color::Indexed(n));
                }
                idx += 2;
            }
            48 if idx + 2 < codes.len() && codes[idx + 1] == "5" => {
                if let Ok(n) = codes[idx + 2].parse::<u8>() {
                    style = style.bg(Color::Indexed(n));
                }
                idx += 2;
            }

            // TrueColor: 38;2;R;G;B (fg) or 48;2;R;G;B (bg)
            38 if idx + 4 < codes.len() && codes[idx + 1] == "2" => {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    codes[idx + 2].parse::<u8>(),
                    codes[idx + 3].parse::<u8>(),
                    codes[idx + 4].parse::<u8>(),
                ) {
                    style = style.fg(Color::Rgb(r, g, b));
                }
                idx += 4;
            }
            48 if idx + 4 < codes.len() && codes[idx + 1] == "2" => {
                if let (Ok(r), Ok(g), Ok(b)) = (
                    codes[idx + 2].parse::<u8>(),
                    codes[idx + 3].parse::<u8>(),
                    codes[idx + 4].parse::<u8>(),
                ) {
                    style = style.bg(Color::Rgb(r, g, b));
                }
                idx += 4;
            }

            _ => {} // ignore unknown codes
        }
        idx += 1;
    }

    style
}
/// Parses log lines to check if the server startup has completed successfully.
#[must_use]
pub fn parse_startup_status(line: &str) -> bool {
    line.contains("HTTP server running")
        || line.contains("binding port")
        || line.contains("Available models")
        || line.contains("running without SSL")
}

/// Parses log lines to extract routed model name and port number in Router Mode.
#[must_use]
pub fn parse_spawning_instance(line: &str) -> Option<(String, u16)> {
    if let Some(pos) = line.find("spawning server instance with name=") {
        let rest = &line[pos + 35..];
        let parts: Vec<&str> = rest.split_whitespace().collect();
        if let Some(&model) = parts.first() {
            let mut port = None;
            for i in 0..parts.len() {
                if parts[i] == "port" && i + 1 < parts.len() {
                    port = parts[i + 1].parse::<u16>().ok();
                }
            }
            return Some((model.to_owned(), port.unwrap_or(0)));
        }
    }
    None
}

/// Parses log lines to extract the active model name.
#[must_use]
pub fn parse_active_model(line: &str) -> Option<String> {
    for prefix in [
        "ensure_model: waiting until model name=",
        "loading queued model name=",
        "proxy_reques: proxying request to model ",
        "spawning server instance with name=",
    ] {
        if let Some(pos) = line.find(prefix) {
            let rest = &line[pos + prefix.len()..];
            if let Some(model) = rest.split_whitespace().next() {
                return Some(model.to_owned());
            }
        }
    }
    None
}

/// Strips leading ANSI SGR escape sequences from a log line slice.
fn skip_leading_ansi(mut s: &str) -> &str {
    loop {
        let trimmed = s.trim_start();
        if let Some(after_esc) = trimmed.strip_prefix("\x1b[")
            && let Some(m_pos) = after_esc.find('m')
        {
            s = &after_esc[m_pos + 1..];
            continue;
        }
        return trimmed;
    }
}

/// Extracts `(model_name, port)` from router child log prefixes (`[ 9932] ...`) when handling requests.
#[must_use]
pub fn parse_child_port_activity<S: std::hash::BuildHasher>(
    line: &str,
    port_to_model: &std::collections::HashMap<u16, String, S>,
) -> Option<(String, u16)> {
    if port_to_model.is_empty() {
        return None;
    }
    let clean = skip_leading_ansi(line);
    let rest = clean.strip_prefix('[')?;
    let close = rest.find(']')?;
    let port_str = rest[..close].trim();
    let port = port_str.parse::<u16>().ok()?;
    let body = &rest[close + 1..];

    let is_request_activity = body.contains("slot launch_slot_:")
        || body.contains("request: POST")
        || body.contains("request: GET")
        || body.contains("prompt eval time")
        || body.contains("eval time =");
    if !is_request_activity {
        return None;
    }

    port_to_model.get(&port).map(|model| (model.clone(), port))
}

#[allow(unused_mut)]
fn create_silent_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

/// Runs a [`Command`] with `CREATE_NO_WINDOW` on Windows, capturing stdout and stderr
/// without pipe-buffer deadlocks and terminating the process tree if `timeout` elapses.
///
/// # Errors
///
/// Returns `std::io::Error` if spawning fails, waiting fails, or the command times out
/// (`ErrorKind::TimedOut`).
pub fn run_command_with_timeout(
    cmd: &mut Command,
    timeout: Duration,
) -> std::io::Result<std::process::Output> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }

    let mut child = cmd.spawn()?;
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_handle = stdout_pipe.map(|mut pipe| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            std::io::Read::read_to_end(&mut pipe, &mut buf).map(|_| buf)
        })
    });
    let stderr_handle = stderr_pipe.map(|mut pipe| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            std::io::Read::read_to_end(&mut pipe, &mut buf).map(|_| buf)
        })
    });

    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            let stdout = stdout_handle
                .and_then(|h| h.join().ok())
                .transpose()?
                .unwrap_or_default();
            let stderr = stderr_handle
                .and_then(|h| h.join().ok())
                .transpose()?
                .unwrap_or_default();
            return Ok(std::process::Output {
                status,
                stdout,
                stderr,
            });
        }

        let now = Instant::now();
        if now >= deadline {
            let pid = child.id();
            crate::launcher::terminate_process_tree(pid);
            let _ = child.kill();
            let _ = child.wait();
            drop(stdout_handle);
            drop(stderr_handle);
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                format!("Command timed out after {} ms", timeout.as_millis()),
            ));
        }
        let remaining = deadline.saturating_duration_since(now);
        thread::sleep(remaining.min(Duration::from_millis(20)));
    }
}

/// Available hardware backends for querying GPU VRAM utilization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VramBackend {
    /// Direct Linux DRM sysfs memory stats reader (`/sys/class/drm/card*/device/mem_info_vram_*`).
    Sysfs,
    /// NVIDIA System Management Interface (`nvidia-smi`).
    Cuda,
    /// `ROCm` System Management Interface (`rocm-smi`).
    Rocm,
    /// VRAM monitoring disabled or unavailable on this system.
    Disabled,
}

/// Parses CSV output from `nvidia-smi` into total used and total memory capacity across devices in MiB.
#[must_use]
pub fn parse_nvidia_smi_memory(raw: &str) -> Option<(u64, u64)> {
    let mut total_used = 0;
    let mut total_limit = 0;
    let mut found = false;

    for line in raw.lines() {
        let parts: Vec<&str> = line.split(',').collect();
        if parts.len() >= 2 {
            let parsed = (
                parts[0].trim().parse::<u64>(),
                parts[1].trim().parse::<u64>(),
            );
            if let (Ok(used), Ok(total)) = parsed {
                total_used += used;
                total_limit += total;
                found = true;
            }
        }
    }

    if found && total_limit > 0 {
        Some((total_used, total_limit))
    } else {
        None
    }
}

/// Parses `ROCm` SMI output and computes total used and total memory capacity across devices in MiB.
#[must_use]
pub fn parse_rocm_smi_memory(raw: &str) -> Option<(u64, u64)> {
    let devices = crate::discovery::parse_rocm_smi_output(raw);
    if devices.is_empty() {
        return None;
    }

    let mut total_used = 0;
    let mut total_limit = 0;

    for dev in devices {
        if dev.total_vram_mb > 0 {
            total_used += dev.total_vram_mb.saturating_sub(dev.free_vram_mb);
            total_limit += dev.total_vram_mb;
        }
    }

    if total_limit > 0 {
        Some((total_used, total_limit))
    } else {
        None
    }
}

/// Reads Linux DRM sysfs memory stats from `/sys/class/drm` (or a mock directory).
#[must_use]
pub fn parse_sysfs_drm_vram(drm_dir: &Path) -> Option<(u64, u64)> {
    let entries = std::fs::read_dir(drm_dir).ok()?;
    let mut total_used_bytes = 0u64;
    let mut total_limit_bytes = 0u64;
    let mut found = false;

    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();
        if !name_str.starts_with("card") || name_str.contains('-') {
            continue;
        }
        let dev_dir = entry.path().join("device");
        let used_file = dev_dir.join("mem_info_vram_used");
        let total_file = dev_dir.join("mem_info_vram_total");

        if let (Ok(used_str), Ok(total_str)) = (
            std::fs::read_to_string(&used_file),
            std::fs::read_to_string(&total_file),
        ) && let (Ok(used_b), Ok(total_b)) = (
            used_str.trim().parse::<u64>(),
            total_str.trim().parse::<u64>(),
        ) {
            if total_b == 0 {
                continue;
            }
            total_used_bytes += used_b;
            total_limit_bytes += total_b;
            found = true;
        }
    }

    if found && total_limit_bytes > 0 {
        Some((
            total_used_bytes / (1024 * 1024),
            total_limit_bytes / (1024 * 1024),
        ))
    } else {
        None
    }
}

#[allow(clippy::missing_const_for_fn)]
fn query_vram_sysfs() -> Option<(u64, u64)> {
    #[cfg(target_os = "linux")]
    {
        parse_sysfs_drm_vram(Path::new("/sys/class/drm"))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

fn query_vram_cuda() -> Option<(u64, u64)> {
    let mut cmd = create_silent_command("nvidia-smi");
    cmd.args([
        "--query-gpu=memory.used,memory.total",
        "--format=csv,noheader,nounits",
    ]);
    let output = run_command_with_timeout(&mut cmd, VRAM_PROBE_TIMEOUT).ok()?;

    if !output.status.success() {
        return None;
    }

    let stdout_str = String::from_utf8_lossy(&output.stdout);
    parse_nvidia_smi_memory(&stdout_str)
}

fn query_vram_rocm() -> Option<(u64, u64)> {
    let mut cmd = create_silent_command("rocm-smi");
    cmd.args(["--showid", "--showmeminfo", "vram"]);
    let output = run_command_with_timeout(&mut cmd, VRAM_PROBE_TIMEOUT).ok()?;

    if !output.status.success() {
        return None;
    }

    let stdout_str = String::from_utf8_lossy(&output.stdout);
    parse_rocm_smi_memory(&stdout_str)
}

/// Queries VRAM utilization stats using a specific [`VramBackend`].
#[must_use]
pub fn query_vram_from_backend(backend: VramBackend) -> Option<(u64, u64)> {
    match backend {
        VramBackend::Sysfs => query_vram_sysfs(),
        VramBackend::Cuda => query_vram_cuda(),
        VramBackend::Rocm => query_vram_rocm(),
        VramBackend::Disabled => None,
    }
}

/// Probes all available VRAM backends in order of preference (CUDA -> `ROCm` -> Sysfs),
/// returning the stats and the matching backend if successful.
#[must_use]
pub fn probe_and_query_vram() -> (Option<(u64, u64)>, Option<VramBackend>) {
    if let Some(res) = query_vram_cuda() {
        return (Some(res), Some(VramBackend::Cuda));
    }
    if let Some(res) = query_vram_rocm() {
        return (Some(res), Some(VramBackend::Rocm));
    }
    if let Some(res) = query_vram_sysfs() {
        return (Some(res), Some(VramBackend::Sysfs));
    }
    (None, None)
}

/// Queries VRAM utilization stats across supported hardware backends (Linux sysfs, CUDA `nvidia-smi`, `ROCm` `rocm-smi`).
#[must_use]
pub fn query_vram() -> Option<(u64, u64)> {
    probe_and_query_vram().0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_active_model_v1_router_messages() {
        assert_eq!(
            parse_active_model("slot available, loading queued model name=qwen3-30b-a3b"),
            Some("qwen3-30b-a3b".to_owned())
        );
        assert_eq!(
            parse_active_model("ensure_model: waiting until model name=gemma-4-26b is ready"),
            Some("gemma-4-26b".to_owned())
        );
        assert_eq!(
            parse_active_model("spawning server instance with name=llama-3.3-70b on port 9932"),
            Some("llama-3.3-70b".to_owned())
        );
    }

    #[test]
    fn test_parse_child_port_activity_switches_active_model() {
        let mut map = std::collections::HashMap::new();
        map.insert(9932, "model-a".to_owned());
        map.insert(9933, "model-b".to_owned());

        let line_a = "\x1b[32m[ 9932]\x1b[0m srv  log_server_r: request: POST /v1/chat/completions 127.0.0.1 200";
        assert_eq!(
            parse_child_port_activity(line_a, &map),
            Some(("model-a".to_owned(), 9932))
        );

        let line_b = "[ 9933] slot launch_slot_: id  0 | task 42 | processing task";
        assert_eq!(
            parse_child_port_activity(line_b, &map),
            Some(("model-b".to_owned(), 9933))
        );

        let unrelated = "[ 9932] llama_model_loader: loaded meta data with 40 key-value pairs";
        assert_eq!(parse_child_port_activity(unrelated, &map), None);
    }
}
