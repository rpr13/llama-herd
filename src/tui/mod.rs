#![allow(
    clippy::too_many_lines,
    clippy::manual_let_else,
    clippy::option_if_let_else,
    clippy::assigning_clones,
    clippy::missing_errors_doc
)]
/// Application state and logic.
pub mod app;
/// Server logging and process management.
pub mod logs;
/// File and directory picker components.
pub mod picker;
/// Application themes and colors.
pub mod theme;
/// User interface layout drawing.
pub mod ui;

use crossterm::{
    event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyEvent, MouseEvent, MouseEventKind,
    },
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend};
use std::io;

use std::time::Duration;

pub use app::{
    AppScreen, AppState, CUSTOM_MANUAL_LABEL, ConfigChangeEntry, DashboardFocus, DashboardParam,
    PendingDiscardAction, RESCAN_DEVICES_LABEL, RouterSyncState,
};
pub use logs::ActiveServer;

/// Events handled by the TUI event loop.
#[derive(Clone, Debug)]
pub enum TuiEvent {
    /// Keyboard input event.
    Input(KeyEvent),
    /// Mouse scroll/input event.
    Mouse(MouseEvent),
    /// Periodic tick event for background processes.
    Tick,
    /// Log line received event.
    LogReceived,
    /// Models directory state changed.
    ModelsDirChanged(app::ModelsDirState),
    /// Models directory has become invalid / inaccessible.
    ModelsDirInvalid,
    /// Background router hot-reload completed.
    RouterReloadFinished {
        /// Whether the `GET /models?reload=true` request succeeded.
        ok: bool,
        /// Diagnostic log message describing the reload outcome.
        message: String,
        /// Whether a full router server restart should be triggered on failure.
        fallback_restart: bool,
    },
    /// Background server executable version lookup completed.
    ServerVersionLoaded(String),
}

pub(crate) fn restart_router_from_ini(
    state: &mut AppState,
    preset_ini_path: &std::path::Path,
    event_tx: &std::sync::mpsc::Sender<TuiEvent>,
) -> Result<(), String> {
    let port_str = state
        .global_config
        .get("port")
        .and_then(|v| {
            if let Some(i) = v.as_i64() {
                Some(i.to_string())
            } else {
                v.as_str().map(ToOwned::to_owned)
            }
        })
        .unwrap_or_else(|| "auto".to_owned());
    let host = state
        .global_config
        .get("llama-server-long")
        .and_then(|l| l.get("host"))
        .or_else(|| state.global_config.get("host"))
        .and_then(|v| v.as_str())
        .unwrap_or("127.0.0.1");
    let resolved_port = crate::launcher::resolve_port_for_host(&port_str, host)
        .map_err(|e| format!("Router auto-start failed to resolve port '{port_str}': {e}"))?;
    let launch_args = crate::launcher::build_router_launch_parameters(
        &state.server_exe,
        preset_ini_path,
        &state.global_config,
        resolved_port,
    );
    state
        .launch_managed_server(launch_args, None, true, event_tx)
        .map_err(|e| format!("Router auto-start failed to spawn server: {e}"))?;
    Ok(())
}

/// Regenerates `models-preset.ini` and launches Router Mode immediately for `--router`.
///
/// Surfaces any failure into `state.startup_error` so the TUI warning bar displays it clearly.
///
/// # Errors
/// Returns an error message when preset generation fails, no non-hidden presets exist,
/// port resolution fails, or spawning `llama-server` fails.
pub fn autostart_router(
    state: &mut AppState,
    event_tx: &std::sync::mpsc::Sender<TuiEvent>,
) -> Result<(), String> {
    let preset_ini_path = if state.preset_path.exists() {
        state.preset_path.clone()
    } else {
        crate::discovery::generate_presets_ini(
            &state.models_dir,
            &state.preset_path,
            &state.global_config,
        )
        .map_err(|e| {
            let msg = format!("Router auto-start failed to generate presets: {e}");
            state.startup_error = Some(msg.clone());
            msg
        })?
    };

    if crate::discovery::discover_presets_from_ini(&preset_ini_path).is_empty() {
        let msg = "Router auto-start aborted: no non-hidden presets available.".to_owned();
        state.startup_error = Some(msg.clone());
        return Err(msg);
    }

    if let Err(err) = restart_router_from_ini(state, &preset_ini_path, event_tx) {
        state.startup_error = Some(err.clone());
        return Err(err);
    }

    state.startup_error = None;
    Ok(())
}

/// Keyboard input handling for the TUI interface.
pub mod input;
pub use input::handle_key_event;

/// RAII guard that restores terminal cursor visibility, alternate screen state, and raw mode on drop.
#[derive(Debug, Default)]
pub struct TerminalGuard {
    raw_enabled: bool,
    alt_entered: bool,
}

impl TerminalGuard {
    /// Creates a guard tracking the specified terminal state flags.
    #[must_use]
    pub const fn new(raw_enabled: bool, alt_entered: bool) -> Self {
        Self {
            raw_enabled,
            alt_entered,
        }
    }

    /// Enables raw mode, enters the alternate screen, and initializes a Ratatui terminal,
    /// returning an RAII guard that restores any entered terminal state on drop.
    pub fn enter() -> io::Result<(Self, Terminal<CrosstermBackend<io::Stdout>>)> {
        enable_raw_mode()?;
        let mut guard = Self::new(true, false);
        let mut stdout = io::stdout();
        execute!(stdout, EnterAlternateScreen, EnableMouseCapture)?;
        guard.alt_entered = true;
        let backend = CrosstermBackend::new(stdout);
        let terminal = Terminal::new(backend)?;
        Ok((guard, terminal))
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        if self.alt_entered {
            let mut stdout = io::stdout();
            let _ = execute!(
                stdout,
                DisableMouseCapture,
                crossterm::cursor::Show,
                LeaveAlternateScreen
            );
        }
        if self.raw_enabled {
            let _ = disable_raw_mode();
        }
    }
}

struct ShutdownFlagGuard(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for ShutdownFlagGuard {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// Starts the TUI event loop and renders the dashboard.
///
/// # Errors
/// Returns an `io::Result` if terminal setup or the event loop fails.
pub fn run_tui(state: AppState) -> io::Result<()> {
    run_tui_with_options(state, false)
}

/// Starts the TUI event loop, optionally launching Router Mode immediately on startup.
///
/// # Errors
/// Returns an `io::Result` if terminal setup or the event loop fails.
pub fn run_tui_with_options(mut state: AppState, auto_start_router: bool) -> io::Result<()> {
    let (_terminal_guard, mut terminal) = TerminalGuard::enter()?;

    let (event_tx, event_rx) = std::sync::mpsc::channel::<TuiEvent>();
    let shutdown = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let _shutdown_guard = ShutdownFlagGuard(std::sync::Arc::clone(&shutdown));

    if auto_start_router {
        let _ = autostart_router(&mut state, &event_tx);
    }

    // Spawn thread for user input events
    {
        let event_tx = event_tx.clone();
        let shutdown = std::sync::Arc::clone(&shutdown);
        std::thread::spawn(move || {
            while !shutdown.load(std::sync::atomic::Ordering::Acquire) {
                match event::poll(Duration::from_millis(100)) {
                    Ok(true) => match event::read() {
                        Ok(Event::Key(key))
                            if key.kind == event::KeyEventKind::Press
                                && event_tx.send(TuiEvent::Input(key)).is_err() =>
                        {
                            break;
                        }
                        Ok(Event::Mouse(mouse))
                            if matches!(
                                mouse.kind,
                                MouseEventKind::ScrollUp | MouseEventKind::ScrollDown
                            ) && event_tx.send(TuiEvent::Mouse(mouse)).is_err() =>
                        {
                            break;
                        }

                        _ => {}
                    },
                    Ok(false) => {}
                    Err(_) => {
                        std::thread::sleep(Duration::from_millis(50));
                    }
                }
            }
        });
    }

    // Spawn thread for models directory changes monitoring
    {
        let event_tx = event_tx.clone();
        let models_dir_sharing = std::sync::Arc::clone(&state.shared_models_dir);
        let shutdown = std::sync::Arc::clone(&shutdown);
        std::thread::spawn(move || {
            let mut watcher = app::ModelsDirWatcher::new();
            while !shutdown.load(std::sync::atomic::Ordering::Acquire) {
                let dir = {
                    if let Ok(lock) = models_dir_sharing.lock() {
                        lock.clone()
                    } else {
                        break;
                    }
                };

                let result = watcher.poll(&dir);
                let sleep_duration = match result {
                    app::ModelsDirPollResult::Invalid => {
                        if event_tx.send(TuiEvent::ModelsDirInvalid).is_err() {
                            break;
                        }
                        Duration::from_secs(2)
                    }
                    app::ModelsDirPollResult::Changed(new_state) => {
                        if event_tx
                            .send(TuiEvent::ModelsDirChanged(new_state))
                            .is_err()
                        {
                            break;
                        }
                        Duration::from_secs(2)
                    }
                    app::ModelsDirPollResult::Settling => Duration::from_secs(1),
                    app::ModelsDirPollResult::Unchanged => Duration::from_secs(2),
                };

                let steps = (sleep_duration.as_millis() / 100).max(1);
                for _ in 0..steps {
                    if shutdown.load(std::sync::atomic::Ordering::Acquire) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        });
    }

    // Spawn thread for periodic ticks
    {
        let event_tx = event_tx.clone();
        let shutdown = std::sync::Arc::clone(&shutdown);
        std::thread::spawn(move || {
            while !shutdown.load(std::sync::atomic::Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(250));
                if shutdown.load(std::sync::atomic::Ordering::Acquire)
                    || event_tx.send(TuiEvent::Tick).is_err()
                {
                    break;
                }
            }
        });
    }

    // Warm GPU topology cache asynchronously at startup so F5/F6/Ctrl+S hit the TTL cache immediately
    std::thread::spawn(|| {
        let _ = crate::topology::scan_gpu_topology();
    });

    let mut should_quit = false;
    let mut pending_events = std::collections::VecDeque::<TuiEvent>::new();

    // Draw the initial screen before blocking on events
    terminal.draw(|f| ui::draw(f, &mut state))?;

    while !should_quit {
        if pending_events.is_empty() {
            if let Ok(first_event) = event_rx.recv() {
                pending_events.push_back(first_event);
            } else {
                break; // Channel disconnected, exit loop
            }
        }
        // Coalesce / batch rapid subsequent events, while processing at most one interactive
        // keyboard/mouse event per frame so rapid key repeats never skip records without redraw.
        while let Ok(event) = event_rx.try_recv() {
            pending_events.push_back(event);
        }

        let mut processed_interactive = false;
        let mut deferred_events = std::collections::VecDeque::new();
        while let Some(event) = pending_events.pop_front() {
            match event {
                TuiEvent::Input(_) | TuiEvent::Mouse(_) if processed_interactive => {
                    deferred_events.push_back(event);
                }
                TuiEvent::Input(key) => {
                    processed_interactive = true;
                    should_quit = handle_key_event(&mut state, key, &event_tx);
                    if should_quit {
                        break;
                    }
                }
                TuiEvent::Mouse(mouse) => {
                    processed_interactive = true;
                    should_quit = input::handle_mouse_event(&mut state, mouse, &event_tx);
                    if should_quit {
                        break;
                    }
                }

                TuiEvent::Tick => {
                    state.tick_count += 1;
                    if state.tick_count.is_multiple_of(4)
                        && state.models_dir_changed_dirty
                        && !state.has_unsaved_changes()
                    {
                        state.models_dir_changed_dirty = false;
                        let _ = state.regenerate_and_reload_presets();
                    }

                    if state.tick_count.is_multiple_of(4)
                        && state.theme_preset == theme::ThemePreset::Custom
                    {
                        let current_mtime =
                            state.theme_path.metadata().and_then(|m| m.modified()).ok();
                        if current_mtime != state.theme_mtime {
                            state.reload_theme();
                        }
                    }
                }
                TuiEvent::ModelsDirChanged(new_state) => {
                    state.handle_models_dir_changed(new_state);
                }
                TuiEvent::ModelsDirInvalid => {
                    state.handle_models_dir_invalid();
                }
                TuiEvent::RouterReloadFinished {
                    ok,
                    message,
                    fallback_restart,
                } => {
                    if let Some(ref server) = state.active_server {
                        logs::push_log_line(&server.raw_history, &server.logs, message);
                    }
                    if ok {
                        if state.is_router_mode {
                            state.router_sync_state = RouterSyncState::Synced;
                        }
                    } else if fallback_restart
                        && state.is_router_mode
                        && state.active_server.is_some()
                        && let Ok(preset_ini_path) = crate::discovery::generate_presets_ini(
                            &state.models_dir,
                            &state.preset_path,
                            &state.global_config,
                        )
                    {
                        let _ = restart_router_from_ini(&mut state, &preset_ini_path, &event_tx);
                    }
                }
                TuiEvent::ServerVersionLoaded(version) => {
                    state.server_version = version;
                }
                TuiEvent::LogReceived => {}
            }
        }
        if should_quit {
            break;
        }
        pending_events = deferred_events;

        terminal.draw(|f| ui::draw(f, &mut state))?;
    }

    Ok(())
}
