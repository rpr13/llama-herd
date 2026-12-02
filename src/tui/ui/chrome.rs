use super::render_mc_header;
use crate::tui::app::{AppScreen, AppState, DashboardFocus, PendingDiscardAction, RouterSyncState};
use ratatui::{
    Frame,
    layout::{Alignment, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};

/// Renders the top navigation header bar.
pub fn render_header(f: &mut Frame<'_>, state: &AppState, area: Rect) {
    render_mc_header(f, state, area);
}

/// Renders the warning/notice bar above the footer when an error or sync notice is active.
pub fn render_warning_bar(f: &mut Frame<'_>, state: &AppState, area: Rect) {
    let theme = &state.theme;
    let show_dir_warning = state.models_dir_invalid;
    let show_dirty_warning = state.models_dir_changed_dirty;

    let (warning_text, warning_fg): (std::borrow::Cow<'_, str>, ratatui::style::Color) =
        if let Some(ref err) = state.startup_error {
            let prefix = if theme.show_emojis {
                "⚠️  ERROR: "
            } else {
                "ERROR: "
            };
            (
                std::borrow::Cow::Owned(format!("{prefix}{err}")),
                theme.error,
            )
        } else if show_dir_warning {
            let msg = if theme.show_emojis {
                "⚠️  WARNING: Models directory is invalid or inaccessible!"
            } else {
                "WARNING: Models directory is invalid or inaccessible!"
            };
            (std::borrow::Cow::Borrowed(msg), theme.error)
        } else if show_dirty_warning {
            let msg = if theme.show_emojis {
                "⚠️  NOTICE: Models folder changed (unsaved edits override automatic reload)"
            } else {
                "NOTICE: Models folder changed (unsaved edits override automatic reload)"
            };
            (std::borrow::Cow::Borrowed(msg), theme.error)
        } else {
            let msg = if theme.show_emojis {
                "⚡ NOTICE: Presets updated while router is running — Press [F7] to reload router"
            } else {
                "NOTICE: Presets updated while router is running - Press [F7] to reload router"
            };
            (std::borrow::Cow::Borrowed(msg), theme.accent)
        };

    let warning_paragraph = Paragraph::new(Span::styled(
        warning_text,
        Style::default().fg(warning_fg).add_modifier(Modifier::BOLD),
    ))
    .alignment(Alignment::Center)
    .style(Style::default().bg(theme.header_bg));
    f.render_widget(warning_paragraph, area);
}

/// Renders the context-sensitive bottom hotkey footer bar.
#[allow(clippy::too_many_lines)]
pub fn render_footer(f: &mut Frame<'_>, state: &AppState, area: Rect, screen_width: u16) {
    let theme = &state.theme;
    let footer_text = match state.screen {
        AppScreen::Dashboard => {
            let config_changed = state.has_unsaved_changes();
            let mut second_line_spans = vec![];

            if config_changed {
                second_line_spans.push(Span::styled(
                    " [Ctrl+S]",
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ));
                second_line_spans.push(Span::styled(
                    " Save Config  ",
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ));
            }

            if state.router_sync_state == RouterSyncState::NeedsRestart {
                second_line_spans.push(Span::styled(
                    " [F7]",
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                ));
                second_line_spans.push(Span::styled(
                    " Reload Router  ",
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD),
                ));
            } else if state.active_server.is_some() {
                second_line_spans.push(Span::styled(
                    " [F7]",
                    Style::default()
                        .fg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ));
                second_line_spans.push(Span::styled(
                    " Restart Server  ",
                    Style::default().fg(theme.fg),
                ));
                second_line_spans.push(Span::styled(
                    " [F8]",
                    Style::default()
                        .fg(theme.error)
                        .add_modifier(Modifier::BOLD),
                ));
                second_line_spans.push(Span::styled(
                    " Stop Server  ",
                    Style::default().fg(theme.fg),
                ));
            }

            if state.dashboard_focus == DashboardFocus::Left {
                second_line_spans.push(Span::styled(
                    " [H]",
                    Style::default()
                        .fg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ));
                second_line_spans.push(Span::styled(" Hidden  ", Style::default().fg(theme.fg)));
                second_line_spans.push(Span::styled(
                    " [/]",
                    Style::default()
                        .fg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ));
                second_line_spans.push(Span::styled(" Filter  ", Style::default().fg(theme.fg)));
            }

            second_line_spans.push(Span::styled(
                " [q]",
                Style::default()
                    .fg(theme.error)
                    .add_modifier(Modifier::BOLD),
            ));
            second_line_spans.push(Span::styled(" Quit", Style::default().fg(theme.fg)));

            let launch_preset_label = if screen_width < 110 {
                " Launch  "
            } else {
                " Launch Preset  "
            };
            let launch_router_label = if screen_width < 110 {
                " Router  "
            } else {
                " Launch Router  "
            };

            let mut first_line_spans = Vec::new();
            if state.dashboard_focus == DashboardFocus::Left {
                first_line_spans.extend(vec![
                    Span::styled(
                        " [Tab/Enter]",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" Edit Params  ", Style::default().fg(theme.fg)),
                    Span::styled(
                        " [←/→]",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" Variant  ", Style::default().fg(theme.fg)),
                    Span::styled(
                        " [↑/↓]",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" Model  ", Style::default().fg(theme.fg)),
                    Span::styled(
                        " [F5]",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(launch_preset_label, Style::default().fg(theme.fg)),
                    Span::styled(
                        " [F6]",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(launch_router_label, Style::default().fg(theme.fg)),
                ]);
            } else {
                first_line_spans.extend(vec![
                    Span::styled(
                        " [Enter]",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" Edit Param  ", Style::default().fg(theme.fg)),
                    Span::styled(
                        " [↑/↓]",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" Select Param  ", Style::default().fg(theme.fg)),
                    Span::styled(
                        " [Ctrl+S]",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" Save  ", Style::default().fg(theme.fg)),
                    Span::styled(
                        " [Esc/Tab]",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(" Back to Models  ", Style::default().fg(theme.fg)),
                    Span::styled(
                        " [F5]",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(launch_preset_label, Style::default().fg(theme.fg)),
                ]);
            }

            vec![Line::from(first_line_spans), Line::from(second_line_spans)]
        }
        AppScreen::Settings => {
            vec![Line::from(vec![
                Span::styled(
                    " [Up/Down]",
                    Style::default()
                        .fg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Navigate  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [Enter]",
                    Style::default()
                        .fg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Edit  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [Space]",
                    Style::default()
                        .fg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Toggle  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [R]",
                    Style::default()
                        .fg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Rescan GPU  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [/]",
                    Style::default()
                        .fg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Filter  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [q]",
                    Style::default()
                        .fg(theme.error)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Quit", Style::default().fg(theme.fg)),
            ])]
        }
        s if s.is_picker() => {
            vec![Line::from(vec![
                Span::styled(
                    " [Up/Down]",
                    Style::default()
                        .fg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Navigate  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [Enter]",
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Select  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [Esc]",
                    Style::default()
                        .fg(theme.error)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Cancel  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [Backspace]",
                    Style::default().fg(theme.fg).add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Parent Dir ", Style::default().fg(theme.fg)),
            ])]
        }
        s if s.is_editing() || s.is_selecting() => {
            vec![Line::from(vec![
                Span::styled(
                    " [Enter]",
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Save Setting  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [Esc]",
                    Style::default()
                        .fg(theme.error)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Cancel and Go Back", Style::default().fg(theme.fg)),
            ])]
        }
        AppScreen::ConfirmSaveConfig => {
            vec![Line::from(vec![
                Span::styled(
                    " [Space]",
                    Style::default()
                        .fg(theme.primary)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Toggle Backup  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [Enter]",
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Save Config  ", Style::default().fg(theme.fg)),
                Span::styled(
                    " [Esc]",
                    Style::default()
                        .fg(theme.error)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(" Cancel and Go Back", Style::default().fg(theme.fg)),
            ])]
        }
        AppScreen::WarnDiscardChanges => {
            let confirm_label = match state.pending_discard_action {
                Some(PendingDiscardAction::QuitApp) => " Discard changes & quit  ",
                Some(PendingDiscardAction::OpenModelsDirPicker) => " Discard changes & pick dir  ",
                Some(PendingDiscardAction::ToggleShowHidden) => " Discard changes & refresh  ",
                Some(
                    PendingDiscardAction::SwitchPreset(_) | PendingDiscardAction::SwitchModel(_),
                )
                | None => " Discard changes & switch preset  ",
            };
            vec![Line::from(vec![
                Span::styled(
                    " [y] / [Enter]",
                    Style::default()
                        .fg(theme.success)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(confirm_label, Style::default().fg(theme.fg)),
                Span::styled(
                    " [n] / [Esc]",
                    Style::default()
                        .fg(theme.error)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(
                    " Keep current preset & edit parameters",
                    Style::default().fg(theme.fg),
                ),
            ])]
        }
        AppScreen::Logs => {
            if screen_width < 110 {
                vec![
                    Line::from(vec![
                        Span::styled(
                            " [A/Space]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Auto-scroll  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [P]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Pause  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [W]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Wrap  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [C]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Copy  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [Y]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Copy Cmd  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [F4]",
                            Style::default()
                                .fg(theme.error)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Cancel", Style::default().fg(theme.fg)),
                    ]),
                    Line::from(vec![
                        Span::styled(
                            " [Up/Dn/PgUp/PgDn]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Scroll V  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [Left/Right]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Scroll H  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [R]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Restart  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [s]",
                            Style::default()
                                .fg(theme.error)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Stop  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [q]",
                            Style::default()
                                .fg(theme.error)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Quit", Style::default().fg(theme.fg)),
                    ]),
                ]
            } else {
                vec![
                    Line::from(vec![
                        Span::styled(
                            " [A/Space]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Auto-scroll  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [P]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Pause Logs  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [W]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Toggle Wrap  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [C]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Copy Logs  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [Y]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Copy Command  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [F4]",
                            Style::default()
                                .fg(theme.error)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Cancel", Style::default().fg(theme.fg)),
                    ]),
                    Line::from(vec![
                        Span::styled(
                            " [Up/Down/PgUp/PgDn]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Scroll Logs Vertically  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [Left/Right]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Scroll Horizontally  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [R]",
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Restart  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [s]",
                            Style::default()
                                .fg(theme.error)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Stop Server  ", Style::default().fg(theme.fg)),
                        Span::styled(
                            " [q]",
                            Style::default()
                                .fg(theme.error)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(" Quit", Style::default().fg(theme.fg)),
                    ]),
                ]
            }
        }
        _ => Vec::new(),
    };

    let footer_block = Block::default()
        .borders(Borders::NONE)
        .style(Style::default().bg(theme.footer_bg).fg(theme.fg))
        .border_style(Style::default().fg(theme.primary));
    let footer = Paragraph::new(footer_text)
        .block(footer_block)
        .alignment(Alignment::Center)
        .style(Style::default().bg(theme.footer_bg));
    f.render_widget(footer, area);
}
