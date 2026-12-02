use super::{centered_rect_with_height, render_option_selector_popup};
use crate::tui::app::{AppScreen, AppState, PendingDiscardAction};
use crate::tui::theme::Theme;
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph},
};

/// Builds a cursor-aware horizontally scrolled input line for text edit modals.
#[must_use]
pub fn build_text_input_line(
    input: &str,
    cursor_char_idx: usize,
    max_width: usize,
    theme: &Theme,
) -> Line<'static> {
    let chars: Vec<char> = input.chars().collect();
    let len = chars.len();
    let cursor = cursor_char_idx.min(len);
    let view_w = max_width.max(10);

    let start = if len < view_w {
        0
    } else if cursor >= view_w {
        (cursor + 1).saturating_sub(view_w)
    } else {
        0
    };
    let end = (start + view_w).min(len);

    let before: String = chars[start..cursor].iter().collect();
    if cursor < len {
        let cur_ch: String = std::iter::once(chars[cursor]).collect();
        let after_end = (cursor + 1).max(end);
        let after: String = chars[(cursor + 1)..after_end.min(len)].iter().collect();
        Line::from(vec![
            Span::styled(before, Style::default().fg(theme.fg)),
            Span::styled(
                cur_ch,
                Style::default()
                    .fg(theme.selection_fg)
                    .bg(theme.selection)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(after, Style::default().fg(theme.fg)),
        ])
    } else {
        Line::from(vec![
            Span::styled(before, Style::default().fg(theme.fg)),
            Span::styled(
                "_",
                Style::default()
                    .fg(theme.selection)
                    .add_modifier(Modifier::RAPID_BLINK),
            ),
        ])
    }
}

/// Returns a validation error prefix respecting `theme.show_emojis`.
#[must_use]
pub const fn validation_error_prefix(theme: &Theme) -> &'static str {
    if theme.show_emojis { "⚠ " } else { "[!] " }
}

/// Renders the dashboard text/numeric input modal when an editing screen is active.
#[allow(clippy::too_many_lines)]
pub fn render_dashboard_text_input_modal(f: &mut Frame<'_>, state: &AppState, area: Rect) {
    let theme = &state.theme;
    let (title, prompt) = match state.screen {
        AppScreen::EditingCustomName => (
            " Custom Name [Enter to apply, Esc to cancel] ",
            "Enter custom preset display name (leave blank to clear):",
        ),
        AppScreen::EditingCtx => (
            " Edit Context Size ",
            "Enter new context size (e.g. 131072, 8k, 32k):",
        ),
        AppScreen::EditingNgl => {
            let prompt = if state.total_layers.is_some() {
                "Enter N-GPU-layers (e.g. auto, 0, 32, --4):"
            } else {
                "Enter N-GPU-layers (e.g. auto, 0, 32):"
            };
            (" Edit GPU Layers ", prompt)
        }
        AppScreen::EditingDraftNgl => (
            " Edit Draft GPU Layers ",
            "Enter draft N-GPU-layers (e.g. auto, 0, 8):",
        ),
        AppScreen::EditingMmprojDevice => (
            " Edit MMProj Device ",
            "Enter MMProj device ID (e.g. CUDA0, CUDA1, none, or leave blank to inherit):",
        ),
        AppScreen::EditingNCpuMoe => (
            " Edit N-CPU-MoE Layers ",
            "Enter number of MoE layers to keep on CPU (e.g. 0, 12, leave blank to clear):",
        ),
        AppScreen::EditingMoeCacheMib => (
            " Edit MoE Cache (MiB) ",
            "Enter GPU expert cache capacity in MiB (e.g. 2048, leave blank to clear):",
        ),
        AppScreen::EditingTemp => (
            " Edit Temperature ",
            "Enter new inference temperature (e.g. 0.8):",
        ),
        AppScreen::EditingTopP => (" Edit Top P ", "Enter new Top P threshold (e.g. 0.95):"),
        AppScreen::EditingTopK => (" Edit Top K ", "Enter new Top K count (e.g. 40):"),
        AppScreen::EditingTotalLayers => (
            " Edit Total Model Layers ",
            "Enter total model layers (e.g. 33):",
        ),
        AppScreen::EditingVariants => (
            " Edit Model Variants ",
            "Enter variants (e.g. base, draft, vision, draft-vision, or all):",
        ),
        AppScreen::EditingConfigFileName => (
            " Edit Target Config File ",
            "Enter config TOML filename (e.g. model.toml):",
        ),
        AppScreen::EditingMinP => (" Edit Min P ", "Enter new Min P threshold (e.g. 0.05):"),
        AppScreen::EditingRepeatPenalty => (
            " Edit Repeat Penalty ",
            "Enter new repeat penalty (e.g. 1.1):",
        ),
        AppScreen::EditingRepeatLastN => (
            " Edit Repeat Last N ",
            "Enter new repeat last N count (e.g. 64):",
        ),
        AppScreen::EditingReasoningBudget => (
            " Edit Reasoning Budget ",
            "Enter token budget for thinking (e.g. -1, 1024):",
        ),
        AppScreen::EditingDryMultiplier => (
            " Edit DRY Multiplier ",
            "Enter DRY multiplier (default: 0.00, 0.0 = disabled):",
        ),
        AppScreen::EditingDryBase => (
            " Edit DRY Base ",
            "Enter DRY sampling base value (default: 1.75):",
        ),
        AppScreen::EditingDryAllowedLength => (
            " Edit DRY Allowed Length ",
            "Enter DRY allowed sequence length (default: 2):",
        ),
        AppScreen::EditingDryPenaltyLastN => (
            " Edit DRY Penalty Last N ",
            "Enter DRY penalty last N tokens (default: -1, -1 = context size):",
        ),
        AppScreen::EditingDrySequenceBreaker => (
            " Edit DRY Sequence Breakers ",
            "Enter DRY sequence breakers (JSON/String, e.g. none):",
        ),
        AppScreen::EditingSpecDraftNMax => (
            " Edit Spec Draft N Max ",
            "Enter max speculative draft token predictions per slot (e.g. 4):",
        ),
        AppScreen::EditingSpecDraftPMin => (
            " Edit Spec Draft P Min ",
            "Enter minimum probability threshold for speculative tokens (e.g. 0.85):",
        ),
        AppScreen::EditingSpecDraftNUbatch => (
            " Edit Spec Draft N Ubatch ",
            "Enter micro-batch size for draft prefill (e.g. 16, leave blank to clear):",
        ),
        _ => ("", ""),
    };

    #[allow(clippy::cast_possible_truncation)]
    let desired_height = if state.screen == AppScreen::EditingConfigFileName {
        let err_rows: u16 = if state.validation_error.is_some() {
            2
        } else {
            0
        };
        let list_rows = if state.similar_config_files.is_empty() {
            0
        } else {
            (state.similar_config_files.len() as u16).min(8) + 5
        };
        (5 + err_rows + list_rows).min(area.height.saturating_sub(2).max(7).min(area.height))
    } else if state.validation_error.is_some() {
        9.min(area.height)
    } else {
        7.min(area.height)
    };
    let popup_area = centered_rect_with_height(60, desired_height, area);
    f.render_widget(Clear, popup_area);

    let popup_block = Block::default()
        .borders(Borders::ALL)
        .border_type(theme.border_type)
        .title(title)
        .style(Style::default().bg(theme.bg).fg(theme.fg))
        .border_style(Style::default().fg(theme.selection));

    let inner_w = popup_area.width.saturating_sub(4) as usize;
    let mut popup_text = vec![
        Line::from(prompt),
        Line::from(""),
        build_text_input_line(
            &state.input_buffer,
            state.effective_input_cursor(),
            inner_w,
            theme,
        ),
    ];

    if let Some(ref err) = state.validation_error {
        let prefix = validation_error_prefix(theme);
        popup_text.push(Line::from(""));
        popup_text.push(Line::from(Span::styled(
            format!("{prefix}{err}"),
            Style::default().fg(theme.error),
        )));
    }

    if state.screen == AppScreen::EditingConfigFileName && !state.similar_config_files.is_empty() {
        popup_text.push(Line::from(""));
        popup_text.push(Line::from(Span::styled(
            "Similar Config Files:",
            Style::default()
                .fg(theme.secondary)
                .add_modifier(Modifier::UNDERLINED),
        )));
        popup_text.push(Line::from(""));
        let max_visible = (popup_area.height.saturating_sub(2) as usize)
            .saturating_sub(popup_text.len() + 2)
            .max(1);
        let total_similar = state.similar_config_files.len();
        let selected_pos = state.similar_config_index.unwrap_or(0);
        let start = if total_similar <= max_visible {
            0
        } else {
            selected_pos
                .saturating_sub(max_visible / 2)
                .min(total_similar - max_visible)
        };
        let end = (start + max_visible).min(total_similar);
        for idx in start..end {
            if let Some(filename) = state.similar_config_files.get(idx) {
                let is_selected = state.similar_config_index == Some(idx);
                if is_selected {
                    popup_text.push(Line::from(Span::styled(
                        format!(" ➤ {filename} "),
                        Style::default()
                            .fg(theme.selection)
                            .add_modifier(Modifier::BOLD),
                    )));
                } else {
                    popup_text.push(Line::from(Span::styled(
                        format!("    {filename} "),
                        Style::default().fg(theme.fg),
                    )));
                }
            }
        }
        popup_text.push(Line::from(""));
        popup_text.push(Line::from(Span::styled(
            " (Use [Up/Down] to select a file) ",
            Style::default()
                .fg(theme.secondary)
                .add_modifier(Modifier::ITALIC),
        )));
    }

    let popup_para = Paragraph::new(popup_text)
        .block(popup_block)
        .alignment(Alignment::Center);
    f.render_widget(popup_para, popup_area);
}

/// Renders the dashboard dropdown option selector modal.
pub fn render_dashboard_selector_modal(f: &mut Frame<'_>, state: &AppState, area: Rect) {
    let theme = &state.theme;
    let map_omit_list = |list: &[String]| -> Vec<String> {
        list.iter()
            .map(|opt| {
                if opt.is_empty() {
                    "Omit (Default)".to_owned()
                } else {
                    opt.clone()
                }
            })
            .collect()
    };
    let map_path_list = |list: &[Option<std::path::PathBuf>]| -> Vec<String> {
        list.iter()
            .map(|opt| {
                opt.as_ref().map_or_else(
                    || "None (Disabled)".to_owned(),
                    |p| {
                        p.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned()
                    },
                )
            })
            .collect()
    };

    let (title, options_list, current_idx) = match state.screen {
        AppScreen::SelectingVariants => (
            " Select Model Variants ",
            state.option_selector_list.clone(),
            state.option_selector_index,
        ),
        AppScreen::SelectingCtx => (
            " Select Context Size ",
            state.option_selector_list.clone(),
            state.option_selector_index,
        ),
        AppScreen::SelectingMMProj => (
            " Select MMProj (Vision) ",
            map_path_list(&state.mmproj_list),
            state.mmproj_index,
        ),
        AppScreen::SelectingMmprojDevice => (
            " Select MMProj Device ",
            state.option_selector_list.clone(),
            state.option_selector_index,
        ),
        AppScreen::SelectingDraftModel => (
            " Select Draft Model ",
            map_path_list(&state.draft_list),
            state.draft_index,
        ),
        AppScreen::SelectingReasoning => (
            " Select Reasoning Mode ",
            map_omit_list(&state.reasoning_list),
            state.reasoning_index,
        ),
        AppScreen::SelectingReasoningFormat => (
            " Select Reasoning Format ",
            map_omit_list(&state.reasoning_format_list),
            state.reasoning_format_index,
        ),
        AppScreen::SelectingReasoningEffort => (
            " Select Reasoning Effort ",
            map_omit_list(&state.reasoning_effort_list),
            state.reasoning_effort_index,
        ),
        AppScreen::SelectingReasoningPreserve => (
            " Select Reasoning Preserve ",
            map_omit_list(&state.reasoning_preserve_list),
            state.reasoning_preserve_index,
        ),
        AppScreen::SelectingSpecDraftSampling => (
            " Select Spec Draft Sampling ",
            map_omit_list(&state.spec_draft_sampling_list),
            state.spec_draft_sampling_index,
        ),
        _ => (
            " Select Speculative Type ",
            map_omit_list(&state.spec_type_list),
            state.spec_type_index,
        ),
    };

    render_option_selector_popup(f, area, theme, title, &options_list, current_idx);
}

/// Renders the confirmation diff modal before saving configuration edits.
#[allow(clippy::too_many_lines)]
pub fn render_confirm_save_modal(f: &mut Frame<'_>, state: &mut AppState, area: Rect) {
    let theme = &state.theme;
    let changes = state.collect_unsaved_changes();
    #[allow(clippy::cast_possible_truncation)]
    let desired_height = (changes.len() as u16).saturating_add(10);
    let max_height = area.height.saturating_sub(2).max(10).min(area.height);
    let popup_height = desired_height.clamp(12.min(max_height), max_height);
    let popup_area = centered_rect_with_height(65, popup_height, area);
    f.render_widget(Clear, popup_area);

    let mut popup_block = Block::default()
        .borders(Borders::ALL)
        .border_type(theme.border_type)
        .title(" Confirm Save Configuration ")
        .style(Style::default().bg(theme.bg).fg(theme.fg))
        .border_style(Style::default().fg(theme.selection));

    let inner_area = popup_block.inner(popup_area);
    let modal_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header
            Constraint::Min(1),    // Scrollable changes list
            Constraint::Length(5), // Backup + action footer
        ])
        .split(inner_area);

    let visible_rows = modal_chunks[1].height as usize;
    let max_scroll = changes.len().saturating_sub(visible_rows);
    let scroll = state.confirm_save_scroll.min(max_scroll);
    state.confirm_save_scroll = scroll;

    if changes.len() > visible_rows && visible_rows > 0 {
        let end_display = (scroll + visible_rows).min(changes.len());
        popup_block = popup_block.title_bottom(Line::from(Span::styled(
            format!(
                " ↑/↓ Scroll ({}-{} of {}) ",
                scroll + 1,
                end_display,
                changes.len()
            ),
            Style::default().fg(theme.secondary),
        )));
    }
    f.render_widget(popup_block, popup_area);

    let header_lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            " The following configuration properties have changed:",
            Style::default().add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];
    f.render_widget(
        Paragraph::new(header_lines).alignment(Alignment::Left),
        modal_chunks[0],
    );

    let end_idx = (scroll + visible_rows).min(changes.len());
    let change_lines: Vec<Line<'_>> = changes
        .get(scroll..end_idx)
        .unwrap_or(&[])
        .iter()
        .map(|entry| {
            let display_old = if entry.old_val.is_empty() {
                "none"
            } else {
                &entry.old_val
            };
            let display_new = if entry.new_val.is_empty() {
                "none"
            } else {
                &entry.new_val
            };
            Line::from(vec![
                Span::styled(
                    format!("  • {}: ", entry.label),
                    Style::default().fg(theme.fg),
                ),
                Span::styled(display_old.to_owned(), Style::default().fg(theme.secondary)),
                Span::styled(
                    " -> ",
                    Style::default()
                        .fg(theme.selection)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    display_new.to_owned(),
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ),
            ])
        })
        .collect();
    f.render_widget(
        Paragraph::new(change_lines).alignment(Alignment::Left),
        modal_chunks[1],
    );

    let backup_check = if state.backup_config {
        if theme.show_emojis {
            " 🔘 [x] Backup previous config (.bak.<timestamp>) "
        } else {
            " [x] Backup previous config (.bak.<timestamp>) "
        }
    } else if theme.show_emojis {
        " ⚪ [ ] Backup previous config (.bak.<timestamp>) "
    } else {
        " [ ] Backup previous config (.bak.<timestamp>) "
    };
    let backup_style = if state.backup_config {
        Style::default()
            .fg(theme.success)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme.secondary)
    };
    let target_filename =
        crate::tui::app::preset_io::sanitize_config_filename(&state.config_file_name)
            .unwrap_or_else(|_| state.config_file_name.clone());
    let footer_lines = vec![
        Line::from(""),
        Line::from(Span::styled(backup_check, backup_style)),
        Line::from(Span::styled(
            "   (Press [Space] to toggle backup option)",
            Style::default()
                .fg(theme.secondary)
                .add_modifier(Modifier::ITALIC),
        )),
        Line::from(""),
        Line::from(vec![
            Span::styled("   Press ", Style::default().fg(theme.fg)),
            Span::styled(
                "[Enter]",
                Style::default()
                    .fg(theme.success)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" to save to ", Style::default().fg(theme.fg)),
            Span::styled(
                target_filename,
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" or ", Style::default().fg(theme.fg)),
            Span::styled(
                "[Esc]",
                Style::default()
                    .fg(theme.error)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" to cancel.", Style::default().fg(theme.fg)),
        ]),
    ];
    f.render_widget(
        Paragraph::new(footer_lines).alignment(Alignment::Left),
        modal_chunks[2],
    );
}

/// Renders the context-aware discard changes warning modal.
pub fn render_warn_discard_modal(f: &mut Frame<'_>, state: &AppState, area: Rect) {
    let theme = &state.theme;
    let popup_area = centered_rect_with_height(65, 11, area);
    f.render_widget(Clear, popup_area);

    let title = if theme.show_emojis {
        " ⚠️  Unsaved Parameter Changes "
    } else {
        " Unsaved Parameter Changes "
    };

    let popup_block = Block::default()
        .borders(Borders::ALL)
        .border_type(theme.border_type)
        .title(title)
        .style(Style::default().bg(theme.bg).fg(theme.fg))
        .border_style(Style::default().fg(theme.error));

    let (body_msg, confirm_msg) = match state.pending_discard_action {
        Some(PendingDiscardAction::QuitApp) => (
            " Exiting LlamaHerd will discard all temporary parameter values.",
            " to discard changes and quit.",
        ),
        Some(PendingDiscardAction::OpenModelsDirPicker) => (
            " Changing the models directory will discard all temporary values.",
            " to discard changes and change directory.",
        ),
        Some(PendingDiscardAction::ToggleShowHidden) => (
            " Toggling hidden models will discard all temporary parameter values.",
            " to discard changes and refresh models.",
        ),
        Some(PendingDiscardAction::SwitchPreset(_) | PendingDiscardAction::SwitchModel(_))
        | None => (
            " Moving to another model/preset will discard all temporary values.",
            " to discard changes and switch model.",
        ),
    };

    let text_lines = vec![
        Line::from(""),
        Line::from(Span::styled(
            " You have unsaved configuration changes.",
            Style::default().fg(theme.fg).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(body_msg, Style::default().fg(theme.secondary))),
        Line::from(""),
        Line::from(vec![
            Span::styled("   Press ", Style::default().fg(theme.fg)),
            Span::styled(
                "[Enter] / [y]",
                Style::default()
                    .fg(theme.success)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(confirm_msg, Style::default().fg(theme.fg)),
        ]),
        Line::from(vec![
            Span::styled("   Press ", Style::default().fg(theme.fg)),
            Span::styled(
                "[Esc] / [n]",
                Style::default()
                    .fg(theme.error)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                " to return to editing parameters.",
                Style::default().fg(theme.fg),
            ),
        ]),
        Line::from(""),
    ];

    let popup_para = Paragraph::new(text_lines)
        .block(popup_block)
        .alignment(Alignment::Left);
    f.render_widget(popup_para, popup_area);
}
