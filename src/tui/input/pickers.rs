use crate::tui::TuiEvent;
use crate::tui::app::{self, AppScreen, AppState};
use crate::tui::ui;
use crossterm::event::{KeyCode, KeyEvent};

/// Handles keyboard input for file and directory pickers in settings.
#[allow(clippy::too_many_lines)]
pub fn handle_picker(
    state: &mut AppState,
    key: KeyEvent,
    event_tx: &std::sync::mpsc::Sender<TuiEvent>,
) {
    if let Some(picker) = &mut state.picker {
        if let Some(path) = picker.handle_event(key) {
            if state.screen == AppScreen::PickingServerPath {
                state.server_exe = path.clone();
                state.server_version.clear();
                crate::topology::invalidate_server_devices_cache();
                state.detected_devices_dirty = true;
                state.refresh_detected_devices(false);
                let exe_path = path.clone();
                let tx = event_tx.clone();
                std::thread::spawn(move || {
                    let version = crate::launcher::get_server_version(&exe_path);
                    let _ = tx.send(TuiEvent::ServerVersionLoaded(version));
                });
                crate::config::update_global_config_value(
                    &mut state.global_config,
                    "llama-server",
                    serde_json::Value::String(path.to_string_lossy().to_string()),
                );
            } else if state.screen == AppScreen::PickingModelsDir {
                state.models_dir = path.clone();
                state.asset_cache_dirty = true;
                state.model_filter.clear();
                state.model_filter_active = false;
                if let Ok(mut lock) = state.shared_models_dir.lock() {
                    *lock = path.clone();
                }
                crate::config::update_global_config_value(
                    &mut state.global_config,
                    "models-dir",
                    serde_json::Value::String(path.to_string_lossy().to_string()),
                );
                // Refresh presets list when models dir changes
                let _ = crate::discovery::generate_presets_ini(
                    &state.models_dir,
                    &state.preset_path,
                    &state.global_config,
                );
                state.presets = crate::discovery::discover_presets_from_ini(&state.preset_path);
                state.preset_index = 0;
                state.rebuild_grouped_models();
                let new_state = app::get_models_dir_state(&state.models_dir);
                state.last_models_dir_state = new_state.clone();
                state.last_stable_models_dir_state = new_state;
                state.load_current_preset_settings(None);
            } else if let Some(selected_item) = ui::SETTINGS.get(state.settings_index) {
                crate::config::update_global_config_value(
                    &mut state.global_config,
                    selected_item.key,
                    serde_json::Value::String(path.to_string_lossy().to_string()),
                );
            }

            // Save config
            let _ = crate::config::save_config(&state.config_path, &state.global_config);

            state.screen = AppScreen::Settings;
            state.picker = None;
        } else if key.code == KeyCode::Esc {
            state.screen = AppScreen::Settings;
            state.picker = None;
        }
    }
}
