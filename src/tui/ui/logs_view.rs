use super::{get_vram_bar, mask_sensitive_args, truncate_middle};
use crate::tui::app::AppState;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Paragraph, Wrap},
};

/// Renders the server logs view, VRAM bar, and control hints.
#[allow(
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
pub fn render_logs(f: &mut Frame<'_>, state: &mut AppState, area: Rect) {
    let theme = &state.theme;
    let size = f.area();
    // Running logs viewer view
    let preset_name = state
        .presets
        .get(state.preset_index)
        .map_or_else(|| "None".to_owned(), |(name, _)| name.clone());

    let host = state
        .global_config
        .get("llama-server-long")
        .and_then(|l| l.get("host"))
        .or_else(|| state.global_config.get("host"))
        .and_then(|v| v.as_str())
        .unwrap_or("127.0.0.1");
    let port = if state.active_server.is_some() {
        state
            .last_launch_args
            .windows(2)
            .find_map(|pair| (pair[0] == "--port").then(|| pair[1].clone()))
            .unwrap_or_else(|| "9931".to_owned())
    } else {
        state
            .global_config
            .get("port")
            .and_then(|v| {
                v.as_i64()
                    .map(|i| i.to_string())
                    .or_else(|| v.as_str().map(ToOwned::to_owned))
            })
            .unwrap_or_else(|| "auto".to_owned())
    };

    let current_status = if let Some(ref server) = state.active_server {
        if let Ok(m) = server.metrics.lock() {
            m.status.clone()
        } else {
            "RUNNING".to_owned()
        }
    } else {
        "OFFLINE".to_owned()
    };

    let status_span = if state.logs_paused {
        Span::styled(
            " PAUSED (LOGS BUFFERED) ",
            Style::default()
                .fg(theme.accent)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        let status_color = match current_status.as_str() {
            "HEALTHY" | "RUNNING" => theme.success,
            "LOADING" => theme.accent,
            "UNHEALTHY" | "RECOVERING" | "ERROR" => theme.error,
            _ => theme.secondary,
        };
        Span::styled(
            format!(" {current_status} "),
            Style::default()
                .fg(status_color)
                .add_modifier(Modifier::BOLD),
        )
    };

    let (label, display_name) = if state.is_router_mode {
        (
            if size.width < 110 {
                "Mode: "
            } else {
                "Server Mode: "
            },
            "Router".to_owned(),
        )
    } else {
        (
            if size.width < 110 {
                "Preset: "
            } else {
                "Server Preset: "
            },
            preset_name,
        )
    };

    let server_info = if size.width < 110 {
        Line::from(vec![
            Span::styled(label, Style::default().fg(theme.secondary)),
            Span::styled(
                format!("{} ", truncate_middle(&display_name, 15)),
                Style::default()
                    .fg(theme.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" | URL: ", Style::default().fg(theme.secondary)),
            Span::styled(
                format!("http://{host}:{port} "),
                Style::default().fg(theme.primary),
            ),
            Span::styled(" | ", Style::default().fg(theme.secondary)),
            status_span,
        ])
    } else {
        Line::from(vec![
            Span::styled(label, Style::default().fg(theme.secondary)),
            Span::styled(
                format!("{display_name} "),
                Style::default()
                    .fg(theme.primary)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(" |  Address: ", Style::default().fg(theme.secondary)),
            Span::styled(
                format!("http://{host}:{port} "),
                Style::default().fg(theme.primary),
            ),
            Span::styled(" |  Status: ", Style::default().fg(theme.secondary)),
            status_span,
        ])
    };

    let log_block_title = if state.logs_wrap {
        " Server Logs (Wrap Enabled) "
    } else {
        " Server Logs (Wrap Disabled - Left/Right arrows to scroll horizontally) "
    };

    let logs_block = Block::default()
        .borders(Borders::TOP | Borders::BOTTOM)
        .title(log_block_title)
        .border_type(theme.border_type)
        .style(Style::default().bg(theme.bg).fg(theme.fg))
        .border_style(Style::default().fg(theme.primary));

    let full_command = if state.last_launch_args.is_empty() {
        "(none)".to_owned()
    } else {
        mask_sensitive_args(&state.last_launch_args)
    };
    let content_width = area.width as usize;
    let cmd_height = if content_width > 0 {
        (9 + full_command.len()).div_ceil(content_width).min(6) as u16
    } else {
        1
    };

    let is_narrow_metrics = area.width < 100;
    let metrics_height = if is_narrow_metrics { 5 } else { 3 };

    // Split Running view into Server Info Header + Full Command + Metrics + Logs Scroll Pane
    let running_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),              // Server Info line
            Constraint::Length(cmd_height),     // Full Command line
            Constraint::Length(metrics_height), // Metrics Panel
            Constraint::Min(2),                 // Logs block
        ])
        .split(area);

    f.render_widget(Paragraph::new(server_info), running_layout[0]);

    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("Command: ", Style::default().fg(theme.secondary)),
            Span::styled(
                full_command,
                Style::default().fg(if state.last_launch_args.is_empty() {
                    theme.secondary
                } else {
                    theme.accent
                }),
            ),
        ]))
        .wrap(Wrap { trim: true }),
        running_layout[1],
    );

    // Fetch and render server metrics
    let mut server_metrics = crate::tui::logs::ServerMetrics::default();
    if let Some(ref server) = state.active_server {
        if let Ok(m) = server.metrics.lock() {
            server_metrics = m.clone();
        }
    } else {
        "OFFLINE".clone_into(&mut server_metrics.status);
    }

    let metrics_block = Block::default()
        .borders(Borders::TOP)
        .title(" Orchestrator Process & Routing Status ")
        .border_type(theme.border_type)
        .style(Style::default().bg(theme.bg).fg(theme.fg))
        .border_style(Style::default().fg(theme.primary));

    f.render_widget(metrics_block.clone(), running_layout[2]);
    let metrics_area = metrics_block.inner(running_layout[2]);
    let metrics_cols = if is_narrow_metrics {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(2), Constraint::Length(2)])
            .split(metrics_area);
        let top_cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(rows[0]);
        let bot_cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(rows[1]);
        vec![top_cols[0], top_cols[1], bot_cols[0], bot_cols[1]]
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(25), // Column 1: Process Status
                Constraint::Percentage(25), // Column 2: Server Mode
                Constraint::Percentage(25), // Column 3: Routing Details
                Constraint::Percentage(25), // Column 4: Memory Usage
            ])
            .split(metrics_area)
            .to_vec()
    };

    // Column 1: Process Status & PID
    let status_color = match server_metrics.status.as_str() {
        "HEALTHY" | "RUNNING" => theme.success,
        "LOADING" => theme.accent,
        "UNHEALTHY" | "RECOVERING" | "ERROR" => theme.error,
        _ => theme.secondary,
    };
    let col1_text = vec![
        Line::from(vec![
            Span::styled(" Status: ", Style::default().fg(theme.secondary)),
            Span::styled(
                server_metrics.status.clone(),
                Style::default()
                    .fg(status_color)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(" PID:    ", Style::default().fg(theme.secondary)),
            Span::styled(
                server_metrics
                    .pid
                    .map_or_else(|| "N/A".to_owned(), |p| p.to_string()),
                Style::default().fg(theme.fg),
            ),
        ]),
    ];
    f.render_widget(Paragraph::new(col1_text), metrics_cols[0]);

    // Column 2: Server Mode & Max Models
    let mode_str = if server_metrics.is_router {
        "Router"
    } else {
        "Single Model"
    };
    let max_models_str = if server_metrics.is_router {
        server_metrics
            .max_models
            .map_or_else(|| "1".to_owned(), |m| m.to_string())
    } else {
        "N/A".to_owned()
    };
    let (col2_label_mode, col2_label_max) = if size.width < 100 {
        (" Mode: ", " Max:  ")
    } else {
        (" Mode:       ", " Max Active: ")
    };
    let col2_text = vec![
        Line::from(vec![
            Span::styled(col2_label_mode, Style::default().fg(theme.secondary)),
            Span::styled(
                mode_str,
                Style::default()
                    .fg(theme.primary)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(col2_label_max, Style::default().fg(theme.secondary)),
            Span::styled(max_models_str, Style::default().fg(theme.fg)),
        ]),
    ];
    f.render_widget(Paragraph::new(col2_text), metrics_cols[1]);

    // Column 3: Active Model & Port
    let active_model_str = server_metrics.active_model.as_deref().unwrap_or("None");
    let active_port_str = server_metrics
        .active_port
        .map_or_else(|| "N/A".to_owned(), |p| p.to_string());
    let (col3_label_model, col3_label_port, label_len) = if size.width < 100 {
        (" Model: ", " Port:  ", 8)
    } else {
        (" Active Model: ", " Active Port:  ", 16)
    };
    let active_model_truncated = super::truncate_middle_cols(
        active_model_str,
        metrics_cols[2].width.saturating_sub(label_len) as usize,
    );
    let col3_text = vec![
        Line::from(vec![
            Span::styled(col3_label_model, Style::default().fg(theme.secondary)),
            Span::styled(
                active_model_truncated,
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled(col3_label_port, Style::default().fg(theme.secondary)),
            Span::styled(active_port_str, Style::default().fg(theme.fg)),
        ]),
    ];
    f.render_widget(Paragraph::new(col3_text), metrics_cols[2]);

    // Column 4: Memory Usage (RAM & VRAM)
    let col4_width = metrics_cols[3].width as usize;
    let bar_width = if col4_width > 22 {
        (col4_width - 20).min(8)
    } else {
        0
    };

    let mut col4_text = Vec::new();
    if let Some((used, total)) = server_metrics.ram_usage {
        let pct = if total > 0 {
            (used as f64 / total as f64) * 100.0
        } else {
            0.0
        };
        let bar = if bar_width > 0 {
            format!(" {}", get_vram_bar(Some((used, total)), bar_width))
        } else {
            String::new()
        };
        col4_text.push(Line::from(vec![
            Span::styled(" RAM:  ", Style::default().fg(theme.secondary)),
            Span::styled(
                format!(
                    "{:.1}/{:.1}G ({:.0}%)",
                    used as f64 / 1024.0,
                    total as f64 / 1024.0,
                    pct
                ),
                Style::default().fg(theme.success),
            ),
            Span::styled(bar, Style::default().fg(theme.accent)),
        ]));
    } else {
        col4_text.push(Line::from(vec![
            Span::styled(" RAM:  ", Style::default().fg(theme.secondary)),
            Span::styled("N/A", Style::default().fg(theme.secondary)),
        ]));
    }

    if let Some((used, total)) = server_metrics.vram_usage {
        let pct = if total > 0 {
            (used as f64 / total as f64) * 100.0
        } else {
            0.0
        };
        let bar = if bar_width > 0 {
            format!(" {}", get_vram_bar(Some((used, total)), bar_width))
        } else {
            String::new()
        };
        col4_text.push(Line::from(vec![
            Span::styled(" VRAM: ", Style::default().fg(theme.secondary)),
            Span::styled(
                format!(
                    "{:.1}/{:.1}G ({:.0}%)",
                    used as f64 / 1024.0,
                    total as f64 / 1024.0,
                    pct
                ),
                Style::default().fg(theme.success),
            ),
            Span::styled(bar, Style::default().fg(theme.accent)),
        ]));
    } else {
        col4_text.push(Line::from(vec![
            Span::styled(" VRAM: ", Style::default().fg(theme.secondary)),
            Span::styled("N/A (No GPU)", Style::default().fg(theme.secondary)),
        ]));
    }
    f.render_widget(Paragraph::new(col4_text), metrics_cols[3]);

    // Calculate inner logs scroll height
    let logs_rect = running_layout[3];
    let inner_height = if logs_rect.height > 2 {
        logs_rect.height - 2
    } else {
        1
    } as usize;
    let width = if logs_rect.width > 2 {
        logs_rect.width - 2
    } else {
        1
    } as usize;

    let visible_lines: Vec<Line<'static>> = if state.logs_paused {
        build_visible_log_lines(
            &state.paused_logs_buffer,
            &mut state.auto_scroll,
            &mut state.log_scroll_offset,
            true,
            state.logs_wrap,
            width,
            inner_height,
        )
    } else if let Some(ref server) = state.active_server
        && let Ok(logs_guard) = server.logs.lock()
    {
        build_visible_log_lines(
            &logs_guard,
            &mut state.auto_scroll,
            &mut state.log_scroll_offset,
            false,
            state.logs_wrap,
            width,
            inner_height,
        )
    } else {
        let empty = std::collections::VecDeque::new();
        build_visible_log_lines(
            &empty,
            &mut state.auto_scroll,
            &mut state.log_scroll_offset,
            false,
            state.logs_wrap,
            width,
            inner_height,
        )
    };

    let text = if visible_lines.is_empty()
        && state.active_server.is_none()
        && state.last_launch_args.is_empty()
    {
        Text::from(vec![Line::from(Span::styled(
            "  No server running. Press [F1] Dashboard to select a model ([F5] Launch) or [F6] for Router Mode.",
            Style::default().fg(theme.secondary),
        ))])
    } else {
        Text::from(visible_lines)
    };
    let scroll_x = u16::try_from(state.log_scroll_x).unwrap_or(u16::MAX);

    let paragraph = Paragraph::new(text).block(logs_block).scroll((0, scroll_x));

    f.render_widget(paragraph, running_layout[3]);
}

/// Computes total visual lines, clamps scroll offsets, and materializes only visible rows.
fn build_visible_log_lines(
    raw_logs: &std::collections::VecDeque<crate::tui::logs::LogLine>,
    auto_scroll: &mut bool,
    log_scroll_offset: &mut usize,
    logs_paused: bool,
    logs_wrap: bool,
    width: usize,
    inner_height: usize,
) -> Vec<Line<'static>> {
    let wrap_w = width.max(1);
    let visual_rows_for = |line: &crate::tui::logs::LogLine| -> usize {
        if logs_wrap {
            let col_width: usize = line
                .spans
                .iter()
                .map(|s| Span::raw(s.text.as_str()).width())
                .sum();
            if col_width == 0 {
                1
            } else {
                col_width.div_ceil(wrap_w)
            }
        } else {
            1
        }
    };

    let total_visual_lines: usize = raw_logs.iter().map(visual_rows_for).sum();

    if *auto_scroll && !logs_paused && total_visual_lines > inner_height {
        *log_scroll_offset = total_visual_lines - inner_height;
    }

    let max_scroll_y = total_visual_lines.saturating_sub(inner_height);
    if *log_scroll_offset >= max_scroll_y {
        *log_scroll_offset = max_scroll_y;
        if !*auto_scroll {
            *auto_scroll = true;
        }
    }

    let view_start = *log_scroll_offset;
    let view_end = view_start.saturating_add(inner_height);
    let mut visible_lines: Vec<Line<'static>> = Vec::with_capacity(inner_height);
    let mut cur_row = 0usize;

    for line in raw_logs {
        let line_rows = visual_rows_for(line);
        let line_end = cur_row + line_rows;
        if line_end <= view_start {
            cur_row = line_end;
            continue;
        }
        if cur_row >= view_end {
            break;
        }

        if logs_wrap {
            let first_sub = view_start.saturating_sub(cur_row);
            let last_sub = (view_end - cur_row).min(line_rows);
            let mut wrapped_rows: Vec<Vec<(char, Style)>> = vec![Vec::new()];
            let mut cur_col_w = 0usize;
            for span in &line.spans {
                for ch in span.text.chars() {
                    let cw = super::char_display_width(ch);
                    if cur_col_w + cw > wrap_w && cur_col_w > 0 {
                        if wrapped_rows.len() >= last_sub {
                            break;
                        }
                        wrapped_rows.push(Vec::new());
                        cur_col_w = 0;
                    }
                    if let Some(row) = wrapped_rows.last_mut() {
                        row.push((ch, span.style));
                    }
                    cur_col_w += cw;
                }
                if wrapped_rows.len() > last_sub {
                    break;
                }
            }

            for row_idx in first_sub..last_sub {
                let Some(row_chars) = wrapped_rows.get(row_idx) else {
                    visible_lines.push(Line::from(""));
                    continue;
                };
                if row_chars.is_empty() {
                    visible_lines.push(Line::from(""));
                } else {
                    let mut spans_out: Vec<Span<'static>> = Vec::new();
                    let mut cur_text = String::new();
                    let mut cur_style = row_chars[0].1;

                    for &(ch, st) in row_chars {
                        if st != cur_style {
                            if !cur_text.is_empty() {
                                spans_out
                                    .push(Span::styled(std::mem::take(&mut cur_text), cur_style));
                            }
                            cur_style = st;
                        }
                        cur_text.push(ch);
                    }
                    if !cur_text.is_empty() {
                        spans_out.push(Span::styled(cur_text, cur_style));
                    }
                    visible_lines.push(Line::from(spans_out));
                }
            }
        } else {
            let spans_out: Vec<Span<'static>> = line
                .spans
                .iter()
                .map(|s| Span::styled(s.text.clone(), s.style))
                .collect();
            visible_lines.push(Line::from(spans_out));
        }

        cur_row = line_end;
    }

    visible_lines
}
