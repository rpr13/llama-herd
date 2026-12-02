use crate::tui::TuiEvent;
use crate::tui::app::{AppScreen, AppState, PendingDiscardAction};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Handles keyboard input for the Logs stream screen (Tab 3).
#[allow(clippy::too_many_lines)]
pub fn handle_logs(
    state: &mut AppState,
    key: KeyEvent,
    event_tx: &std::sync::mpsc::Sender<TuiEvent>,
) -> bool {
    let mut should_quit = false;

    match key.code {
        KeyCode::Esc => {
            state.startup_error = None;
        }
        KeyCode::Char('q' | 'Q') => {
            if state.has_unsaved_changes() {
                state.pending_discard_action = Some(PendingDiscardAction::QuitApp);
                state.screen = AppScreen::WarnDiscardChanges;
            } else {
                state.stop_active_server();
                should_quit = true;
            }
        }
        KeyCode::Char('s' | 'S') => {
            state.stop_active_server();
            state.screen = AppScreen::Dashboard;
            state.active_tab = 0;
        }
        KeyCode::Char('r' | 'R') => {
            // Restart server via managed lifecycle helper
            let is_router = state.is_router_mode;
            let model_name = if is_router {
                None
            } else {
                state
                    .active_server
                    .as_ref()
                    .and_then(|s| s.config.model_name.clone())
                    .or_else(|| {
                        state
                            .presets
                            .get(state.preset_index)
                            .map(|(name, _)| name.clone())
                    })
            };
            let launch_args = state.last_launch_args.clone();
            match state.launch_managed_server(launch_args, model_name, is_router, event_tx) {
                Ok(()) => state.startup_error = None,
                Err(err) => state.startup_error = Some(err),
            }
        }
        KeyCode::Char('p' | 'P') => {
            state.logs_paused = !state.logs_paused;
            if state.logs_paused {
                if let Some(ref server) = state.active_server
                    && let Ok(l) = server.logs.lock()
                {
                    state.paused_logs_buffer = l.clone();
                }
            } else {
                state.paused_logs_buffer.clear();
            }
        }
        KeyCode::Char('c' | 'C') if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            // Copy all logs to system clipboard (drop raw_history lock before push_log_line)
            let full_text = if let Some(ref server) = state.active_server
                && let Ok(hist) = server.raw_history.lock()
            {
                let total_len: usize =
                    hist.iter().map(String::len).sum::<usize>() + hist.len().saturating_sub(1);
                let mut buf = String::with_capacity(total_len);
                for (i, s) in hist.iter().enumerate() {
                    if i > 0 {
                        buf.push('\n');
                    }
                    buf.push_str(s);
                }
                Some(buf)
            } else {
                None
            };
            if let Some(full_text) = full_text {
                let copy_result = arboard::Clipboard::new()
                    .and_then(|mut clipboard| clipboard.set_text(full_text));
                if let Some(ref server) = state.active_server {
                    let msg = match copy_result {
                        Ok(()) => "[CLIPBOARD] Full log history copied to clipboard.".to_owned(),
                        Err(e) => format!("[CLIPBOARD] Failed to copy log history: {e}"),
                    };
                    crate::tui::logs::push_log_line(&server.raw_history, &server.logs, msg);
                }
            }
        }
        KeyCode::Char('y' | 'Y') => {
            if !state.last_launch_args.is_empty() {
                let cmd = crate::tui::ui::format_shell_command(&state.last_launch_args, true);
                let copy_result =
                    arboard::Clipboard::new().and_then(|mut clipboard| clipboard.set_text(cmd));
                if let Some(ref server) = state.active_server {
                    let msg = match copy_result {
                        Ok(()) => "[CLIPBOARD] Masked launch command copied to clipboard (secrets redacted).".to_owned(),
                        Err(e) => format!(
                            "[CLIPBOARD] Failed to copy launch command (secrets redacted): {e}"
                        ),
                    };
                    crate::tui::logs::push_log_line(&server.raw_history, &server.logs, msg);
                }
            }
        }
        KeyCode::Char('w' | 'W') => {
            state.logs_wrap = !state.logs_wrap;
        }
        KeyCode::Char('a' | 'A' | ' ') => {
            state.auto_scroll = !state.auto_scroll;
        }
        KeyCode::Up => {
            state.auto_scroll = false;
            if state.log_scroll_offset > 0 {
                state.log_scroll_offset -= 1;
            }
        }
        KeyCode::Down => {
            state.auto_scroll = false;
            state.log_scroll_offset += 1;
        }
        KeyCode::PageUp => {
            state.auto_scroll = false;
            if state.log_scroll_offset > 15 {
                state.log_scroll_offset -= 15;
            } else {
                state.log_scroll_offset = 0;
            }
        }
        KeyCode::PageDown => {
            state.auto_scroll = false;
            state.log_scroll_offset += 15;
        }
        KeyCode::Home => {
            state.auto_scroll = false;
            state.log_scroll_offset = 0;
        }
        KeyCode::End => {
            state.auto_scroll = true;
        }
        KeyCode::Left => {
            if state.log_scroll_x > 4 {
                state.log_scroll_x -= 4;
            } else {
                state.log_scroll_x = 0;
            }
        }
        KeyCode::Right => {
            state.log_scroll_x += 4;
        }
        _ => {}
    }

    should_quit
}
