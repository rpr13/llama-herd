/// Header, warning bar, and footer chrome rendering.
pub mod chrome;
/// Dashboard rendering for model selection and preset parameters.
pub mod dashboard;
/// Logs viewing tab and VRAM monitoring display.
pub mod logs_view;
/// Modal dialogs, option selectors, and text input overlays.
pub mod modals;
/// Global configuration settings tab.
pub mod settings;

pub use dashboard::render_dashboard;
pub use logs_view::render_logs;
pub use settings::{SETTINGS, SettingItem, render_settings_tab};

use crate::tui::app::{AppScreen, AppState};
use crate::tui::theme::Theme;
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph},
};

/// Main TUI render callback function to draw the user interface onto the terminal.
pub fn draw(f: &mut Frame<'_>, state: &mut AppState) {
    let size = f.area();
    let theme = &state.theme;

    // --- 0. GLOBAL BACKGROUND ---
    // Force clear the buffer to prevent ghost characters from previous frames
    f.render_widget(Clear, size);
    f.render_widget(
        Block::default().style(Style::default().bg(theme.bg).fg(theme.fg)),
        size,
    );

    let show_dir_warning = state.models_dir_invalid;
    let show_dirty_warning = state.models_dir_changed_dirty;
    let show_router_sync_warning =
        state.router_sync_state == crate::tui::app::RouterSyncState::NeedsRestart;
    let show_startup_error = state.startup_error.is_some();
    let has_warning =
        show_dir_warning || show_dirty_warning || show_router_sync_warning || show_startup_error;

    // Global background/layout structure
    let main_layout = if has_warning {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1), // Header
                Constraint::Min(5),    // Content
                Constraint::Length(1), // Warning Bar
                Constraint::Length(2), // Footer / Hotkeys
            ])
            .split(size)
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(1), // Header
                Constraint::Min(5),    // Content
                Constraint::Length(2), // Footer / Hotkeys
            ])
            .split(size)
    };

    // --- 1. HEADER PANEL ---
    chrome::render_header(f, state, main_layout[0]);

    // --- 2. MAIN CONTENT AREA ---
    match state.screen {
        AppScreen::WarnDiscardChanges => {
            match state.active_tab {
                1 => render_settings_tab(f, state, main_layout[1]),
                2 => render_logs(f, state, main_layout[1]),
                _ => render_dashboard(f, state, main_layout[1]),
            }
            modals::render_warn_discard_modal(f, state, main_layout[1]);
        }
        AppScreen::Settings
        | AppScreen::EditingGlobalSetting
        | AppScreen::SelectingGlobalSettingOption => {
            render_settings_tab(f, state, main_layout[1]);
        }
        s if s.is_picker() => {
            render_settings_tab(f, state, main_layout[1]);
        }
        AppScreen::Logs => {
            render_logs(f, state, main_layout[1]);
        }
        _ => {
            render_dashboard(f, state, main_layout[1]);
        }
    }

    // --- 3. WARNING BAR & FOOTER HINTS PANEL ---
    if has_warning {
        chrome::render_warning_bar(f, state, main_layout[2]);
    }
    chrome::render_footer(f, state, main_layout[main_layout.len() - 1], size.width);
}

#[allow(clippy::too_many_lines)]
pub(crate) fn render_mc_header(f: &mut Frame<'_>, state: &AppState, area: Rect) {
    let theme = &state.theme;
    let logo_full = if theme.show_emojis {
        " 🦙 LlamaHerd "
    } else {
        " LlamaHerd "
    };
    let logo_short = if theme.show_emojis { " 🦙 " } else { " LH " };

    let version_str = if area.width >= 90
        && !state.server_version.is_empty()
        && state.server_version != "Unknown"
    {
        format!("{} (core: {}) ", env!("APP_VERSION"), state.server_version)
    } else {
        format!("{} ", env!("APP_VERSION"))
    };

    // Fill the background of the entire header area
    f.render_widget(
        Block::default().style(Style::default().bg(theme.header_bg).fg(theme.fg)),
        area,
    );

    // Higher breakpoints to ensure center tabs (40 chars) have enough room
    let show_full_logo = area.width >= 75;
    let show_version = area.width >= 55;

    let logo_str = if show_full_logo {
        logo_full
    } else {
        logo_short
    };
    #[allow(clippy::cast_possible_truncation)]
    let logo_len = Span::raw(logo_str).width() as u16;
    #[allow(clippy::cast_possible_truncation)]
    let version_len = if show_version {
        Span::raw(&version_str).width() as u16
    } else {
        0
    };

    let header_layout = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(logo_len),
            Constraint::Min(10),
            Constraint::Length(version_len),
        ])
        .split(area);

    // --- LEFT: LOGO ---
    let logo_str = if show_full_logo {
        logo_full
    } else {
        logo_short
    };
    let logo = Span::styled(
        logo_str,
        Style::default()
            .fg(theme.primary)
            .bg(theme.header_bg)
            .add_modifier(Modifier::BOLD),
    );
    f.render_widget(Paragraph::new(Line::from(logo)), header_layout[0]);

    // --- CENTER: TABS ---
    let tabs_text = if area.width >= 75 {
        vec![
            Span::styled(
                "[ ",
                Style::default().fg(theme.secondary).bg(theme.header_bg),
            ),
            render_header_tab(
                if theme.show_emojis {
                    "[F1] 📊 Dashboard"
                } else {
                    "[F1] Dashboard"
                },
                state.active_tab == 0,
                theme,
            ),
            Span::styled(
                " | ",
                Style::default().fg(theme.secondary).bg(theme.header_bg),
            ),
            render_header_tab(
                if theme.show_emojis {
                    "[F2] ⚙ Settings"
                } else {
                    "[F2] Settings"
                },
                state.active_tab == 1,
                theme,
            ),
            Span::styled(
                " | ",
                Style::default().fg(theme.secondary).bg(theme.header_bg),
            ),
            render_header_tab(
                if theme.show_emojis {
                    "[F3] 📜 Logs"
                } else {
                    "[F3] Logs"
                },
                state.active_tab == 2,
                theme,
            ),
            Span::styled(
                " ]",
                Style::default().fg(theme.secondary).bg(theme.header_bg),
            ),
        ]
    } else {
        vec![
            render_header_tab(
                if area.width >= 45 {
                    if theme.show_emojis {
                        "[F1] 📊 Dash"
                    } else {
                        "[F1] Dash"
                    }
                } else if theme.show_emojis {
                    "[F1] 📊"
                } else {
                    "[F1] D"
                },
                state.active_tab == 0,
                theme,
            ),
            Span::styled("  ", Style::default().bg(theme.header_bg)),
            render_header_tab(
                if area.width >= 45 {
                    if theme.show_emojis {
                        "[F2] ⚙ Set"
                    } else {
                        "[F2] Set"
                    }
                } else if theme.show_emojis {
                    "[F2] ⚙"
                } else {
                    "[F2] S"
                },
                state.active_tab == 1,
                theme,
            ),
            Span::styled("  ", Style::default().bg(theme.header_bg)),
            render_header_tab(
                if area.width >= 45 {
                    if theme.show_emojis {
                        "[F3] 📜 Logs"
                    } else {
                        "[F3] Logs"
                    }
                } else if theme.show_emojis {
                    "[F3] 📜"
                } else {
                    "[F3] L"
                },
                state.active_tab == 2,
                theme,
            ),
        ]
    };
    let tabs = Paragraph::new(Line::from(tabs_text))
        .style(Style::default().bg(theme.header_bg))
        .alignment(Alignment::Center);
    f.render_widget(tabs, header_layout[1]);

    // --- RIGHT: VERSION ---
    if show_version {
        let version = Span::styled(
            version_str,
            Style::default().fg(theme.secondary).bg(theme.header_bg),
        );
        let version_para = Paragraph::new(Line::from(version))
            .style(Style::default().bg(theme.header_bg))
            .alignment(Alignment::Right);
        f.render_widget(version_para, header_layout[2]);
    }
}

fn render_header_tab<'a>(title: &'a str, is_active: bool, theme: &Theme) -> Span<'a> {
    if is_active {
        Span::styled(
            title,
            Style::default()
                .fg(theme.primary)
                .bg(theme.header_bg)
                .add_modifier(Modifier::BOLD),
        )
    } else {
        Span::styled(
            title,
            Style::default().fg(theme.secondary).bg(theme.header_bg),
        )
    }
}

/// Helper function to create a centered layout Rect relative to parent.
#[must_use]
pub fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - percent_y) / 2),
            Constraint::Percentage(percent_y),
            Constraint::Percentage((100 - percent_y) / 2),
        ])
        .split(r);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(popup_layout[1])[1]
}

/// Creates a centered layout [`Rect`] with percentage width and bounded row height.
#[must_use]
pub(crate) fn centered_rect_with_height(percent_x: u16, height: u16, r: Rect) -> Rect {
    let popup_width = (r.width.saturating_mul(percent_x) / 100)
        .max(20.min(r.width))
        .min(r.width);
    let popup_height = height.min(r.height);
    let x = r.x + r.width.saturating_sub(popup_width) / 2;
    let y = r.y + r.height.saturating_sub(popup_height) / 2;
    Rect::new(x, y, popup_width, popup_height)
}

/// Renders a dynamically sized, scrollable option selector modal using `ListState`.
pub(crate) fn render_option_selector_popup(
    f: &mut Frame<'_>,
    area: Rect,
    theme: &Theme,
    title: &str,
    options: &[String],
    selected_idx: usize,
) {
    #[allow(clippy::cast_possible_truncation)]
    let desired_height = (options.len() as u16).saturating_add(4);
    let max_height = area.height.saturating_sub(2).max(5).min(area.height);
    let popup_height = desired_height.clamp(5.min(max_height), max_height);
    let popup_area = centered_rect_with_height(50, popup_height, area);
    f.render_widget(Clear, popup_area);

    let popup_block = Block::default()
        .borders(Borders::ALL)
        .border_type(theme.border_type)
        .title(title)
        .style(Style::default().bg(theme.bg).fg(theme.fg))
        .border_style(Style::default().fg(theme.selection));

    let items: Vec<ListItem<'_>> = options
        .iter()
        .enumerate()
        .map(|(i, opt)| {
            if i == selected_idx {
                let prefix = if theme.show_emojis { " 👉 " } else { " >  " };
                ListItem::new(Line::from(vec![
                    Span::styled(
                        prefix,
                        Style::default()
                            .fg(theme.selection)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        opt,
                        Style::default()
                            .fg(theme.selection)
                            .add_modifier(Modifier::BOLD),
                    ),
                ]))
            } else {
                ListItem::new(Line::from(vec![
                    Span::raw("    "),
                    Span::styled(opt, Style::default().fg(theme.fg)),
                ]))
            }
        })
        .collect();

    let mut list_state = ListState::default();
    if !options.is_empty() {
        list_state.select(Some(selected_idx.min(options.len() - 1)));
    }

    let list = List::new(items).block(popup_block);
    f.render_stateful_widget(list, popup_area, &mut list_state);
}

/// Returns the display column width of a single Unicode scalar value.
#[must_use]
pub(crate) fn char_display_width(ch: char) -> usize {
    let mut buf = [0u8; 4];
    let s: &str = ch.encode_utf8(&mut buf);
    Span::raw(s).width()
}

/// Helper function to truncate a string in the middle by character count if it exceeds `max_len`.
#[must_use]
pub fn truncate_middle(s: &str, max_len: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_len {
        return s.to_owned();
    }
    if max_len <= 3 {
        return chars.into_iter().take(max_len).collect();
    }
    let keep = (max_len - 3) / 2;
    let start: String = chars[..keep].iter().collect();
    let end: String = chars[chars.len() - (max_len - 3 - keep)..].iter().collect();
    format!("{start}...{end}")
}

/// Truncates a string in the middle by terminal display column width if it exceeds `max_cols`.
#[must_use]
pub fn truncate_middle_cols(s: &str, max_cols: usize) -> String {
    if Span::raw(s).width() <= max_cols {
        return s.to_owned();
    }
    let chars: Vec<char> = s.chars().collect();
    if max_cols <= 3 {
        let mut out = String::new();
        let mut w = 0;
        for ch in chars {
            let cw = char_display_width(ch);
            if w + cw > max_cols {
                break;
            }
            out.push(ch);
            w += cw;
        }
        return out;
    }
    let budget = max_cols - 3;
    let left_budget = budget / 2;
    let mut left_w = 0;
    let mut left_count = 0;
    for &ch in &chars {
        let cw = char_display_width(ch);
        if left_w + cw > left_budget {
            break;
        }
        left_w += cw;
        left_count += 1;
    }
    let right_budget = budget.saturating_sub(left_w);
    let mut right_w = 0;
    let mut right_start = chars.len();
    for (idx, &ch) in chars.iter().enumerate().rev() {
        if idx < left_count {
            break;
        }
        let cw = char_display_width(ch);
        if right_w + cw > right_budget {
            break;
        }
        right_w += cw;
        right_start = idx;
    }
    let start: String = chars[..left_count].iter().collect();
    let end: String = chars[right_start..].iter().collect();
    format!("{start}...{end}")
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
pub(crate) fn get_vram_bar(vram: Option<(u64, u64)>, bar_width: usize) -> String {
    let Some((used, total)) = vram else {
        return "-".repeat(bar_width);
    };
    if total == 0 {
        return "-".repeat(bar_width);
    }
    let pct = (used as f64 / total as f64).clamp(0.0, 1.0);
    let filled = (pct * bar_width as f64).round() as usize;
    let mut bar = String::new();
    for i in 0..bar_width {
        if i < filled {
            bar.push('█');
        } else {
            bar.push('░');
        }
    }
    bar
}

/// Formats a single command-line argument for safe terminal copy-paste.
fn format_arg_for_shell(arg: &str, force_quote: bool) -> String {
    let needs_quote = force_quote
        || arg.is_empty()
        || arg.chars().any(|c| {
            c.is_whitespace() || matches!(c, '"' | '\'' | '&' | '|' | ';' | '(' | ')' | '<' | '>')
        });
    if needs_quote {
        let escaped = arg.replace('"', "\\\"");
        format!("\"{escaped}\"")
    } else {
        arg.to_owned()
    }
}

/// Formats command-line arguments into a shell-ready single-line command string.
#[must_use]
pub fn format_shell_command(args: &[String], mask_secrets: bool) -> String {
    let mut formatted = Vec::with_capacity(args.len());
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        formatted.push(format_arg_for_shell(arg, false));
        if arg == "--api-key" {
            if let Some(val) = iter.next() {
                if mask_secrets {
                    formatted.push("[MASKED]".to_owned());
                } else {
                    formatted.push(format_arg_for_shell(val, false));
                }
            }
        } else if (arg == "--alias" || arg == "-a")
            && let Some(val) = iter.next()
        {
            formatted.push(format_arg_for_shell(val, true));
        }
    }
    formatted.join(" ")
}

/// Masks sensitive command-line arguments (like --api-key) for display.
#[must_use]
pub fn mask_sensitive_args(args: &[String]) -> String {
    format_shell_command(args, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_format_shell_command_quotes_alias_and_spaces() {
        let args = vec![
            "C:\\Program Files\\llama\\llama-server.exe".to_owned(),
            "-m".to_owned(),
            "D:\\llama models\\Gemma 4\\gemma-4-26b.gguf".to_owned(),
            "--alias".to_owned(),
            "gemma-4-26b-it:nd-q4".to_owned(),
            "--api-key".to_owned(),
            "secret-token-123".to_owned(),
        ];

        let masked = mask_sensitive_args(&args);
        assert!(masked.contains("\"C:\\Program Files\\llama\\llama-server.exe\""));
        assert!(masked.contains("\"D:\\llama models\\Gemma 4\\gemma-4-26b.gguf\""));
        assert!(masked.contains("--alias \"gemma-4-26b-it:nd-q4\""));
        assert!(masked.contains("--api-key [MASKED]"));
        assert!(!masked.contains("secret-token-123"));

        let unmasked = format_shell_command(&args, false);
        assert!(unmasked.contains("--api-key secret-token-123"));
        assert!(unmasked.contains("--alias \"gemma-4-26b-it:nd-q4\""));
    }

    #[test]
    fn test_format_shell_command_quotes_alias_with_spaces_and_escaped_quotes() {
        let args = vec![
            "llama-server".to_owned(),
            "-a".to_owned(),
            "My \"Custom\" Model".to_owned(),
        ];
        let cmd = format_shell_command(&args, false);
        assert_eq!(cmd, "llama-server -a \"My \\\"Custom\\\" Model\"");
    }
}
