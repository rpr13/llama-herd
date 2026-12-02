use super::modals;
pub use super::truncate_middle;
use crate::tui::app::{AppScreen, AppState, DashboardFocus, DashboardParam};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, List, ListItem, Paragraph, Row, Table},
};

/// Renders the dashboard view including the models panel, parameters table, and edit modals.
#[allow(clippy::too_many_lines)]
pub fn render_dashboard(f: &mut Frame<'_>, state: &mut AppState, area: Rect) {
    let theme = &state.theme;
    let size = f.area();
    // Split Content Area into Left (Presets List) and Right (Preset Parameters Details)
    let content_layout = if size.width < 110 {
        #[allow(clippy::cast_possible_truncation)]
        let presets_height = (state.grouped_models.len() as u16 + 2).clamp(5, 8);
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(presets_height), Constraint::Min(5)])
            .split(area)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(35), Constraint::Percentage(65)])
            .split(area)
    };

    // LEFT Panel: Presets List
    let filtered_indices = state.filtered_model_indices();
    let list_val_width = content_layout[0].width.saturating_sub(6) as usize;
    let is_left_focused = state.dashboard_focus == DashboardFocus::Left;
    let items: Vec<ListItem<'_>> = if filtered_indices.is_empty() && !state.model_filter.is_empty()
    {
        vec![ListItem::new(Span::styled(
            "  No models match filter",
            Style::default().fg(theme.secondary),
        ))]
    } else {
        filtered_indices
            .iter()
            .map(|&idx| {
                let model = &state.grouped_models[idx];
                let is_selected = idx == state.selected_model_index;

                let mut badge_spans = Vec::with_capacity(model.variants.len() + 1);
                let mut badges_char_len = 0;
                for (v_idx, v) in model.variants.iter().enumerate() {
                    let badge_str = if v_idx == model.selected_variant_index {
                        if is_selected {
                            format!(" ▶[{}]◀", v.variant.badge_label())
                        } else {
                            format!(" [{}]", v.variant.badge_label())
                        }
                    } else {
                        format!(" [{}]", v.variant.badge_label())
                    };
                    badges_char_len += badge_str.chars().count();
                    let badge_style = if v_idx == model.selected_variant_index {
                        if is_selected {
                            Style::default()
                                .fg(theme.selection)
                                .add_modifier(Modifier::BOLD)
                        } else {
                            Style::default()
                                .fg(theme.secondary)
                                .add_modifier(Modifier::BOLD)
                        }
                    } else {
                        Style::default().fg(theme.secondary)
                    };
                    badge_spans.push(Span::styled(badge_str, badge_style));
                }

                if model.is_hidden {
                    let h_badge_str = " [H]";
                    badges_char_len += h_badge_str.chars().count();
                    let h_badge_style = if is_selected {
                        Style::default()
                            .fg(theme.selection)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(theme.secondary)
                    };
                    badge_spans.push(Span::styled(h_badge_str, h_badge_style));
                }

                let available_name_width = list_val_width.saturating_sub(badges_char_len);
                let display_name =
                    super::truncate_middle_cols(&model.base_name, available_name_width);

                let prefix_span = if is_selected {
                    if is_left_focused {
                        Span::styled(
                            format!(" ➤ {display_name}"),
                            Style::default()
                                .fg(theme.selection)
                                .add_modifier(Modifier::BOLD),
                        )
                    } else {
                        Span::styled(
                            format!(" • {display_name}"),
                            Style::default()
                                .fg(theme.secondary)
                                .add_modifier(Modifier::BOLD),
                        )
                    }
                } else if model.is_hidden {
                    Span::styled(
                        format!("   {display_name}"),
                        Style::default().fg(theme.secondary),
                    )
                } else {
                    Span::styled(format!("   {display_name}"), Style::default().fg(theme.fg))
                };

                let mut spans = Vec::with_capacity(badge_spans.len() + 2);
                spans.push(prefix_span);
                spans.extend(badge_spans);
                spans.push(Span::styled(" ", Style::default().fg(theme.fg)));

                ListItem::new(Line::from(spans))
            })
            .collect()
    };

    let presets_borders = if size.width < 110 {
        Borders::TOP | Borders::BOTTOM
    } else {
        Borders::TOP | Borders::RIGHT | Borders::BOTTOM
    };

    let presets_border_color = if state.dashboard_focus == DashboardFocus::Left {
        theme.primary
    } else {
        theme.secondary
    };

    let presets_title = if size.width < 110 {
        if is_left_focused {
            if state.show_hidden {
                " Models (H: Hide) "
            } else {
                " Models (H: Show) "
            }
        } else {
            " Models "
        }
    } else if is_left_focused {
        if state.show_hidden {
            " Models [Active] (H: Hide Hidden) "
        } else {
            " Models [Active] (H: Show Hidden) "
        }
    } else if state.show_hidden {
        " Models [All incl. Hidden] (Tab/Esc: Focus) "
    } else {
        " Models (Tab/Esc: Focus) "
    };

    let presets_block = Block::default()
        .borders(presets_borders)
        .title(presets_title)
        .border_type(theme.border_type)
        .style(Style::default().bg(theme.bg).fg(theme.fg))
        .border_style(Style::default().fg(presets_border_color));
    if filtered_indices.is_empty() {
        state.models_list_state.select(None);
    } else if let Some(pos) = filtered_indices
        .iter()
        .position(|&i| i == state.selected_model_index)
    {
        if state.models_list_state.selected() != Some(pos) {
            state.models_list_state.select(Some(pos));
        }
    } else {
        state.models_list_state.select(None);
    }
    if state.model_filter_active || !state.model_filter.is_empty() {
        let inner = presets_block.inner(content_layout[0]);
        f.render_widget(presets_block, content_layout[0]);
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(inner);
        let cursor_suffix = if state.model_filter_active { "_" } else { "" };
        let filter_line = Line::from(vec![
            Span::styled(
                " / ",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}{cursor_suffix}", state.model_filter),
                Style::default().fg(theme.fg),
            ),
        ]);
        f.render_widget(Paragraph::new(filter_line), chunks[0]);
        f.render_stateful_widget(List::new(items), chunks[1], &mut state.models_list_state);
    } else {
        let presets_list = List::new(items).block(presets_block);
        f.render_stateful_widget(
            presets_list,
            content_layout[0],
            &mut state.models_list_state,
        );
    }

    // RIGHT Panel: Parameters Details
    let config_changed = state.has_unsaved_changes();
    let is_right_focused = state.dashboard_focus == DashboardFocus::Right;

    let right_title = match (config_changed, is_right_focused) {
        (true, true) => {
            " Preset Details & Parameters (Unsaved: Ctrl+S) [Active: Enter to edit, Esc to back] "
                .to_owned()
        }
        (true, false) => {
            " Preset Details & Parameters (Unsaved: Ctrl+S) (Tab or Enter to edit) ".to_owned()
        }
        (false, true) => {
            " Preset Details & Parameters [Active: Enter to edit, Esc to back] ".to_owned()
        }
        (false, false) => " Preset Details & Parameters (Tab or Enter to edit) ".to_owned(),
    };

    let right_border_color = if is_right_focused {
        theme.primary
    } else {
        theme.secondary
    };

    let right_block = Block::default()
        .borders(Borders::TOP | Borders::BOTTOM)
        .title(right_title)
        .border_type(theme.border_type)
        .style(Style::default().bg(theme.bg).fg(theme.fg))
        .border_style(Style::default().fg(right_border_color));

    let active_model_path = state
        .grouped_models
        .get(state.selected_model_index)
        .map(|m| m.model_path.as_path())
        .or_else(|| {
            state
                .presets
                .get(state.preset_index)
                .map(|(_, p)| p.as_path())
        });
    let model_name = active_model_path
        .and_then(|p| p.file_name())
        .map_or_else(|| "None".to_owned(), |n| n.to_string_lossy().into_owned());

    let format_opt_path = |list: &[Option<std::path::PathBuf>], idx: usize| -> String {
        list.get(idx).and_then(Option::as_ref).map_or_else(
            || "None (Disabled)".to_owned(),
            |p| {
                p.file_name()
                    .map_or_else(|| "None".to_owned(), |n| n.to_string_lossy().into_owned())
            },
        )
    };
    let mmproj_val = format_opt_path(&state.mmproj_list, state.mmproj_index);
    let original_mmproj_val = format_opt_path(&state.mmproj_list, state.original_mmproj_index);
    let draft_val = format_opt_path(&state.draft_list, state.draft_index);
    let original_draft_val = format_opt_path(&state.draft_list, state.original_draft_index);

    let val_width = content_layout[1].width.saturating_sub(26) as usize;
    let ro_val_width = val_width.saturating_sub(13).max(8);
    let auto_preset_name = state.current_auto_preset_name();
    let display_preset_name = super::truncate_middle_cols(&auto_preset_name, ro_val_width);
    let display_model_name = super::truncate_middle_cols(&model_name, ro_val_width);

    let make_val_cell = |orig: &str, curr: &str, default_style: Style| -> Cell<'static> {
        let display_orig = if orig.is_empty() { "none" } else { orig };
        let display_curr = if curr.is_empty() { "none" } else { curr };
        if display_orig == display_curr {
            Cell::from(Span::styled(display_curr.to_owned(), default_style))
        } else {
            Cell::from(Line::from(vec![
                Span::styled(
                    display_orig.to_owned(),
                    Style::default().fg(theme.secondary),
                ),
                Span::styled(
                    " -> ",
                    Style::default()
                        .fg(theme.selection)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    display_curr.to_owned(),
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ),
            ]))
        }
    };

    let make_param_cells = |param_idx: usize, label: &str| -> (Cell<'static>, Cell<'static>) {
        let is_selected = state.dashboard_focus == DashboardFocus::Right
            && state.dashboard_param_index == param_idx;
        let is_last_selected = state.dashboard_focus != DashboardFocus::Right
            && state.dashboard_param_index == param_idx;

        let prompt_cell = if is_selected {
            Cell::from(Span::styled(
                " ➤ ".to_owned(),
                Style::default()
                    .fg(theme.selection)
                    .add_modifier(Modifier::BOLD),
            ))
        } else if is_last_selected {
            Cell::from(Span::styled(
                " • ".to_owned(),
                Style::default()
                    .fg(theme.secondary)
                    .add_modifier(Modifier::BOLD),
            ))
        } else {
            Cell::from(Span::styled(
                "   ".to_owned(),
                Style::default()
                    .fg(theme.primary)
                    .add_modifier(Modifier::BOLD),
            ))
        };

        let label_cell = if is_selected {
            Cell::from(Span::styled(
                label.to_owned(),
                Style::default()
                    .fg(theme.selection)
                    .add_modifier(Modifier::BOLD),
            ))
        } else if is_last_selected {
            Cell::from(Span::styled(
                label.to_owned(),
                Style::default()
                    .fg(theme.secondary)
                    .add_modifier(Modifier::BOLD),
            ))
        } else {
            Cell::from(Span::styled(
                label.to_owned(),
                Style::default().fg(theme.secondary),
            ))
        };
        (prompt_cell, label_cell)
    };

    let (custom_name_prompt, custom_name_label) =
        make_param_cells(DashboardParam::CustomName.to_index(), "Custom Name");
    let (f_prompt, f_label) = make_param_cells(
        DashboardParam::TargetConfigFile.to_index(),
        "Target Config File",
    );
    let (l_prompt, l_label) =
        make_param_cells(DashboardParam::TotalLayers.to_index(), "Total Layers");
    let (variants_prompt, variants_label) =
        make_param_cells(DashboardParam::Variants.to_index(), "Variants");
    let (hidden_prompt, hidden_label) =
        make_param_cells(DashboardParam::Hidden.to_index(), "Hidden");
    let (c_prompt, c_label) = make_param_cells(DashboardParam::CtxSize.to_index(), "Context Size");
    let (n_prompt, n_label) = make_param_cells(DashboardParam::Ngl.to_index(), "N-GPU-Layers");
    let (v_prompt, v_label) =
        make_param_cells(DashboardParam::Mmproj.to_index(), "MMProj (Vision)");
    let (mmproj_dev_prompt, mmproj_dev_label) =
        make_param_cells(DashboardParam::MmprojDevice.to_index(), "MMProj Device");
    let (ncmoe_prompt, ncmoe_label) =
        make_param_cells(DashboardParam::NCpuMoe.to_index(), "N-CPU-MoE Layers");
    let (moe_cache_prompt, moe_cache_label) =
        make_param_cells(DashboardParam::MoeCacheMib.to_index(), "MoE Cache (MiB)");
    let (t_prompt, t_label) = make_param_cells(DashboardParam::Temp.to_index(), "Temperature");
    let (p_prompt, p_label) = make_param_cells(DashboardParam::TopP.to_index(), "Top P");
    let (k_prompt, k_label) = make_param_cells(DashboardParam::TopK.to_index(), "Top K");
    let (m_prompt, m_label) = make_param_cells(DashboardParam::MinP.to_index(), "Min P");
    let (e_prompt, e_label) =
        make_param_cells(DashboardParam::RepeatPenalty.to_index(), "Repeat Penalty");
    let (a_prompt, a_label) =
        make_param_cells(DashboardParam::RepeatLastN.to_index(), "Repeat Last N");
    let (dry_mult_prompt, dry_mult_label) =
        make_param_cells(DashboardParam::DryMultiplier.to_index(), "DRY Multiplier");
    let (dry_base_prompt, dry_base_label) =
        make_param_cells(DashboardParam::DryBase.to_index(), "DRY Base");
    let (dry_allowed_len_prompt, dry_allowed_len_label) = make_param_cells(
        DashboardParam::DryAllowedLength.to_index(),
        "DRY Allowed Length",
    );
    let (dry_penalty_prompt, dry_penalty_label) = make_param_cells(
        DashboardParam::DryPenaltyLastN.to_index(),
        "DRY Penalty Last N",
    );
    let (dry_seq_prompt, dry_seq_label) = make_param_cells(
        DashboardParam::DrySequenceBreaker.to_index(),
        "DRY Seq Breaker",
    );
    let (o_prompt, o_label) = make_param_cells(
        DashboardParam::ReasoningFormat.to_index(),
        "Reasoning Format",
    );
    let (u_prompt, u_label) =
        make_param_cells(DashboardParam::Reasoning.to_index(), "Reasoning Mode");
    let (b_prompt, b_label) = make_param_cells(
        DashboardParam::ReasoningBudget.to_index(),
        "Reasoning Budget",
    );
    let (effort_prompt, effort_label) = make_param_cells(
        DashboardParam::ReasoningEffort.to_index(),
        "Reasoning Effort",
    );
    let (preserve_prompt, preserve_label) = make_param_cells(
        DashboardParam::ReasoningPreserve.to_index(),
        "Reasoning Preserve",
    );
    let (d_prompt, d_label) =
        make_param_cells(DashboardParam::DraftModel.to_index(), "Draft Model");
    let (g_prompt, g_label) =
        make_param_cells(DashboardParam::DraftNgl.to_index(), "Draft GPU Layers");
    let (y_prompt, y_label) =
        make_param_cells(DashboardParam::SpecType.to_index(), "Speculative Type");
    let (draft_max_tokens_prompt, draft_max_tokens_label) =
        make_param_cells(DashboardParam::SpecDraftNMax.to_index(), "Spec Draft N Max");
    let (draft_min_prob_prompt, draft_min_prob_label) =
        make_param_cells(DashboardParam::SpecDraftPMin.to_index(), "Spec Draft P Min");
    let (draft_ubatch_prompt, draft_ubatch_label) = make_param_cells(
        DashboardParam::SpecDraftNUbatch.to_index(),
        "Spec Draft N Ubatch",
    );
    let (draft_sampling_prompt, draft_sampling_label) = make_param_cells(
        DashboardParam::SpecDraftSampling.to_index(),
        "Spec Draft Sampling",
    );

    let custom_val = state.current_custom_name();
    let original_custom_val = state
        .original_custom_names
        .get(state.current_variant_key())
        .map_or("", |s| s.as_str());

    let orig_ctx_display = crate::config::format_ctx_display(&state.original_ctx_str);
    let curr_ctx_display = crate::config::format_ctx_display(&state.ctx_str);

    let global_mmproj_dev = state.effective_global_mmproj_device();
    let format_mmproj_device = |val: &str| -> String {
        let trimmed = val.trim();
        if trimmed.is_empty() {
            format!("Inherit ({global_mmproj_dev})")
        } else {
            trimmed.to_owned()
        }
    };
    let orig_mmproj_dev = format_mmproj_device(&state.original_mmproj_device);
    let curr_mmproj_dev = format_mmproj_device(&state.mmproj_device);

    let make_readonly_row = |label: &str, value: String, value_style: Style| -> Row<'static> {
        let gutter = if theme.show_emojis {
            " 🔒 "
        } else {
            " [ro] "
        };
        let ro_dim_italic = Style::default()
            .fg(theme.secondary)
            .add_modifier(Modifier::DIM | Modifier::ITALIC);
        Row::new(vec![
            Cell::from(Span::styled(
                gutter,
                Style::default()
                    .fg(theme.secondary)
                    .add_modifier(Modifier::DIM),
            )),
            Cell::from(Span::styled(label.to_owned(), ro_dim_italic)),
            Cell::from(Line::from(vec![
                Span::styled(value, value_style.add_modifier(Modifier::ITALIC)),
                Span::styled("  (read-only)", ro_dim_italic),
            ])),
        ])
    };

    let rows = vec![
        // GROUP HEADER: llama herd
        Row::new(vec![
            Cell::from(""),
            Cell::from(Span::styled(
                "── llama herd ──",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            )),
            Cell::from(""),
        ]),
        make_readonly_row(
            "Preset Name",
            display_preset_name,
            Style::default().fg(theme.fg).add_modifier(Modifier::DIM),
        ),
        Row::new(vec![
            custom_name_prompt,
            custom_name_label,
            make_val_cell(
                original_custom_val,
                custom_val,
                Style::default().fg(theme.success),
            ),
        ]),
        make_readonly_row(
            "Model File",
            display_model_name,
            Style::default().fg(theme.secondary),
        ),
        Row::new(vec![
            f_prompt,
            f_label,
            make_val_cell(
                &state.original_config_file_name,
                &state.config_file_name,
                Style::default().fg(theme.primary),
            ),
        ]),
        Row::new(vec![
            l_prompt,
            l_label,
            make_val_cell(
                &state
                    .original_total_layers
                    .map_or_default(|l| l.to_string()),
                &state.total_layers.map_or_default(|l| l.to_string()),
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            variants_prompt,
            variants_label,
            make_val_cell(
                &state.original_variants,
                &state.variants,
                Style::default().fg(theme.primary),
            ),
        ]),
        Row::new(vec![
            hidden_prompt,
            hidden_label,
            make_val_cell(
                if state.original_hidden {
                    "true"
                } else {
                    "false"
                },
                if state.hidden { "true" } else { "false" },
                Style::default().fg(theme.primary),
            ),
        ]),
        // GROUP HEADER: Common params
        Row::new(vec![
            Cell::from(""),
            Cell::from(Span::styled(
                "── Common params ──",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            )),
            Cell::from(""),
        ]),
        Row::new(vec![
            c_prompt,
            c_label,
            make_val_cell(
                &orig_ctx_display,
                &curr_ctx_display,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            n_prompt,
            n_label,
            make_val_cell(
                &state.original_ngl,
                &state.ngl,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            v_prompt,
            v_label,
            make_val_cell(
                &original_mmproj_val,
                &mmproj_val,
                Style::default().fg(theme.accent),
            ),
        ]),
        Row::new(vec![
            mmproj_dev_prompt,
            mmproj_dev_label,
            make_val_cell(
                &orig_mmproj_dev,
                &curr_mmproj_dev,
                Style::default().fg(theme.accent),
            ),
        ]),
        Row::new(vec![
            ncmoe_prompt,
            ncmoe_label,
            make_val_cell(
                &state.original_n_cpu_moe,
                &state.n_cpu_moe,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            moe_cache_prompt,
            moe_cache_label,
            make_val_cell(
                &state.original_moe_cache_mib,
                &state.moe_cache_mib,
                Style::default().fg(theme.success),
            ),
        ]),
        // GROUP HEADER: Sampling params
        Row::new(vec![
            Cell::from(""),
            Cell::from(Span::styled(
                "── Sampling params ──",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            )),
            Cell::from(""),
        ]),
        Row::new(vec![
            t_prompt,
            t_label,
            make_val_cell(
                &state.original_temp,
                &state.temp,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            p_prompt,
            p_label,
            make_val_cell(
                &state.original_top_p,
                &state.top_p,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            k_prompt,
            k_label,
            make_val_cell(
                &state.original_top_k,
                &state.top_k,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            m_prompt,
            m_label,
            make_val_cell(
                &state.original_min_p,
                &state.min_p,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            e_prompt,
            e_label,
            make_val_cell(
                &state.original_repeat_penalty,
                &state.repeat_penalty,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            a_prompt,
            a_label,
            make_val_cell(
                &state.original_repeat_last_n,
                &state.repeat_last_n,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            dry_mult_prompt,
            dry_mult_label,
            make_val_cell(
                &state.original_dry_multiplier,
                &state.dry_multiplier,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            dry_base_prompt,
            dry_base_label,
            make_val_cell(
                &state.original_dry_base,
                &state.dry_base,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            dry_allowed_len_prompt,
            dry_allowed_len_label,
            make_val_cell(
                &state.original_dry_allowed_length,
                &state.dry_allowed_length,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            dry_penalty_prompt,
            dry_penalty_label,
            make_val_cell(
                &state.original_dry_penalty_last_n,
                &state.dry_penalty_last_n,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            dry_seq_prompt,
            dry_seq_label,
            make_val_cell(
                &state.original_dry_sequence_breaker,
                &state.dry_sequence_breaker,
                Style::default().fg(theme.success),
            ),
        ]),
        // GROUP HEADER: Server-specific params
        Row::new(vec![
            Cell::from(""),
            Cell::from(Span::styled(
                "── Server-specific params ──",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            )),
            Cell::from(""),
        ]),
        Row::new(vec![
            o_prompt,
            o_label,
            make_val_cell(
                if state.original_reasoning_format.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.original_reasoning_format
                },
                if state.reasoning_format.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.reasoning_format
                },
                Style::default().fg(theme.accent),
            ),
        ]),
        Row::new(vec![
            u_prompt,
            u_label,
            make_val_cell(
                if state.original_reasoning.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.original_reasoning
                },
                if state.reasoning.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.reasoning
                },
                Style::default().fg(theme.accent),
            ),
        ]),
        Row::new(vec![
            b_prompt,
            b_label,
            make_val_cell(
                &state.original_reasoning_budget,
                &state.reasoning_budget,
                Style::default().fg(theme.success),
            ),
        ]),
        Row::new(vec![
            effort_prompt,
            effort_label,
            make_val_cell(
                if state.original_reasoning_effort.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.original_reasoning_effort
                },
                if state.reasoning_effort.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.reasoning_effort
                },
                Style::default().fg(theme.accent),
            ),
        ]),
        Row::new(vec![
            preserve_prompt,
            preserve_label,
            make_val_cell(
                if state.original_reasoning_preserve.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.original_reasoning_preserve
                },
                if state.reasoning_preserve.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.reasoning_preserve
                },
                Style::default().fg(theme.accent),
            ),
        ]),
        // LINE BREAK (blank row)
        Row::new(vec![Cell::from(""), Cell::from(""), Cell::from("")]),
        // GROUP HEADER: Draft params
        Row::new(vec![
            Cell::from(""),
            Cell::from(Span::styled(
                "── Draft params ──",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            )),
            Cell::from(""),
        ]),
        Row::new(vec![
            d_prompt,
            d_label,
            make_val_cell(
                &original_draft_val,
                &draft_val,
                Style::default().fg(theme.accent),
            ),
        ]),
        Row::new(vec![
            g_prompt,
            g_label,
            make_val_cell(
                &state.original_draft_ngl,
                &state.draft_ngl,
                Style::default().fg(theme.accent),
            ),
        ]),
        make_readonly_row(
            "Draft Total Layers",
            state
                .draft_total_layers
                .map_or_else(|| "Unknown / None".to_owned(), |t| t.to_string()),
            Style::default().fg(theme.secondary),
        ),
        Row::new(vec![
            y_prompt,
            y_label,
            make_val_cell(
                if state.original_spec_type.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.original_spec_type
                },
                if state.spec_type.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.spec_type
                },
                Style::default().fg(theme.accent),
            ),
        ]),
        Row::new(vec![
            draft_max_tokens_prompt,
            draft_max_tokens_label,
            make_val_cell(
                &state.original_spec_draft_n_max,
                &state.spec_draft_n_max,
                Style::default().fg(theme.accent),
            ),
        ]),
        Row::new(vec![
            draft_min_prob_prompt,
            draft_min_prob_label,
            make_val_cell(
                &state.original_spec_draft_p_min,
                &state.spec_draft_p_min,
                Style::default().fg(theme.accent),
            ),
        ]),
        Row::new(vec![
            draft_ubatch_prompt,
            draft_ubatch_label,
            make_val_cell(
                &state.original_spec_draft_n_ubatch,
                &state.spec_draft_n_ubatch,
                Style::default().fg(theme.accent),
            ),
        ]),
        Row::new(vec![
            draft_sampling_prompt,
            draft_sampling_label,
            make_val_cell(
                if state.original_spec_draft_sampling.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.original_spec_draft_sampling
                },
                if state.spec_draft_sampling.is_empty() {
                    "Omit (Default)"
                } else {
                    &state.spec_draft_sampling
                },
                Style::default().fg(theme.accent),
            ),
        ]),
    ];

    let table = Table::new(
        rows,
        [
            Constraint::Length(7),
            Constraint::Length(24),
            Constraint::Min(20),
        ],
    )
    .block(right_block);
    let selected_row_idx = DashboardParam::from_index(state.dashboard_param_index)
        .map_or(0, DashboardParam::to_table_row_index);
    if state.dashboard_focus == DashboardFocus::Right {
        state
            .dashboard_params_table_state
            .select(Some(selected_row_idx));
    }
    f.render_stateful_widget(
        table,
        content_layout[1],
        &mut state.dashboard_params_table_state,
    );

    if state.screen.is_editing() && state.screen != AppScreen::EditingGlobalSetting {
        modals::render_dashboard_text_input_modal(f, state, area);
    }

    if state.screen.is_selecting() && state.screen != AppScreen::SelectingGlobalSettingOption {
        modals::render_dashboard_selector_modal(f, state, area);
    }

    if state.screen == AppScreen::ConfirmSaveConfig {
        modals::render_confirm_save_modal(f, state, area);
    }
}
