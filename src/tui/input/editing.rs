use crate::tui::app::{AppScreen, AppState, CUSTOM_MANUAL_LABEL, RESCAN_DEVICES_LABEL};
use crate::tui::ui;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Handles keyboard input when typing/editing text and numeric parameters.
#[allow(
    clippy::too_many_lines,
    clippy::manual_let_else,
    clippy::option_if_let_else,
    clippy::cognitive_complexity
)]
pub fn handle_editing(state: &mut AppState, key: KeyEvent) -> bool {
    match key.code {
        KeyCode::Esc => {
            state.validation_error = None;
            state.input_cursor = None;
            if state.screen == AppScreen::EditingGlobalSetting {
                state.screen = AppScreen::Settings;
            } else {
                if state.screen == AppScreen::EditingMmprojDevice {
                    state.mmproj_device.clone_from(&state.mmproj_device_backup);
                }
                state.screen = AppScreen::Dashboard;
            }
        }
        KeyCode::Enter => {
            let prev_screen = state.screen;
            match state.screen {
                AppScreen::EditingCustomName => {
                    state.set_current_custom_name(state.input_buffer.clone());
                    state.screen = AppScreen::Dashboard;
                }
                AppScreen::EditingCtx => {
                    let val = state.input_buffer.trim().to_owned();
                    match crate::config::parse_ctx_str(&val) {
                        Ok(parsed) => {
                            state.ctx_str = val;
                            state.ctx = parsed;
                            state.screen = AppScreen::Dashboard;
                        }
                        Err(_) => {
                            state.validation_error =
                                Some("Invalid context size (e.g. 131072, 8k, 32k)".to_owned());
                        }
                    }
                }
                AppScreen::EditingNgl => {
                    let val = state.input_buffer.trim();
                    let is_valid = val.is_empty()
                        || val == "auto"
                        || val.parse::<usize>().is_ok()
                        || (val.starts_with("--") && val[2..].parse::<usize>().is_ok());
                    if is_valid {
                        state.ngl = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid layers count (e.g. auto, 32, --4)".to_owned());
                    }
                }
                AppScreen::EditingDraftNgl => {
                    let val = state.input_buffer.trim();
                    let is_valid = val.is_empty()
                        || val == "auto"
                        || val.parse::<usize>().is_ok()
                        || (val.starts_with("--") && val[2..].parse::<usize>().is_ok());
                    if is_valid {
                        state.draft_ngl = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid layers count (e.g. auto, 8, --1)".to_owned());
                    }
                }
                AppScreen::EditingMmprojDevice => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.eq_ignore_ascii_case("auto") {
                        state.mmproj_device.clear();
                        state.validation_error = None;
                        state.screen = AppScreen::Dashboard;
                    } else if crate::config::is_safe_value(&serde_json::Value::String(
                        val.to_owned(),
                    )) {
                        state.mmproj_device = if val.eq_ignore_ascii_case("none") {
                            "none".to_owned()
                        } else {
                            val.to_owned()
                        };
                        state.validation_error = None;
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid MMProj device ID (e.g. CUDA0, CUDA1, none)".to_owned());
                    }
                }
                AppScreen::EditingNCpuMoe => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<usize>().is_ok() {
                        state.n_cpu_moe = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid N-CPU-MoE layers count (e.g. 0, 12)".to_owned());
                    }
                }
                AppScreen::EditingMoeCacheMib => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<usize>().is_ok() {
                        state.moe_cache_mib = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid MoE Cache size in MiB (e.g. 2048)".to_owned());
                    }
                }
                AppScreen::EditingTemp => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<f64>().is_ok() {
                        state.temp = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error = Some("Invalid temperature (e.g. 0.8)".to_owned());
                    }
                }
                AppScreen::EditingTopP => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<f64>().is_ok() {
                        state.top_p = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid Top P threshold (e.g. 0.95)".to_owned());
                    }
                }
                AppScreen::EditingTopK => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<i64>().is_ok() {
                        state.top_k = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error = Some("Invalid Top K count (e.g. 40)".to_owned());
                    }
                }
                AppScreen::EditingTotalLayers => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() {
                        state.total_layers = None;
                        state.screen = AppScreen::Dashboard;
                    } else if let Ok(num) = val.parse::<usize>() {
                        state.total_layers = Some(num);
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid total layers count (e.g. 33)".to_owned());
                    }
                }
                AppScreen::EditingVariants => {
                    state.variants = state.input_buffer.trim().to_owned();
                    state.screen = AppScreen::Dashboard;
                }
                AppScreen::EditingConfigFileName => {
                    let fallback = state.original_config_file_name.as_str();
                    match crate::tui::app::preset_io::resolve_sanitized_config_filename(
                        &state.input_buffer,
                        fallback,
                    ) {
                        Ok(sanitized) => {
                            state.config_file_name = sanitized;
                            state.validation_error = None;
                            state.screen = AppScreen::Dashboard;
                        }
                        Err(err) => {
                            state.validation_error = Some(err);
                        }
                    }
                }
                AppScreen::EditingSpecDraftNMax => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<i64>().is_ok() {
                        state.spec_draft_n_max = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error = Some(
                            "Invalid speculative draft token predictions count (e.g. 4)".to_owned(),
                        );
                    }
                }
                AppScreen::EditingSpecDraftPMin => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<f64>().is_ok() {
                        state.spec_draft_p_min = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid minimum probability threshold (e.g. 0.85)".to_owned());
                    }
                }
                AppScreen::EditingSpecDraftNUbatch => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<usize>().is_ok() {
                        state.spec_draft_n_ubatch = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid micro-batch size for draft (e.g. 16)".to_owned());
                    }
                }
                AppScreen::EditingMinP => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<f64>().is_ok() {
                        state.min_p = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid Min P threshold (e.g. 0.05)".to_owned());
                    }
                }
                AppScreen::EditingRepeatPenalty => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<f64>().is_ok() {
                        state.repeat_penalty = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid repeat penalty (e.g. 1.1)".to_owned());
                    }
                }
                AppScreen::EditingRepeatLastN => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<i64>().is_ok() {
                        state.repeat_last_n = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid repeat last N count (e.g. 64)".to_owned());
                    }
                }
                AppScreen::EditingReasoningBudget => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<i64>().is_ok() {
                        state.reasoning_budget = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid token budget for thinking (e.g. -1, 1024)".to_owned());
                    }
                }
                AppScreen::EditingDryMultiplier => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<f64>().is_ok() {
                        state.dry_multiplier = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid DRY multiplier (e.g. 0.8)".to_owned());
                    }
                }
                AppScreen::EditingDryBase => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<f64>().is_ok() {
                        state.dry_base = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error = Some("Invalid DRY base (e.g. 1.75)".to_owned());
                    }
                }
                AppScreen::EditingDryAllowedLength => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<i64>().is_ok() {
                        state.dry_allowed_length = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid DRY allowed sequence length (e.g. 2)".to_owned());
                    }
                }
                AppScreen::EditingDryPenaltyLastN => {
                    let val = state.input_buffer.trim();
                    if val.is_empty() || val.parse::<i64>().is_ok() {
                        state.dry_penalty_last_n = val.to_owned();
                        state.screen = AppScreen::Dashboard;
                    } else {
                        state.validation_error =
                            Some("Invalid DRY penalty last N count (e.g. -1)".to_owned());
                    }
                }
                AppScreen::EditingDrySequenceBreaker => {
                    state.dry_sequence_breaker = state.input_buffer.trim().to_owned();
                    state.screen = AppScreen::Dashboard;
                }
                AppScreen::EditingGlobalSetting => {
                    let val_str = state.input_buffer.trim().to_owned();
                    let Some(selected_item) = ui::SETTINGS.get(state.settings_index) else {
                        state.validation_error = None;
                        state.screen = AppScreen::Settings;
                        return false;
                    };
                    let key_to_update = selected_item.key;

                    let is_valid = match selected_item.key {
                        "port" | "threads" => val_str == "auto" || val_str.parse::<i64>().is_ok(),
                        "device" | "mmproj-device" => {
                            val_str.is_empty()
                                || crate::config::is_safe_value(&serde_json::Value::String(
                                    val_str.clone(),
                                ))
                        }
                        "np"
                        | "batch-size"
                        | "ubatch-size"
                        | "models-max"
                        | "sleep-idle-seconds"
                        | "models-memory-margin"
                        | "ctx-checkpoints"
                        | "checkpoint-min-step"
                        | "log-verbosity"
                        | "cache-ram"
                        | "fitt"
                        | "moe-cache-mib" => val_str.parse::<i64>().is_ok(),
                        _ => true,
                    };

                    if !is_valid {
                        state.validation_error =
                            Some(format!("Invalid value for {}", selected_item.label));
                        return false;
                    }

                    if key_to_update == "load-mode" {
                        crate::config::remove_global_config_value(
                            &mut state.global_config,
                            "mlock",
                        );
                        crate::config::remove_global_config_value(
                            &mut state.global_config,
                            "no-mmap",
                        );
                    }

                    let is_default = val_str == selected_item.default_val
                        || (matches!(key_to_update, "device" | "mmproj-device")
                            && (val_str.is_empty() || val_str.eq_ignore_ascii_case("auto")));

                    if is_default {
                        crate::config::remove_global_config_value(
                            &mut state.global_config,
                            key_to_update,
                        );
                    } else {
                        match selected_item.key {
                            "host" | "flash-attn" | "cache-type-k" | "cache-type-v" | "api-key"
                            | "device" | "mmproj-device" | "api-key-file" | "ssl-key-file"
                            | "ssl-cert-file" | "split-mode" | "numa" | "load-mode" | "fit"
                            | "tensor-split" => {
                                let normalized =
                                    if matches!(key_to_update, "device" | "mmproj-device")
                                        && val_str.eq_ignore_ascii_case("none")
                                    {
                                        "none".to_owned()
                                    } else {
                                        val_str
                                    };
                                crate::config::update_global_config_value(
                                    &mut state.global_config,
                                    key_to_update,
                                    serde_json::Value::String(normalized),
                                );
                            }
                            "port" | "threads" => {
                                let val = if val_str == "auto" {
                                    serde_json::Value::String(val_str)
                                } else if let Ok(num) = val_str.parse::<i64>() {
                                    serde_json::Value::Number(num.into())
                                } else {
                                    serde_json::Value::String(val_str)
                                };
                                crate::config::update_global_config_value(
                                    &mut state.global_config,
                                    key_to_update,
                                    val,
                                );
                            }
                            "np"
                            | "batch-size"
                            | "ubatch-size"
                            | "models-max"
                            | "sleep-idle-seconds"
                            | "models-memory-margin"
                            | "ctx-checkpoints"
                            | "checkpoint-min-step"
                            | "log-verbosity"
                            | "cache-ram"
                            | "fitt"
                            | "moe-cache-mib" => {
                                if let Ok(num) = val_str.parse::<i64>() {
                                    crate::config::update_global_config_value(
                                        &mut state.global_config,
                                        key_to_update,
                                        serde_json::Value::Number(num.into()),
                                    );
                                }
                            }
                            _ => {}
                        }
                    }

                    // Save config
                    let _ = crate::config::save_config(&state.config_path, &state.global_config);

                    state.validation_error = None;
                    state.screen = AppScreen::Settings;
                }
                _ => {}
            }
            if state.screen != prev_screen {
                state.input_cursor = None;
            }
        }
        KeyCode::Up => {
            if state.screen == AppScreen::EditingConfigFileName
                && !state.similar_config_files.is_empty()
            {
                let len = state.similar_config_files.len();
                state.similar_config_index = Some(match state.similar_config_index {
                    Some(idx) => {
                        if idx == 0 {
                            len - 1
                        } else {
                            idx - 1
                        }
                    }
                    None => len - 1,
                });
                if let Some(idx) = state.similar_config_index {
                    state.set_input_buffer(state.similar_config_files[idx].clone());
                }
            }
        }
        KeyCode::Down => {
            if state.screen == AppScreen::EditingConfigFileName
                && !state.similar_config_files.is_empty()
            {
                let len = state.similar_config_files.len();
                state.similar_config_index = Some(match state.similar_config_index {
                    Some(idx) => (idx + 1) % len,
                    None => 0,
                });
                if let Some(idx) = state.similar_config_index {
                    state.set_input_buffer(state.similar_config_files[idx].clone());
                }
            }
        }
        KeyCode::Left => {
            let cur = state.effective_input_cursor();
            state.input_cursor = Some(cur.saturating_sub(1));
        }
        KeyCode::Right => {
            let cur = state.effective_input_cursor();
            let max = state.input_buffer.chars().count();
            state.input_cursor = Some((cur + 1).min(max));
        }
        KeyCode::Home => {
            state.input_cursor = Some(0);
        }
        KeyCode::End => {
            state.input_cursor = None;
        }
        KeyCode::Char('u' | 'U') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            state.input_buffer.clear();
            state.input_cursor = None;
            state.validation_error = None;
            sync_similar_config_index(state);
        }
        KeyCode::Char('w' | 'W') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            delete_word_before_cursor(state);
            state.validation_error = None;
            sync_similar_config_index(state);
        }
        KeyCode::Backspace => {
            delete_char_before_cursor(state);
            state.validation_error = None;
            sync_similar_config_index(state);
        }
        KeyCode::Delete => {
            delete_char_at_cursor(state);
            state.validation_error = None;
            sync_similar_config_index(state);
        }
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            insert_char_at_cursor(state, c);
            state.validation_error = None;
            sync_similar_config_index(state);
        }
        _ => {}
    }

    false
}

/// Handles keyboard input for selection modal popups (`MMProj`, Draft model, Reasoning, Speculative, Variants, Ctx).
#[allow(clippy::too_many_lines)]
pub fn handle_selecting(state: &mut AppState, key: KeyEvent) {
    match state.screen {
        AppScreen::SelectingMMProj => {
            if step_list_index(&mut state.mmproj_index, state.mmproj_list.len(), key.code) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.mmproj_index = state.mmproj_index_backup;
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    state.screen = AppScreen::Dashboard;
                }
                _ => {}
            }
        }
        AppScreen::SelectingMmprojDevice => {
            if step_list_index(
                &mut state.option_selector_index,
                state.option_selector_list.len(),
                key.code,
            ) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.mmproj_device.clone_from(&state.mmproj_device_backup);
                    state.option_selector_values.clear();
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    let Some(selected_opt) = state
                        .option_selector_list
                        .get(state.option_selector_index)
                        .cloned()
                    else {
                        state.option_selector_values.clear();
                        state.screen = AppScreen::Dashboard;
                        return;
                    };
                    if selected_opt == RESCAN_DEVICES_LABEL {
                        state.refresh_detected_devices(true);
                        state.populate_dashboard_mmproj_device_selector();
                    } else if selected_opt == CUSTOM_MANUAL_LABEL {
                        state.option_selector_values.clear();
                        state.validation_error = None;
                        let current_dev = state.mmproj_device.clone();
                        state.set_input_buffer(current_dev);
                        state.screen = AppScreen::EditingMmprojDevice;
                    } else {
                        let resolved = state
                            .option_selector_values
                            .get(state.option_selector_index)
                            .cloned()
                            .unwrap_or(selected_opt);
                        state.mmproj_device = resolved;
                        state.option_selector_values.clear();
                        state.screen = AppScreen::Dashboard;
                    }
                }
                _ => {}
            }
        }
        AppScreen::SelectingDraftModel => {
            if step_list_index(&mut state.draft_index, state.draft_list.len(), key.code) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.draft_index = state.draft_index_backup;
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    if let Some(selected_draft) = state.draft_list.get(state.draft_index) {
                        if selected_draft.is_none() {
                            state.draft_ngl = String::new();
                        } else if state.draft_ngl.is_empty() {
                            state.draft_ngl = "auto".to_owned();
                        }
                    }
                    state.screen = AppScreen::Dashboard;
                }
                _ => {}
            }
        }
        AppScreen::SelectingReasoning => {
            if step_list_index(
                &mut state.reasoning_index,
                state.reasoning_list.len(),
                key.code,
            ) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.reasoning_index = state.reasoning_index_backup;
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    if let Some(val) = state.reasoning_list.get(state.reasoning_index) {
                        state.reasoning.clone_from(val);
                    }
                    state.screen = AppScreen::Dashboard;
                }
                _ => {}
            }
        }
        AppScreen::SelectingReasoningFormat => {
            if step_list_index(
                &mut state.reasoning_format_index,
                state.reasoning_format_list.len(),
                key.code,
            ) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.reasoning_format_index = state.reasoning_format_index_backup;
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    if let Some(val) = state
                        .reasoning_format_list
                        .get(state.reasoning_format_index)
                    {
                        state.reasoning_format.clone_from(val);
                    }
                    state.screen = AppScreen::Dashboard;
                }
                _ => {}
            }
        }
        AppScreen::SelectingReasoningEffort => {
            if step_list_index(
                &mut state.reasoning_effort_index,
                state.reasoning_effort_list.len(),
                key.code,
            ) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.reasoning_effort_index = state.reasoning_effort_index_backup;
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    if let Some(val) = state
                        .reasoning_effort_list
                        .get(state.reasoning_effort_index)
                    {
                        state.reasoning_effort.clone_from(val);
                    }
                    state.screen = AppScreen::Dashboard;
                }
                _ => {}
            }
        }
        AppScreen::SelectingReasoningPreserve => {
            if step_list_index(
                &mut state.reasoning_preserve_index,
                state.reasoning_preserve_list.len(),
                key.code,
            ) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.reasoning_preserve_index = state.reasoning_preserve_index_backup;
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    if let Some(val) = state
                        .reasoning_preserve_list
                        .get(state.reasoning_preserve_index)
                    {
                        state.reasoning_preserve.clone_from(val);
                    }
                    state.screen = AppScreen::Dashboard;
                }
                _ => {}
            }
        }
        AppScreen::SelectingSpecType => {
            if step_list_index(
                &mut state.spec_type_index,
                state.spec_type_list.len(),
                key.code,
            ) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.spec_type_index = state.spec_type_backup;
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    if let Some(val) = state.spec_type_list.get(state.spec_type_index) {
                        state.spec_type.clone_from(val);
                    }
                    state.screen = AppScreen::Dashboard;
                }
                _ => {}
            }
        }
        AppScreen::SelectingSpecDraftSampling => {
            if step_list_index(
                &mut state.spec_draft_sampling_index,
                state.spec_draft_sampling_list.len(),
                key.code,
            ) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.spec_draft_sampling_index = state.spec_draft_sampling_backup;
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    if let Some(val) = state
                        .spec_draft_sampling_list
                        .get(state.spec_draft_sampling_index)
                    {
                        state.spec_draft_sampling.clone_from(val);
                    }
                    state.screen = AppScreen::Dashboard;
                }
                _ => {}
            }
        }
        AppScreen::SelectingVariants => {
            if step_list_index(
                &mut state.option_selector_index,
                state.option_selector_list.len(),
                key.code,
            ) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    if let Some(selected_opt) = state
                        .option_selector_list
                        .get(state.option_selector_index)
                        .cloned()
                    {
                        if selected_opt == "(Custom / Manual...)" {
                            state.validation_error = None;
                            state.screen = AppScreen::EditingVariants;
                            state.set_input_buffer(state.variants.clone());
                        } else {
                            state.variants = selected_opt;
                            state.screen = AppScreen::Dashboard;
                        }
                    } else {
                        state.screen = AppScreen::Dashboard;
                    }
                }
                _ => {}
            }
        }
        AppScreen::SelectingCtx => {
            if step_list_index(
                &mut state.option_selector_index,
                state.option_selector_list.len(),
                key.code,
            ) {
                return;
            }
            match key.code {
                KeyCode::Esc => {
                    state.screen = AppScreen::Dashboard;
                }
                KeyCode::Enter => {
                    if let Some(selected_opt) = state
                        .option_selector_list
                        .get(state.option_selector_index)
                        .cloned()
                    {
                        if selected_opt == "(Custom / Manual...)" {
                            state.validation_error = None;
                            state.screen = AppScreen::EditingCtx;
                            state.set_input_buffer(state.ctx_str.clone());
                        } else {
                            let raw_ctx = selected_opt
                                .split_whitespace()
                                .next()
                                .unwrap_or(&selected_opt);
                            if let Ok(parsed) = crate::config::parse_ctx_str(raw_ctx) {
                                state.ctx_str = if parsed > 0 && parsed % 1024 == 0 {
                                    format!("{}k", parsed / 1024)
                                } else {
                                    parsed.to_string()
                                };
                                state.ctx = parsed;
                                state.screen = AppScreen::Dashboard;
                            }
                        }
                    } else {
                        state.screen = AppScreen::Dashboard;
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}

/// Handles keyboard input for the Save Config confirmation dialog.
pub fn handle_confirm_save_config(state: &mut AppState, key: KeyEvent) {
    match key.code {
        KeyCode::Esc => {
            state.screen = AppScreen::Dashboard;
        }
        KeyCode::Char(' ') => {
            state.backup_config = !state.backup_config;
        }
        KeyCode::Up => {
            state.confirm_save_scroll = state.confirm_save_scroll.saturating_sub(1);
        }
        KeyCode::Down => {
            let max_idx = state.collect_unsaved_changes().len().saturating_sub(1);
            state.confirm_save_scroll = state.confirm_save_scroll.saturating_add(1).min(max_idx);
        }
        KeyCode::PageUp => {
            state.confirm_save_scroll = state.confirm_save_scroll.saturating_sub(10);
        }
        KeyCode::PageDown => {
            let max_idx = state.collect_unsaved_changes().len().saturating_sub(1);
            state.confirm_save_scroll = state.confirm_save_scroll.saturating_add(10).min(max_idx);
        }
        KeyCode::Home => {
            state.confirm_save_scroll = 0;
        }
        KeyCode::End => {
            state.confirm_save_scroll = state.collect_unsaved_changes().len().saturating_sub(1);
        }
        KeyCode::Enter => {
            match state.save_current_preset_config(state.backup_config) {
                Ok(()) => {
                    state.startup_error = None;
                    state.validation_error = None;
                }
                Err(e) => {
                    state.startup_error = Some(format!("Failed to save config: {e}"));
                }
            }
            state.screen = AppScreen::Dashboard;
        }
        _ => {}
    }
}

/// Handles keyboard input for the Discard Changes warning dialog.
#[must_use]
pub fn handle_warn_discard_changes(state: &mut AppState, key: KeyEvent) -> bool {
    let return_screen = match state.active_tab {
        1 => AppScreen::Settings,
        2 => AppScreen::Logs,
        _ => AppScreen::Dashboard,
    };
    match key.code {
        KeyCode::Esc | KeyCode::Char('n' | 'N') => {
            state.pending_discard_action = None;
            state.screen = return_screen;
            false
        }
        KeyCode::Enter | KeyCode::Char('y' | 'Y') => {
            let Some(action) = state.pending_discard_action.take() else {
                state.screen = return_screen;
                return false;
            };
            match action {
                crate::tui::app::PendingDiscardAction::SwitchPreset(target) => {
                    if target < state.presets.len() {
                        state.preset_index = target;
                    } else {
                        state.preset_index = 0;
                    }
                    let mut matched = false;
                    for (m_idx, model) in state.grouped_models.iter_mut().enumerate() {
                        if let Some(v_idx) = model
                            .variants
                            .iter()
                            .position(|v| v.preset_index == Some(state.preset_index))
                        {
                            state.selected_model_index = m_idx;
                            model.selected_variant_index = v_idx;
                            matched = true;
                            break;
                        }
                    }
                    if !matched && !state.grouped_models.is_empty() {
                        state.selected_model_index = 0;
                        state.grouped_models[0].selected_variant_index = 0;
                    }
                    state.sync_models_list_state();
                    state.load_current_preset_settings(None);
                    state.screen = AppScreen::Dashboard;
                    false
                }
                crate::tui::app::PendingDiscardAction::SwitchModel(model_idx) => {
                    state.select_model(model_idx);
                    state.screen = AppScreen::Dashboard;
                    false
                }
                crate::tui::app::PendingDiscardAction::ToggleShowHidden => {
                    state.toggle_show_hidden();
                    state.screen = AppScreen::Dashboard;
                    false
                }
                crate::tui::app::PendingDiscardAction::OpenModelsDirPicker => {
                    state.load_current_preset_settings(None);
                    state.open_models_dir_picker();
                    false
                }
                crate::tui::app::PendingDiscardAction::QuitApp => {
                    state.stop_active_server();
                    true
                }
            }
        }
        _ => false,
    }
}

fn step_list_index(index: &mut usize, len: usize, code: KeyCode) -> bool {
    if len == 0 {
        return false;
    }
    match code {
        KeyCode::Up => {
            if *index == 0 {
                *index = len - 1;
            } else {
                *index -= 1;
            }
            true
        }
        KeyCode::Down => {
            *index = (*index + 1) % len;
            true
        }
        KeyCode::PageUp => {
            *index = index.saturating_sub(10);
            true
        }
        KeyCode::PageDown => {
            *index = (*index + 10).min(len - 1);
            true
        }
        KeyCode::Home => {
            *index = 0;
            true
        }
        KeyCode::End => {
            *index = len - 1;
            true
        }
        _ => false,
    }
}

fn char_to_byte_idx(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map_or(s.len(), |(byte_idx, _)| byte_idx)
}

fn insert_char_at_cursor(state: &mut AppState, c: char) {
    let clamped = state.effective_input_cursor();
    let char_count = state.input_buffer.chars().count();
    let byte_idx = char_to_byte_idx(&state.input_buffer, clamped);
    state.input_buffer.insert(byte_idx, c);
    state.input_cursor = if clamped == char_count {
        None
    } else {
        Some(clamped + 1)
    };
}

fn delete_char_before_cursor(state: &mut AppState) {
    let clamped = state.effective_input_cursor();
    if clamped == 0 {
        return;
    }
    let char_count = state.input_buffer.chars().count();
    let start = char_to_byte_idx(&state.input_buffer, clamped - 1);
    let end = char_to_byte_idx(&state.input_buffer, clamped);
    state.input_buffer.replace_range(start..end, "");
    state.input_cursor = if clamped == char_count {
        None
    } else {
        Some(clamped - 1)
    };
}

fn delete_char_at_cursor(state: &mut AppState) {
    let char_count = state.input_buffer.chars().count();
    let clamped = state.effective_input_cursor();
    if clamped >= char_count {
        return;
    }
    let start = char_to_byte_idx(&state.input_buffer, clamped);
    let end = char_to_byte_idx(&state.input_buffer, clamped + 1);
    state.input_buffer.replace_range(start..end, "");
    state.input_cursor = Some(clamped);
}

fn delete_word_before_cursor(state: &mut AppState) {
    let clamped = state.effective_input_cursor();
    if clamped == 0 {
        return;
    }
    let char_count = state.input_buffer.chars().count();
    let chars: Vec<char> = state.input_buffer.chars().collect();
    let mut new_pos = clamped;
    while new_pos > 0 && chars[new_pos - 1].is_whitespace() {
        new_pos -= 1;
    }
    while new_pos > 0 && !chars[new_pos - 1].is_whitespace() {
        new_pos -= 1;
    }
    let start = char_to_byte_idx(&state.input_buffer, new_pos);
    let end = char_to_byte_idx(&state.input_buffer, clamped);
    state.input_buffer.replace_range(start..end, "");
    state.input_cursor = if clamped == char_count {
        None
    } else {
        Some(new_pos)
    };
}

fn sync_similar_config_index(state: &mut AppState) {
    if state.screen == AppScreen::EditingConfigFileName {
        state.similar_config_index = state
            .similar_config_files
            .iter()
            .position(|f| f == &state.input_buffer);
    }
}
