use crate::tui::app::{
    AppScreen, AppState, CUSTOM_MANUAL_LABEL, PendingDiscardAction, RESCAN_DEVICES_LABEL,
};
use crate::tui::picker;
use crate::tui::theme;
use crate::tui::ui;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::path::PathBuf;

/// Handles keyboard input for the Settings screen (Tab 2).
#[allow(clippy::too_many_lines)]
pub fn handle_settings(state: &mut AppState, key: KeyEvent) -> bool {
    let mut should_quit = false;

    if state.settings_filter_active {
        match key.code {
            KeyCode::Esc => {
                state.settings_filter.clear();
                state.settings_filter_active = false;
                return false;
            }
            KeyCode::Enter => {
                state.settings_filter_active = false;
                return false;
            }
            KeyCode::Backspace => {
                state.settings_filter.pop();
                snap_filtered_setting(state);
                return false;
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                state.settings_filter.push(c);
                snap_filtered_setting(state);
                return false;
            }
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::PageUp
            | KeyCode::PageDown
            | KeyCode::Home
            | KeyCode::End => {}
            _ => return false,
        }
    }

    match key.code {
        KeyCode::Char('/') => {
            state.settings_filter_active = true;
        }
        KeyCode::Esc => {
            if state.settings_filter.is_empty() {
                state.startup_error = None;
            } else {
                state.settings_filter.clear();
            }
        }
        KeyCode::Up => navigate_settings(state, SettingNavAction::Step(-1)),
        KeyCode::Down => navigate_settings(state, SettingNavAction::Step(1)),
        KeyCode::PageUp => navigate_settings(state, SettingNavAction::Page(-10)),
        KeyCode::PageDown => navigate_settings(state, SettingNavAction::Page(10)),
        KeyCode::Home => navigate_settings(state, SettingNavAction::Home),
        KeyCode::End => navigate_settings(state, SettingNavAction::End),
        KeyCode::Char(' ') => {
            let Some(selected_item) = ui::SETTINGS.get(state.settings_index) else {
                return false;
            };
            if selected_item.key == "theme-transparent" {
                state.theme_transparent = !state.theme_transparent;
                state.reload_theme();
                let default_val = state.theme_preset == theme::ThemePreset::Default;
                if state.theme_transparent == default_val {
                    crate::config::remove_global_config_value(
                        &mut state.global_config,
                        "theme-transparent",
                    );
                } else {
                    crate::config::update_global_config_value(
                        &mut state.global_config,
                        "theme-transparent",
                        serde_json::Value::Bool(state.theme_transparent),
                    );
                }
                let _ = crate::config::save_config(&state.config_path, &state.global_config);
            } else if selected_item.key == "fit" {
                let current_val = crate::config::get_global_config_string(
                    &state.global_config,
                    "fit",
                    selected_item.default_val,
                );
                let next_val = if current_val.eq_ignore_ascii_case("off") {
                    "on"
                } else {
                    "off"
                };
                if next_val == selected_item.default_val {
                    crate::config::remove_global_config_value(&mut state.global_config, "fit");
                } else {
                    crate::config::update_global_config_value(
                        &mut state.global_config,
                        "fit",
                        serde_json::Value::String(next_val.to_owned()),
                    );
                }
                let _ = crate::config::save_config(&state.config_path, &state.global_config);
            } else if matches!(
                selected_item.key,
                "kv-unified" | "metrics" | "ui" | "cache-prompt" | "context-shift"
            ) {
                let default_val = matches!(selected_item.key, "kv-unified" | "ui" | "cache-prompt");
                let current_val = state
                    .global_config
                    .get("llama-server-long")
                    .and_then(|l| l.get(selected_item.key))
                    .or_else(|| {
                        state
                            .global_config
                            .get("llama-herd")
                            .and_then(|lh| lh.get(selected_item.key))
                    })
                    .or_else(|| state.global_config.get(selected_item.key))
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(default_val);
                let next_val = !current_val;
                if next_val == default_val {
                    crate::config::remove_global_config_value(
                        &mut state.global_config,
                        selected_item.key,
                    );
                } else {
                    crate::config::update_global_config_value(
                        &mut state.global_config,
                        selected_item.key,
                        serde_json::Value::Bool(next_val),
                    );
                }
                let _ = crate::config::save_config(&state.config_path, &state.global_config);
            }
        }
        KeyCode::Char('r' | 'R') => {
            state.refresh_detected_devices(true);
        }
        KeyCode::Enter => {
            let Some(selected_item) = ui::SETTINGS.get(state.settings_index) else {
                return false;
            };
            match selected_item.key {
                "theme" => {
                    let presets = theme::ThemePreset::all();
                    let option_list: Vec<String> = presets
                        .iter()
                        .map(|p| p.display_name().to_owned())
                        .collect();
                    let selected_idx = presets
                        .iter()
                        .position(|p| p == &state.theme_preset)
                        .unwrap_or(0);
                    state.option_selector_index = selected_idx;
                    state.option_selector_list = option_list;
                    state.option_selector_values.clear();
                    state.screen = AppScreen::SelectingGlobalSettingOption;
                }
                "theme-transparent" => {
                    state.theme_transparent = !state.theme_transparent;
                    state.reload_theme();
                    let default_val = state.theme_preset == theme::ThemePreset::Default;
                    if state.theme_transparent == default_val {
                        crate::config::remove_global_config_value(
                            &mut state.global_config,
                            "theme-transparent",
                        );
                    } else {
                        crate::config::update_global_config_value(
                            &mut state.global_config,
                            "theme-transparent",
                            serde_json::Value::Bool(state.theme_transparent),
                        );
                    }
                    let _ = crate::config::save_config(&state.config_path, &state.global_config);
                }
                "llama-server" => {
                    state.screen = AppScreen::PickingServerPath;
                    let initial_path = if state.server_exe.as_os_str().is_empty() {
                        crate::config::get_home_dir().unwrap_or_else(|| PathBuf::from("."))
                    } else {
                        state
                            .server_exe
                            .parent()
                            .map_or_else(|| PathBuf::from("."), std::path::Path::to_path_buf)
                    };
                    state.picker = Some(picker::FilePicker::new(
                        initial_path,
                        picker::PickerMode::File,
                    ));
                }
                "models-dir" => {
                    if state.has_unsaved_changes() {
                        state.pending_discard_action =
                            Some(PendingDiscardAction::OpenModelsDirPicker);
                        state.screen = AppScreen::WarnDiscardChanges;
                    } else {
                        state.open_models_dir_picker();
                    }
                }
                "device" | "mmproj-device" => {
                    state.refresh_detected_devices(false);
                    state.populate_global_device_selector(selected_item.key);
                    state.screen = AppScreen::SelectingGlobalSettingOption;
                }
                "flash-attn" | "cache-type-k" | "cache-type-v" | "log-verbosity" | "numa"
                | "split-mode" | "load-mode" | "fit" | "tensor-split" | "host" | "port"
                | "api-key-file" | "ssl-key-file" | "ssl-cert-file" => {
                    let option_list = match selected_item.key {
                        "flash-attn" => vec![
                            "auto".to_owned(),
                            "on".to_owned(),
                            "off".to_owned(),
                            "(Custom / Manual...)".to_owned(),
                        ],
                        "load-mode" => vec![
                            "auto".to_owned(),
                            "none".to_owned(),
                            "mmap".to_owned(),
                            "mlock".to_owned(),
                            "mmap+mlock".to_owned(),
                            "dio".to_owned(),
                            "(Custom / Manual...)".to_owned(),
                        ],
                        "fit" => vec!["on".to_owned(), "off".to_owned()],
                        "tensor-split" => {
                            vec!["auto".to_owned(), "(Custom / Manual...)".to_owned()]
                        }
                        "host" => vec![
                            "127.0.0.1".to_owned(),
                            "0.0.0.0".to_owned(),
                            "::".to_owned(),
                            "(Custom / Manual...)".to_owned(),
                        ],
                        "port" => vec![
                            "auto".to_owned(),
                            "9931".to_owned(),
                            "8080".to_owned(),
                            "8000".to_owned(),
                            "11434".to_owned(),
                            "(Custom / Manual...)".to_owned(),
                        ],
                        "api-key-file" | "ssl-key-file" | "ssl-cert-file" => vec![
                            "none".to_owned(),
                            "(Browse File...)".to_owned(),
                            "(Custom / Manual...)".to_owned(),
                        ],
                        "log-verbosity" => vec![
                            "0".to_owned(),
                            "1".to_owned(),
                            "2".to_owned(),
                            "3".to_owned(),
                            "4".to_owned(),
                            "5".to_owned(),
                            "(Custom / Manual...)".to_owned(),
                        ],
                        "numa" => vec![
                            "none".to_owned(),
                            "distribute".to_owned(),
                            "isolate".to_owned(),
                            "numactl".to_owned(),
                            "(Custom / Manual...)".to_owned(),
                        ],
                        "split-mode" => vec![
                            "layer".to_owned(),
                            "none".to_owned(),
                            "row".to_owned(),
                            "tensor".to_owned(),
                            "(Custom / Manual...)".to_owned(),
                        ],
                        _ => vec![
                            "f32".to_owned(),
                            "f16".to_owned(),
                            "bf16".to_owned(),
                            "f8_e4m3".to_owned(),
                            "q8_0".to_owned(),
                            "q5_1".to_owned(),
                            "q5_0".to_owned(),
                            "q4_1".to_owned(),
                            "q4_0".to_owned(),
                            "iq4_nl".to_owned(),
                            "(Custom / Manual...)".to_owned(),
                        ],
                    };
                    let val_str = crate::config::get_global_config_string(
                        &state.global_config,
                        selected_item.key,
                        selected_item.default_val,
                    );
                    let mut selected_idx = 0;
                    for (idx, opt) in option_list.iter().enumerate() {
                        if opt == &val_str {
                            selected_idx = idx;
                            break;
                        }
                    }
                    if selected_idx == 0 && val_str != option_list[0] {
                        selected_idx = option_list.len() - 1;
                    }
                    state.option_selector_index = selected_idx;
                    state.option_selector_list = option_list;
                    state.option_selector_values.clear();
                    state.screen = AppScreen::SelectingGlobalSettingOption;
                }
                "kv-unified" | "metrics" | "ui" | "cache-prompt" | "context-shift" => {
                    let default_val =
                        matches!(selected_item.key, "kv-unified" | "ui" | "cache-prompt");
                    let current_val = state
                        .global_config
                        .get("llama-server-long")
                        .and_then(|l| l.get(selected_item.key))
                        .or_else(|| {
                            state
                                .global_config
                                .get("llama-herd")
                                .and_then(|lh| lh.get(selected_item.key))
                        })
                        .or_else(|| state.global_config.get(selected_item.key))
                        .and_then(serde_json::Value::as_bool)
                        .unwrap_or(default_val);
                    let next_val = !current_val;
                    if next_val == default_val {
                        crate::config::remove_global_config_value(
                            &mut state.global_config,
                            selected_item.key,
                        );
                    } else {
                        crate::config::update_global_config_value(
                            &mut state.global_config,
                            selected_item.key,
                            serde_json::Value::Bool(next_val),
                        );
                    }
                    let _ = crate::config::save_config(&state.config_path, &state.global_config);
                }
                _ => {
                    let val_str = crate::config::get_global_config_string(
                        &state.global_config,
                        selected_item.key,
                        selected_item.default_val,
                    );
                    state.validation_error = None;
                    state.screen = AppScreen::EditingGlobalSetting;
                    state.set_input_buffer(val_str);
                }
            }
        }
        KeyCode::Char('q') => {
            if state.has_unsaved_changes() {
                state.pending_discard_action = Some(PendingDiscardAction::QuitApp);
                state.screen = AppScreen::WarnDiscardChanges;
            } else {
                state.stop_active_server();
                should_quit = true;
            }
        }
        _ => {}
    }

    should_quit
}

/// Handles keyboard input when selecting an option for a global setting.
#[allow(clippy::too_many_lines)]
pub fn handle_selecting_global_setting_option(state: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => {
            state.option_selector_values.clear();
            state.screen = AppScreen::Settings;
        }
        KeyCode::Up if !state.option_selector_list.is_empty() => {
            if state.option_selector_index == 0 {
                state.option_selector_index = state.option_selector_list.len() - 1;
            } else {
                state.option_selector_index -= 1;
            }
        }
        KeyCode::Down if !state.option_selector_list.is_empty() => {
            state.option_selector_index =
                (state.option_selector_index + 1) % state.option_selector_list.len();
        }
        KeyCode::PageUp if !state.option_selector_list.is_empty() => {
            state.option_selector_index = state.option_selector_index.saturating_sub(10);
        }
        KeyCode::PageDown if !state.option_selector_list.is_empty() => {
            state.option_selector_index =
                (state.option_selector_index + 10).min(state.option_selector_list.len() - 1);
        }
        KeyCode::Home if !state.option_selector_list.is_empty() => {
            state.option_selector_index = 0;
        }
        KeyCode::End if !state.option_selector_list.is_empty() => {
            state.option_selector_index = state.option_selector_list.len() - 1;
        }
        KeyCode::Enter => {
            let Some(selected_opt) = state
                .option_selector_list
                .get(state.option_selector_index)
                .cloned()
            else {
                state.option_selector_values.clear();
                state.screen = AppScreen::Settings;
                return;
            };
            let canonical_opt = state
                .option_selector_values
                .get(state.option_selector_index)
                .cloned();
            let Some(selected_item) = ui::SETTINGS.get(state.settings_index) else {
                state.option_selector_values.clear();
                state.screen = AppScreen::Settings;
                return;
            };
            let key_to_update = selected_item.key;

            if key_to_update == "theme" {
                state.option_selector_values.clear();
                if let Some(preset) = theme::ThemePreset::all()
                    .iter()
                    .find(|p| p.display_name() == selected_opt)
                    .copied()
                {
                    state.theme_preset = preset;
                    let has_explicit_transparency = state
                        .global_config
                        .get("llama-herd")
                        .and_then(|lh| lh.get("theme-transparent"))
                        .or_else(|| state.global_config.get("theme-transparent"))
                        .is_some();
                    if !has_explicit_transparency {
                        state.theme_transparent = preset == theme::ThemePreset::Default;
                    }
                    state.reload_theme();
                    if preset == theme::ThemePreset::Default {
                        crate::config::remove_global_config_value(
                            &mut state.global_config,
                            "theme",
                        );
                    } else {
                        crate::config::update_global_config_value(
                            &mut state.global_config,
                            "theme",
                            serde_json::Value::String(preset.id().to_owned()),
                        );
                    }
                    let _ = crate::config::save_config(&state.config_path, &state.global_config);
                }
                state.screen = AppScreen::Settings;
            } else if selected_opt == RESCAN_DEVICES_LABEL {
                state.refresh_detected_devices(true);
                state.populate_global_device_selector(key_to_update);
            } else if selected_opt == "(Browse File...)" {
                state.option_selector_values.clear();
                let val_str = crate::config::get_global_config_string(
                    &state.global_config,
                    key_to_update,
                    selected_item.default_val,
                );
                let initial_path = if val_str == "none" || val_str.is_empty() {
                    state.models_dir.clone()
                } else {
                    let configured_path = PathBuf::from(&val_str);
                    if configured_path.is_dir() {
                        configured_path
                    } else {
                        configured_path
                            .parent()
                            .filter(|p| !p.as_os_str().is_empty())
                            .map_or_else(|| state.models_dir.clone(), std::path::Path::to_path_buf)
                    }
                };
                state.screen = AppScreen::PickingGlobalSettingFile;
                state.picker = Some(picker::FilePicker::new(
                    initial_path,
                    picker::PickerMode::File,
                ));
            } else if selected_opt == CUSTOM_MANUAL_LABEL {
                // Transition to manual entry
                state.option_selector_values.clear();
                let fallback_default = if matches!(key_to_update, "device" | "mmproj-device") {
                    ""
                } else {
                    selected_item.default_val
                };
                let val_str = crate::config::get_global_config_string(
                    &state.global_config,
                    key_to_update,
                    fallback_default,
                );
                state.validation_error = None;
                state.screen = AppScreen::EditingGlobalSetting;
                state.set_input_buffer(val_str);
            } else {
                let resolved_val = canonical_opt.unwrap_or(selected_opt);
                state.option_selector_values.clear();

                if key_to_update == "load-mode" {
                    crate::config::remove_global_config_value(&mut state.global_config, "mlock");
                    crate::config::remove_global_config_value(&mut state.global_config, "no-mmap");
                }
                let is_default = resolved_val == selected_item.default_val
                    || (matches!(key_to_update, "device" | "mmproj-device")
                        && (resolved_val.is_empty() || resolved_val.eq_ignore_ascii_case("auto")));
                // Selected standard option. Save it!
                if is_default {
                    crate::config::remove_global_config_value(
                        &mut state.global_config,
                        key_to_update,
                    );
                } else {
                    let val = if matches!(selected_item.key, "log-verbosity" | "port") {
                        if let Ok(num) = resolved_val.parse::<i64>() {
                            serde_json::Value::Number(num.into())
                        } else {
                            serde_json::Value::String(resolved_val)
                        }
                    } else {
                        serde_json::Value::String(resolved_val)
                    };
                    crate::config::update_global_config_value(
                        &mut state.global_config,
                        key_to_update,
                        val,
                    );
                }

                // Save config
                let _ = crate::config::save_config(&state.config_path, &state.global_config);

                state.screen = AppScreen::Settings;
            }
        }
        _ => {}
    }
}

#[derive(Clone, Copy)]
enum SettingNavAction {
    Step(isize),
    Page(isize),
    Home,
    End,
}

fn snap_filtered_setting(state: &mut AppState) {
    let filtered = state.filtered_setting_indices();
    if let Some(&first_idx) = filtered.first()
        && !filtered.contains(&state.settings_index)
    {
        state.settings_index = first_idx;
    }
}

fn navigate_settings(state: &mut AppState, action: SettingNavAction) {
    let filtered = state.filtered_setting_indices();
    if filtered.is_empty() {
        return;
    }
    let current_pos = filtered
        .iter()
        .position(|&i| i == state.settings_index)
        .unwrap_or(0);
    let len = filtered.len();
    let target_pos = match action {
        SettingNavAction::Step(-1) => {
            if current_pos == 0 {
                len - 1
            } else {
                current_pos - 1
            }
        }
        SettingNavAction::Step(_) => (current_pos + 1) % len,
        SettingNavAction::Page(delta) if delta < 0 => {
            current_pos.saturating_sub(delta.unsigned_abs())
        }
        SettingNavAction::Page(delta) => (current_pos + delta.unsigned_abs()).min(len - 1),
        SettingNavAction::Home => 0,
        SettingNavAction::End => len - 1,
    };
    state.settings_index = filtered[target_pos];
}
