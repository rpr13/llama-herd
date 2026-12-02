//! TUI keyboard input handling and screen dispatchers.

/// Dashboard (Tab 1) input handlers.
pub mod dashboard;
/// Text/numeric editing and selection modal popups.
pub mod editing;
/// Logs stream (Tab 3) input handlers.
pub mod logs_view;
/// File and directory picker handlers.
pub mod pickers;
/// Settings (Tab 2) input handlers.
pub mod settings;

pub use dashboard::handle_dashboard;
pub use editing::{
    handle_confirm_save_config, handle_editing, handle_selecting, handle_warn_discard_changes,
};
pub use logs_view::handle_logs;
pub use pickers::handle_picker;
pub use settings::{handle_selecting_global_setting_option, handle_settings};

use crate::tui::TuiEvent;
use crate::tui::app::{AppScreen, AppState};
use crate::tui::logs;
use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers, MouseEvent, MouseEventKind,
};

/// Handles TUI keyboard events and updates the application state.
#[allow(clippy::too_many_lines)]
pub fn handle_key_event(
    state: &mut AppState,
    key: KeyEvent,
    event_tx: &std::sync::mpsc::Sender<TuiEvent>,
) -> bool {
    // Global Ctrl+C: safe immediate shutdown regardless of active tab or modal
    if matches!(key.code, KeyCode::Char('c' | 'C')) && key.modifiers.contains(KeyModifiers::CONTROL)
    {
        state.stop_active_server();
        return true;
    }

    // Tab switching hotkeys (blocked while any modal, editing popup, or picker is active)
    let is_top_level_tab = state.screen.is_top_level_tab();
    match key.code {
        KeyCode::F(1) if is_top_level_tab => {
            state.active_tab = 0;
            state.screen = AppScreen::Dashboard;
            return false;
        }
        KeyCode::F(2) if is_top_level_tab => {
            state.active_tab = 1;
            state.screen = AppScreen::Settings;
            return false;
        }
        KeyCode::F(3) if is_top_level_tab => {
            state.active_tab = 2;
            state.screen = AppScreen::Logs;
            return false;
        }
        KeyCode::F(4) => {
            if let Some(ref server) = state.active_server
                && server
                    .cancel_in_progress
                    .compare_exchange(
                        false,
                        true,
                        std::sync::atomic::Ordering::SeqCst,
                        std::sync::atomic::Ordering::SeqCst,
                    )
                    .is_ok()
            {
                let host = server.config.host.clone();
                let port = server
                    .metrics
                    .lock()
                    .ok()
                    .and_then(|m| m.active_port)
                    .unwrap_or(server.config.port);

                let msg = match crate::control::cancel_active_generation(&host, port) {
                    Ok(()) => "[CONTROL] F4 pressed: Generation cancelled successfully.".to_owned(),
                    Err(e) => format!("[CONTROL] F4 pressed: {e}"),
                };
                logs::push_log_line(&server.raw_history, &server.logs, msg);
                server
                    .cancel_in_progress
                    .store(false, std::sync::atomic::Ordering::SeqCst);
                let _ = event_tx.send(TuiEvent::LogReceived);
            }
            return false;
        }
        KeyCode::F(7) => {
            if state.is_router_mode
                || state.router_sync_state == crate::tui::app::RouterSyncState::NeedsRestart
            {
                let Ok(preset_ini_path) = crate::discovery::generate_presets_ini(
                    &state.models_dir,
                    &state.preset_path,
                    &state.global_config,
                ) else {
                    return false;
                };
                let active_port_from_args = state.last_launch_args.windows(2).find_map(|w| {
                    if w[0] == "--port" {
                        w[1].parse::<u16>().ok()
                    } else {
                        None
                    }
                });

                // In Router Mode, when only presets changed (router CLI flags identical),
                // try hot-reloading in-place on a background thread via GET /models?reload=true.
                if state.is_router_mode
                    && state.router_sync_state == crate::tui::app::RouterSyncState::NeedsRestart
                    && let Some(ref server) = state.active_server
                {
                    let check_port = active_port_from_args.unwrap_or(server.config.port);
                    let launch_args_same_port = crate::launcher::build_router_launch_parameters(
                        &state.server_exe,
                        &preset_ini_path,
                        &state.global_config,
                        check_port,
                    );
                    if launch_args_same_port == state.last_launch_args {
                        let target = crate::control::EndpointTarget {
                            host: server.config.host.clone(),
                            port: server.config.port,
                            use_tls: server.config.use_tls,
                            ssl_cert_file: server.config.ssl_cert_file.clone(),
                            api_key: server.config.api_key.clone(),
                        };
                        logs::push_log_line(
                            &server.raw_history,
                            &server.logs,
                            "[ROUTER] Reloading presets in background via GET /models?reload=true..."
                                .to_owned(),
                        );
                        let _ = event_tx.send(TuiEvent::LogReceived);

                        let event_tx_c = event_tx.clone();
                        std::thread::spawn(move || {
                            let event =
                                match crate::control::reload_router_models_with_target(&target) {
                                    Ok(()) => TuiEvent::RouterReloadFinished {
                                        ok: true,
                                        message: "[ROUTER] Presets hot-reloaded in-place via GET /models?reload=true."
                                            .to_owned(),
                                        fallback_restart: false,
                                    },
                                    Err(e) => TuiEvent::RouterReloadFinished {
                                        ok: false,
                                        message: format!(
                                            "[ROUTER] Hot-reload failed ({e}); falling back to full router restart..."
                                        ),
                                        fallback_restart: true,
                                    },
                                };
                            let _ = event_tx_c.send(event);
                        });
                        return false;
                    }
                }

                if let Err(err) =
                    crate::tui::restart_router_from_ini(state, &preset_ini_path, event_tx)
                {
                    state.startup_error = Some(err);
                }
            } else if let Some(ref server) = state.active_server {
                let model_name = server.config.model_name.clone();
                let launch_args = state.last_launch_args.clone();
                let _ = state.launch_managed_server(launch_args, model_name, false, event_tx);
            }
            return false;
        }
        KeyCode::F(8) => {
            state.stop_active_server();
            if state.screen == AppScreen::Logs {
                state.screen = AppScreen::Dashboard;
                state.active_tab = 0;
            }
            return false;
        }
        _ => {}
    }

    // Screen-specific event handling
    match state.screen {
        AppScreen::Dashboard => handle_dashboard(state, key, event_tx),
        AppScreen::Settings => handle_settings(state, key),
        AppScreen::SelectingGlobalSettingOption => {
            handle_selecting_global_setting_option(state, key);
            false
        }
        s if s.is_picker() => {
            handle_picker(state, key, event_tx);
            false
        }
        s if s.is_editing() => handle_editing(state, key),
        s if s.is_selecting() => {
            handle_selecting(state, key);
            false
        }
        AppScreen::ConfirmSaveConfig => {
            handle_confirm_save_config(state, key);
            false
        }
        AppScreen::WarnDiscardChanges => handle_warn_discard_changes(state, key),
        AppScreen::Logs => handle_logs(state, key, event_tx),
        _ => false,
    }
}

/// Handles TUI mouse wheel events by forwarding vertical scroll steps to the active screen.
pub fn handle_mouse_event(
    state: &mut AppState,
    mouse: MouseEvent,
    event_tx: &std::sync::mpsc::Sender<TuiEvent>,
) -> bool {
    let key_code = match mouse.kind {
        MouseEventKind::ScrollUp => KeyCode::Up,
        MouseEventKind::ScrollDown => KeyCode::Down,
        _ => return false,
    };
    let steps = if state.screen == AppScreen::Logs {
        3
    } else {
        1
    };
    let key = KeyEvent {
        code: key_code,
        modifiers: KeyModifiers::empty(),
        kind: KeyEventKind::Press,
        state: KeyEventState::empty(),
    };
    for _ in 0..steps {
        if handle_key_event(state, key, event_tx) {
            return true;
        }
    }
    false
}
