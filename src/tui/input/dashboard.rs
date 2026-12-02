use crate::tui::TuiEvent;
use crate::tui::app::{AppScreen, AppState, DashboardFocus, DashboardParam, PendingDiscardAction};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// Handles keyboard input for the Dashboard screen (Tab 1).
#[allow(
    clippy::too_many_lines,
    clippy::manual_let_else,
    clippy::option_if_let_else
)]
pub fn handle_dashboard(
    state: &mut AppState,
    key: KeyEvent,
    event_tx: &std::sync::mpsc::Sender<TuiEvent>,
) -> bool {
    let mut should_quit = false;

    if state.dashboard_focus == DashboardFocus::Left && state.model_filter_active {
        match key.code {
            KeyCode::Esc => {
                state.model_filter.clear();
                state.model_filter_active = false;
                return false;
            }
            KeyCode::Enter => {
                state.model_filter_active = false;
                return false;
            }
            KeyCode::Backspace => {
                state.model_filter.pop();
                snap_filtered_model_selection(state);
                return false;
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                state.model_filter.push(c);
                snap_filtered_model_selection(state);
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
        KeyCode::Char('q') => {
            if state.has_unsaved_changes() {
                state.pending_discard_action = Some(PendingDiscardAction::QuitApp);
                state.screen = AppScreen::WarnDiscardChanges;
            } else {
                state.stop_active_server();
                should_quit = true;
            }
        }
        KeyCode::Char('/') if state.dashboard_focus == DashboardFocus::Left => {
            state.model_filter_active = true;
        }
        KeyCode::Esc if state.dashboard_focus == DashboardFocus::Left => {
            if state.model_filter.is_empty() {
                state.startup_error = None;
            } else {
                state.model_filter.clear();
            }
        }
        KeyCode::Char('s') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            if state.has_unsaved_changes() {
                state.confirm_save_scroll = 0;
                state.screen = AppScreen::ConfirmSaveConfig;
                state.backup_config = true;
            } else if state.is_router_mode
                && crate::discovery::generate_presets_ini(
                    &state.models_dir,
                    &state.preset_path,
                    &state.global_config,
                )
                .is_ok()
            {
                state.finalize_post_save_router_sync();
            }
        }
        KeyCode::Char('h' | 'H') if state.dashboard_focus == DashboardFocus::Left => {
            if state.has_unsaved_changes() {
                state.pending_discard_action = Some(PendingDiscardAction::ToggleShowHidden);
                state.screen = AppScreen::WarnDiscardChanges;
            } else {
                state.toggle_show_hidden();
            }
        }
        KeyCode::Char(' ')
            if state.dashboard_focus == DashboardFocus::Right
                && state.dashboard_param_index == DashboardParam::Hidden.to_index() =>
        {
            state.hidden = !state.hidden;
        }
        KeyCode::Char(' ')
            if state.dashboard_focus == DashboardFocus::Right
                && state.dashboard_param_index == DashboardParam::MmprojDevice.to_index() =>
        {
            open_mmproj_device_selector(state);
        }
        KeyCode::Tab | KeyCode::BackTab => {
            state.dashboard_focus = match state.dashboard_focus {
                DashboardFocus::Left => DashboardFocus::Right,
                DashboardFocus::Right => DashboardFocus::Left,
            };
        }
        KeyCode::Up => {
            if state.dashboard_focus == DashboardFocus::Right {
                state.dashboard_param_index =
                    DashboardParam::prev_index(state.dashboard_param_index);
            } else {
                navigate_models(state, ModelNavAction::Step(-1));
            }
        }
        KeyCode::Down => {
            if state.dashboard_focus == DashboardFocus::Right {
                state.dashboard_param_index =
                    DashboardParam::next_index(state.dashboard_param_index);
            } else {
                navigate_models(state, ModelNavAction::Step(1));
            }
        }
        KeyCode::PageUp => {
            if state.dashboard_focus == DashboardFocus::Right {
                state.dashboard_param_index = state.dashboard_param_index.saturating_sub(8);
            } else {
                navigate_models(state, ModelNavAction::Page(-10));
            }
        }
        KeyCode::PageDown => {
            if state.dashboard_focus == DashboardFocus::Right {
                state.dashboard_param_index =
                    (state.dashboard_param_index + 8).min(DashboardParam::COUNT - 1);
            } else {
                navigate_models(state, ModelNavAction::Page(10));
            }
        }
        KeyCode::Home => {
            if state.dashboard_focus == DashboardFocus::Right {
                state.dashboard_param_index = 0;
            } else {
                navigate_models(state, ModelNavAction::Home);
            }
        }
        KeyCode::End => {
            if state.dashboard_focus == DashboardFocus::Right {
                state.dashboard_param_index = DashboardParam::COUNT - 1;
            } else {
                navigate_models(state, ModelNavAction::End);
            }
        }
        KeyCode::Left if state.dashboard_focus == DashboardFocus::Left => {
            if !state.grouped_models.is_empty() {
                let model_idx = state
                    .selected_model_index
                    .min(state.grouped_models.len() - 1);
                let model = &state.grouped_models[model_idx];
                if model.variants.len() > 1 {
                    let target_var_idx = if model.selected_variant_index == 0 {
                        model.variants.len() - 1
                    } else {
                        model.selected_variant_index - 1
                    };
                    let target_preset_idx = model.variants[target_var_idx].preset_index;
                    if state.has_unsaved_changes() {
                        state.pending_discard_action = Some(target_preset_idx.map_or(
                            PendingDiscardAction::SwitchModel(model_idx),
                            PendingDiscardAction::SwitchPreset,
                        ));
                        state.screen = AppScreen::WarnDiscardChanges;
                    } else {
                        state.cycle_variant_prev();
                    }
                }
            }
        }
        KeyCode::Right if state.dashboard_focus == DashboardFocus::Left => {
            if !state.grouped_models.is_empty() {
                let model_idx = state
                    .selected_model_index
                    .min(state.grouped_models.len() - 1);
                let model = &state.grouped_models[model_idx];
                if model.variants.len() > 1 {
                    let target_var_idx = (model.selected_variant_index + 1) % model.variants.len();
                    let target_preset_idx = model.variants[target_var_idx].preset_index;
                    if state.has_unsaved_changes() {
                        state.pending_discard_action = Some(target_preset_idx.map_or(
                            PendingDiscardAction::SwitchModel(model_idx),
                            PendingDiscardAction::SwitchPreset,
                        ));
                        state.screen = AppScreen::WarnDiscardChanges;
                    } else {
                        state.cycle_variant_next();
                    }
                }
            }
        }
        KeyCode::Enter if state.dashboard_focus == DashboardFocus::Left => {
            state.dashboard_focus = DashboardFocus::Right;
        }
        KeyCode::Esc if state.dashboard_focus == DashboardFocus::Right => {
            state.dashboard_focus = DashboardFocus::Left;
        }
        KeyCode::F(6) => {
            // Spawns router mode server
            let preset_ini_path = match crate::discovery::generate_presets_ini(
                &state.models_dir,
                &state.preset_path,
                &state.global_config,
            ) {
                Ok(p) => p,
                Err(err) => {
                    state.startup_error =
                        Some(format!("Router launch failed to generate presets: {err}"));
                    return false;
                }
            };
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
            let resolved_port = match crate::launcher::resolve_port_for_host(&port_str, host) {
                Ok(p) => p,
                Err(err) => {
                    state.startup_error = Some(format!(
                        "Router launch failed to resolve port '{port_str}': {err}"
                    ));
                    return false;
                }
            };
            let launch_args = crate::launcher::build_router_launch_parameters(
                &state.server_exe,
                &preset_ini_path,
                &state.global_config,
                resolved_port,
            );
            match state.launch_managed_server(launch_args, None, true, event_tx) {
                Ok(()) => state.startup_error = None,
                Err(err) => state.startup_error = Some(err),
            }
        }
        KeyCode::F(5) => {
            let is_hidden = state
                .grouped_models
                .get(state.selected_model_index)
                .is_some_and(|m| m.is_hidden)
                || state.hidden;
            if is_hidden {
                state.startup_error = Some(
                    "Cannot launch hidden model. Unhide it first or press [F6] for Router Mode."
                        .to_owned(),
                );
                return false;
            }
            if let Some((_preset_name, model_path)) = state.presets.get(state.preset_index) {
                let model_path = model_path.clone();
                // Spawns preset server
                let assets = crate::discovery::discover_assets(&model_path, &state.models_dir);
                let settings = state.get_user_settings();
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
                let resolved_port = match crate::launcher::resolve_port_for_host(&port_str, host) {
                    Ok(p) => p,
                    Err(err) => {
                        state.startup_error =
                            Some(format!("Launch failed to resolve port '{port_str}': {err}"));
                        return false;
                    }
                };
                let launch_args = crate::launcher::build_launch_parameters(
                    &state.server_exe,
                    &model_path,
                    &assets,
                    &settings,
                    &state.global_config,
                    resolved_port,
                );
                let model_name = settings.model_alias;
                match state.launch_managed_server(launch_args, model_name, false, event_tx) {
                    Ok(()) => state.startup_error = None,
                    Err(err) => state.startup_error = Some(err),
                }
            } else {
                state.startup_error = Some("No model preset selected to launch.".to_owned());
            }
        }
        KeyCode::Enter if state.dashboard_focus == DashboardFocus::Right => {
            let Some(param) = DashboardParam::from_index(state.dashboard_param_index) else {
                return false;
            };
            state.validation_error = None;
            match param {
                DashboardParam::CustomName => {
                    state.screen = AppScreen::EditingCustomName;
                    let val = state.current_custom_name().to_owned();
                    state.set_input_buffer(val);
                }
                DashboardParam::TargetConfigFile => {
                    state.screen = AppScreen::EditingConfigFileName;
                    let val = state.config_file_name.clone();
                    state.set_input_buffer(val);
                    let model_path_opt = state
                        .grouped_models
                        .get(state.selected_model_index)
                        .map(|m| &m.model_path)
                        .or_else(|| state.presets.get(state.preset_index).map(|(_, p)| p));
                    if let Some(model_path) = model_path_opt {
                        state.similar_config_files =
                            crate::config::find_similar_config_files(model_path, &state.models_dir);
                        state.similar_config_index = state
                            .similar_config_files
                            .iter()
                            .position(|f| f == &state.input_buffer);
                    } else {
                        state.similar_config_files.clear();
                        state.similar_config_index = None;
                    }
                }
                DashboardParam::TotalLayers => {
                    state.screen = AppScreen::EditingTotalLayers;
                    state.set_input_buffer(state.total_layers.map_or_default(|l| format!("{l}")));
                }
                DashboardParam::Variants => {
                    let option_list = vec![
                        "all".to_owned(),
                        "base".to_owned(),
                        "draft".to_owned(),
                        "vision".to_owned(),
                        "draft-vision".to_owned(),
                        "draft, draft-vision".to_owned(),
                        "base, vision".to_owned(),
                        "base, draft".to_owned(),
                        "(Custom / Manual...)".to_owned(),
                    ];
                    let val_str = state.variants.trim();
                    let mut selected_idx = option_list.len() - 1;
                    for (idx, opt) in option_list.iter().enumerate() {
                        if opt == val_str {
                            selected_idx = idx;
                            break;
                        }
                    }
                    state.option_selector_index = selected_idx;
                    state.option_selector_list = option_list;
                    state.screen = AppScreen::SelectingVariants;
                }
                DashboardParam::Hidden => {
                    state.hidden = !state.hidden;
                }
                DashboardParam::CtxSize => {
                    let option_list = vec![
                        "4096 (4k)".to_owned(),
                        "8192 (8k)".to_owned(),
                        "16384 (16k)".to_owned(),
                        "32768 (32k)".to_owned(),
                        "65536 (64k)".to_owned(),
                        "131072 (128k)".to_owned(),
                        "262144 (256k)".to_owned(),
                        "524288 (512k)".to_owned(),
                        "(Custom / Manual...)".to_owned(),
                    ];
                    let curr_display = crate::config::format_ctx_display(&state.ctx_str);
                    let mut selected_idx = option_list.len() - 1;
                    for (idx, opt) in option_list.iter().enumerate() {
                        if opt == &curr_display {
                            selected_idx = idx;
                            break;
                        }
                    }
                    state.option_selector_index = selected_idx;
                    state.option_selector_list = option_list;
                    state.screen = AppScreen::SelectingCtx;
                }
                DashboardParam::Ngl => {
                    state.screen = AppScreen::EditingNgl;
                    state.set_input_buffer(state.ngl.clone());
                }
                DashboardParam::Mmproj => {
                    state.mmproj_index_backup = state.mmproj_index;
                    state.screen = AppScreen::SelectingMMProj;
                }
                DashboardParam::MmprojDevice => {
                    open_mmproj_device_selector(state);
                }
                DashboardParam::NCpuMoe => {
                    state.screen = AppScreen::EditingNCpuMoe;
                    state.set_input_buffer(state.n_cpu_moe.clone());
                }
                DashboardParam::MoeCacheMib => {
                    state.screen = AppScreen::EditingMoeCacheMib;
                    state.set_input_buffer(state.moe_cache_mib.clone());
                }
                DashboardParam::Temp => {
                    state.screen = AppScreen::EditingTemp;
                    state.set_input_buffer(state.temp.clone());
                }
                DashboardParam::TopP => {
                    state.screen = AppScreen::EditingTopP;
                    state.set_input_buffer(state.top_p.clone());
                }
                DashboardParam::TopK => {
                    state.screen = AppScreen::EditingTopK;
                    state.set_input_buffer(state.top_k.clone());
                }
                DashboardParam::MinP => {
                    state.screen = AppScreen::EditingMinP;
                    state.set_input_buffer(state.min_p.clone());
                }
                DashboardParam::RepeatPenalty => {
                    state.screen = AppScreen::EditingRepeatPenalty;
                    state.set_input_buffer(state.repeat_penalty.clone());
                }
                DashboardParam::RepeatLastN => {
                    state.screen = AppScreen::EditingRepeatLastN;
                    state.set_input_buffer(state.repeat_last_n.clone());
                }
                DashboardParam::DryMultiplier => {
                    state.screen = AppScreen::EditingDryMultiplier;
                    state.set_input_buffer(state.dry_multiplier.clone());
                }
                DashboardParam::DryBase => {
                    state.screen = AppScreen::EditingDryBase;
                    state.set_input_buffer(state.dry_base.clone());
                }
                DashboardParam::DryAllowedLength => {
                    state.screen = AppScreen::EditingDryAllowedLength;
                    state.set_input_buffer(state.dry_allowed_length.clone());
                }
                DashboardParam::DryPenaltyLastN => {
                    state.screen = AppScreen::EditingDryPenaltyLastN;
                    state.set_input_buffer(state.dry_penalty_last_n.clone());
                }
                DashboardParam::DrySequenceBreaker => {
                    state.screen = AppScreen::EditingDrySequenceBreaker;
                    state.set_input_buffer(state.dry_sequence_breaker.clone());
                }
                DashboardParam::ReasoningFormat => {
                    state.reasoning_format_index_backup = state.reasoning_format_index;
                    state.screen = AppScreen::SelectingReasoningFormat;
                }
                DashboardParam::Reasoning => {
                    state.reasoning_index_backup = state.reasoning_index;
                    state.screen = AppScreen::SelectingReasoning;
                }
                DashboardParam::ReasoningBudget => {
                    state.screen = AppScreen::EditingReasoningBudget;
                    state.set_input_buffer(state.reasoning_budget.clone());
                }
                DashboardParam::ReasoningEffort => {
                    state.reasoning_effort_index_backup = state.reasoning_effort_index;
                    state.screen = AppScreen::SelectingReasoningEffort;
                }
                DashboardParam::ReasoningPreserve => {
                    state.reasoning_preserve_index_backup = state.reasoning_preserve_index;
                    state.screen = AppScreen::SelectingReasoningPreserve;
                }
                DashboardParam::DraftModel => {
                    state.draft_index_backup = state.draft_index;
                    state.screen = AppScreen::SelectingDraftModel;
                }
                DashboardParam::DraftNgl => {
                    state.screen = AppScreen::EditingDraftNgl;
                    state.set_input_buffer(state.draft_ngl.clone());
                }
                DashboardParam::SpecType => {
                    state.spec_type_backup = state.spec_type_index;
                    state.screen = AppScreen::SelectingSpecType;
                }
                DashboardParam::SpecDraftNMax => {
                    state.screen = AppScreen::EditingSpecDraftNMax;
                    state.set_input_buffer(state.spec_draft_n_max.clone());
                }
                DashboardParam::SpecDraftPMin => {
                    state.screen = AppScreen::EditingSpecDraftPMin;
                    state.set_input_buffer(state.spec_draft_p_min.clone());
                }
                DashboardParam::SpecDraftNUbatch => {
                    state.screen = AppScreen::EditingSpecDraftNUbatch;
                    state.set_input_buffer(state.spec_draft_n_ubatch.clone());
                }
                DashboardParam::SpecDraftSampling => {
                    state.spec_draft_sampling_backup = state.spec_draft_sampling_index;
                    state.screen = AppScreen::SelectingSpecDraftSampling;
                }
            }
        }
        _ => {}
    }

    should_quit
}

fn open_mmproj_device_selector(state: &mut AppState) {
    state.validation_error = None;
    state.mmproj_device_backup.clone_from(&state.mmproj_device);
    state.refresh_detected_devices(false);
    state.populate_dashboard_mmproj_device_selector();
    state.screen = AppScreen::SelectingMmprojDevice;
}

#[derive(Clone, Copy)]
enum ModelNavAction {
    Step(isize),
    Page(isize),
    Home,
    End,
}

fn snap_filtered_model_selection(state: &mut AppState) {
    if state.has_unsaved_changes() {
        return;
    }
    let filtered = state.filtered_model_indices();
    if let Some(&first_idx) = filtered.first()
        && !filtered.contains(&state.selected_model_index)
    {
        state.select_model(first_idx);
    }
}

fn navigate_models(state: &mut AppState, action: ModelNavAction) {
    if !state.grouped_models.is_empty() {
        let filtered = state.filtered_model_indices();
        if filtered.is_empty() {
            return;
        }
        let current_pos = filtered
            .iter()
            .position(|&i| i == state.selected_model_index)
            .unwrap_or(0);
        let len = filtered.len();
        let target_pos = match action {
            ModelNavAction::Step(-1) => {
                if current_pos == 0 {
                    len - 1
                } else {
                    current_pos - 1
                }
            }
            ModelNavAction::Step(_) => (current_pos + 1) % len,
            ModelNavAction::Page(delta) if delta < 0 => {
                current_pos.saturating_sub(delta.unsigned_abs())
            }
            ModelNavAction::Page(delta) => (current_pos + delta.unsigned_abs()).min(len - 1),
            ModelNavAction::Home => 0,
            ModelNavAction::End => len - 1,
        };
        let target_model_idx = filtered[target_pos];
        if target_model_idx == state.selected_model_index {
            return;
        }
        let target_model = &state.grouped_models[target_model_idx];
        let var_idx = target_model
            .selected_variant_index
            .min(target_model.variants.len().saturating_sub(1));
        let target_preset_idx = target_model
            .variants
            .get(var_idx)
            .and_then(|v| v.preset_index);
        if state.has_unsaved_changes() {
            state.pending_discard_action = Some(target_preset_idx.map_or(
                PendingDiscardAction::SwitchModel(target_model_idx),
                PendingDiscardAction::SwitchPreset,
            ));
            state.screen = AppScreen::WarnDiscardChanges;
        } else {
            state.select_model(target_model_idx);
        }
    } else if !state.presets.is_empty() {
        let len = state.presets.len();
        let target_index = match action {
            ModelNavAction::Step(-1) => {
                if state.preset_index == 0 {
                    len - 1
                } else {
                    state.preset_index - 1
                }
            }
            ModelNavAction::Step(_) => (state.preset_index + 1) % len,
            ModelNavAction::Page(delta) if delta < 0 => {
                state.preset_index.saturating_sub(delta.unsigned_abs())
            }
            ModelNavAction::Page(delta) => (state.preset_index + delta.unsigned_abs()).min(len - 1),
            ModelNavAction::Home => 0,
            ModelNavAction::End => len - 1,
        };
        if target_index == state.preset_index {
            return;
        }
        if state.has_unsaved_changes() {
            state.pending_discard_action = Some(PendingDiscardAction::SwitchPreset(target_index));
            state.screen = AppScreen::WarnDiscardChanges;
        } else {
            state.preset_index = target_index;
            state.load_current_preset_settings(None);
        }
    }
}
