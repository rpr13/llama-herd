use crate::config;
use crate::tui::TerminalGuard;
use crate::tui::picker::{FilePicker, PickerMode};
use crate::tui::theme::Theme;
use crossterm::event::{self, Event, KeyCode, KeyModifiers};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The state representation for the setup wizard TUI.
#[derive(Debug)]
pub struct SetupState {
    /// Path to the llama-server executable.
    pub server_path: String,
    /// Path to the models directory.
    pub models_dir: String,
    /// File/directory picker helper instance.
    pub picker: FilePicker,
    /// Active styling theme.
    pub theme: Theme,
    /// Current step in setup (0: Server, 1: Models, 2: Done).
    pub current_step: usize,
    /// Current error/warning message if validation fails.
    pub error_message: Option<String>,
    /// Flag indicating whether the setup wizard should exit.
    pub should_exit: bool,
}

/// Runs the interactive setup wizard TUI.
#[must_use]
pub fn run_wizard<S: std::hash::BuildHasher>(
    lh_dir: &Path,
    mut global_config: HashMap<String, serde_json::Value, S>,
) -> Option<(PathBuf, PathBuf, HashMap<String, serde_json::Value, S>)> {
    // Initial values from config if present
    let initial_server = config::resolve_server_executable(&global_config)
        .map_or_default(|p| p.to_string_lossy().into_owned());
    let initial_models = config::resolve_models_dir(&global_config)
        .map_or_default(|p| p.to_string_lossy().into_owned());

    let theme_path = config::get_llama_herd_dir().join("theme.toml");
    let theme_str = config::get_global_config_string(&global_config, "theme", "default");
    let theme_preset = crate::tui::theme::ThemePreset::from_id(&theme_str);
    let theme_transparent = global_config
        .get("llama-herd")
        .and_then(|lh| lh.get("theme-transparent"))
        .or_else(|| global_config.get("theme-transparent"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(theme_preset == crate::tui::theme::ThemePreset::Default);
    let theme = theme_preset.build_theme(Some(&theme_path), theme_transparent);

    // Determine starting step
    let current_step = if !initial_server.is_empty() && Path::new(&initial_server).is_file() {
        if !initial_models.is_empty() && Path::new(&initial_models).is_dir() {
            2
        } else {
            1
        }
    } else {
        0
    };

    let (effective_step, initial_error) = if current_step == 2 {
        let server_exe = PathBuf::from(initial_server.trim());
        let models_dir = PathBuf::from(initial_models.trim());
        match persist_wizard_config(lh_dir, &mut global_config, &server_exe, &models_dir) {
            Ok(()) => return Some((server_exe, models_dir, global_config)),
            Err(err) => (1, Some(format!("Failed to save config: {err}"))),
        }
    } else {
        (current_step, None)
    };

    let picker = if effective_step == 0 {
        let initial_path = if initial_server.is_empty() {
            config::get_home_dir().unwrap_or_else(|| PathBuf::from("."))
        } else {
            PathBuf::from(&initial_server).parent().map_or_else(
                || config::get_home_dir().unwrap_or_else(|| PathBuf::from(".")),
                Path::to_path_buf,
            )
        };
        FilePicker::new(initial_path, PickerMode::File)
    } else {
        let initial_path = if initial_models.is_empty() {
            config::get_home_dir().unwrap_or_else(|| PathBuf::from("."))
        } else {
            PathBuf::from(&initial_models)
        };
        FilePicker::new(initial_path, PickerMode::Directory)
    };

    let mut state = SetupState {
        server_path: initial_server,
        models_dir: initial_models,
        picker,
        theme,
        current_step: effective_step,
        error_message: initial_error,
        should_exit: false,
    };

    // Terminal setup via RAII guard
    let Ok((terminal_guard, mut terminal)) = TerminalGuard::enter() else {
        return None;
    };

    while !state.should_exit && state.current_step < 2 {
        if terminal.draw(|f| render_wizard(f, &state)).is_err() {
            break;
        }

        if let Ok(ev) = event::read() {
            handle_event(&mut state, &ev);
        }

        if state.current_step >= 2 && !state.should_exit {
            let server_exe = PathBuf::from(state.server_path.trim());
            let models_dir = PathBuf::from(state.models_dir.trim());
            if let Err(err) =
                persist_wizard_config(lh_dir, &mut global_config, &server_exe, &models_dir)
            {
                state.error_message = Some(format!("Failed to save config: {err}"));
                state.current_step = 1;
                let fallback = if state.models_dir.is_empty() {
                    config::get_home_dir().unwrap_or_else(|| PathBuf::from("."))
                } else {
                    models_dir
                };
                state.picker = FilePicker::new(fallback, PickerMode::Directory);
            }
        }
    }

    // Restore terminal before returning
    drop(terminal);
    drop(terminal_guard);

    if state.should_exit || state.current_step < 2 {
        return None;
    }

    let server_exe = PathBuf::from(state.server_path.trim());
    let models_dir = PathBuf::from(state.models_dir.trim());

    Some((server_exe, models_dir, global_config))
}

fn persist_wizard_config<S: std::hash::BuildHasher>(
    lh_dir: &Path,
    global_config: &mut HashMap<String, serde_json::Value, S>,
    server_exe: &Path,
    models_dir: &Path,
) -> std::io::Result<()> {
    config::update_global_config_value(
        global_config,
        "llama-server",
        serde_json::Value::String(server_exe.to_string_lossy().into_owned()),
    );
    config::update_global_config_value(
        global_config,
        "models-dir",
        serde_json::Value::String(models_dir.to_string_lossy().into_owned()),
    );

    let config_path = lh_dir.join("config.toml");
    config::save_config(&config_path, global_config)
}

fn handle_event(state: &mut SetupState, event: &Event) {
    if state.current_step >= 2 {
        return;
    }
    if let Event::Key(key) = event
        && key.kind == event::KeyEventKind::Press
    {
        match key.code {
            KeyCode::Esc => {
                state.should_exit = true;
            }
            KeyCode::Char('c' | 'C') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                state.should_exit = true;
            }
            _ => {
                if let Some(path) = state.picker.handle_event(*key) {
                    state.error_message = None;
                    if state.current_step == 0 {
                        if path.is_file() {
                            state.server_path = path.to_string_lossy().into_owned();
                            if !state.models_dir.is_empty() && Path::new(&state.models_dir).is_dir()
                            {
                                state.current_step = 2;
                            } else {
                                state.current_step = 1;
                                let initial_models_path = if state.models_dir.is_empty() {
                                    path.parent().map_or_else(
                                        || {
                                            config::get_home_dir()
                                                .unwrap_or_else(|| PathBuf::from("."))
                                        },
                                        Path::to_path_buf,
                                    )
                                } else {
                                    PathBuf::from(&state.models_dir)
                                };
                                state.picker =
                                    FilePicker::new(initial_models_path, PickerMode::Directory);
                            }
                        } else {
                            state.error_message = Some("Selected path is not a file".to_owned());
                        }
                    } else if state.current_step == 1 {
                        if path.is_dir() {
                            state.models_dir = path.to_string_lossy().into_owned();
                            state.current_step = 2;
                        } else {
                            state.error_message =
                                Some("Selected path is not a directory".to_owned());
                        }
                    }
                }
            }
        }
    }
}

fn render_wizard(f: &mut Frame<'_>, state: &SetupState) {
    let theme = &state.theme;
    let size = f.area();

    // --- 0. GLOBAL BACKGROUND ---
    // Fills the entire screen with the theme's background color
    f.render_widget(
        Block::default().style(Style::default().bg(theme.bg).fg(theme.fg)),
        size,
    );

    let title = if theme.show_emojis {
        " 🦙 LlamaHerd Setup Wizard "
    } else {
        " LlamaHerd Setup Wizard "
    };

    let block = Block::default()
        .borders(Borders::ALL)
        .title(title)
        .title_alignment(Alignment::Center)
        .border_type(theme.border_type)
        .border_style(Style::default().fg(theme.primary));

    let area = centered_rect(80, 80, size);
    let inner_area = block.inner(area);
    f.render_widget(block, area);

    let step_info = match (state.current_step, theme.show_emojis) {
        (0, true) => "(Step 1/2): 🚀 Llama Server",
        (0, false) => "(Step 1/2): Llama Server",
        (_, true) => "(Step 2/2): 📂 Models Directory",
        (_, false) => "(Step 2/2): Models Directory",
    };

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // Step title
            Constraint::Length(1), // spacing
            Constraint::Min(1),    // Picker
            Constraint::Length(1), // Error
            Constraint::Length(1), // Instructions
        ])
        .split(inner_area);

    f.render_widget(
        Paragraph::new(Line::from(vec![Span::styled(
            step_info,
            Style::default()
                .fg(theme.primary)
                .add_modifier(Modifier::BOLD),
        )])),
        chunks[0],
    );

    state.picker.render(f, chunks[2], theme);

    if let Some(ref err) = state.error_message {
        f.render_widget(
            Paragraph::new(format!("[!] {err}")).style(Style::default().fg(theme.error)),
            chunks[3],
        );
    }

    f.render_widget(
        Paragraph::new(
            "Arrows/PgUp/PgDn to navigate, Enter to select, Backspace for parent dir, Esc to exit",
        )
        .style(Style::default().fg(theme.secondary))
        .alignment(Alignment::Center),
        chunks[4],
    );
}

fn centered_rect(percent_x: u16, percent_y: u16, r: Rect) -> Rect {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyEvent, KeyEventKind, KeyEventState};
    use ratatui::{Terminal, backend::TestBackend};
    use tempfile::tempdir;

    #[test]
    fn test_setup_ctrl_c_sets_should_exit() {
        let dir = tempdir().expect("tempdir");
        let mut state = SetupState {
            server_path: String::new(),
            models_dir: String::new(),
            picker: FilePicker::new(dir.path().to_path_buf(), PickerMode::File),
            theme: Theme::default(),
            current_step: 0,
            error_message: None,
            should_exit: false,
        };

        let ctrl_c = Event::Key(KeyEvent {
            code: KeyCode::Char('c'),
            modifiers: KeyModifiers::CONTROL,
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        });
        handle_event(&mut state, &ctrl_c);
        assert!(state.should_exit);
    }

    #[test]
    fn test_setup_skips_completed_models_step_and_renders_save_error() {
        let dir = tempdir().expect("tempdir");
        let exe_path = dir.path().join("llama-server");
        std::fs::write(&exe_path, b"binary").expect("write dummy exe");
        let models_dir = dir.path().join("models");
        std::fs::create_dir_all(&models_dir).expect("create models dir");

        let mut global_config: HashMap<String, serde_json::Value> = HashMap::new();
        // Passing a file path as lh_dir makes save_config fail cleanly across platforms
        let unwritable_lh_dir = dir.path().join("not_a_dir");
        std::fs::write(&unwritable_lh_dir, b"blocking file").expect("write blocking file");

        let save_err = persist_wizard_config(
            &unwritable_lh_dir,
            &mut global_config,
            &exe_path,
            &models_dir,
        )
        .expect_err("saving under a regular file must fail");

        let state = SetupState {
            server_path: exe_path.to_string_lossy().into_owned(),
            models_dir: models_dir.to_string_lossy().into_owned(),
            picker: FilePicker::new(dir.path().to_path_buf(), PickerMode::File),
            theme: Theme::default(),
            current_step: 0,
            error_message: Some(format!("Failed to save config: {save_err}")),
            should_exit: false,
        };

        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("test terminal");
        terminal
            .draw(|f| render_wizard(f, &state))
            .expect("render wizard");
        let rendered: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(ratatui::buffer::Cell::symbol)
            .collect();
        assert!(rendered.contains("Failed to save config:"));
    }

    #[test]
    fn test_setup_step_0_with_valid_models_dir_jumps_to_step_2() {
        let dir = tempdir().expect("tempdir");
        let exe_path = dir.path().join("llama-server");
        std::fs::write(&exe_path, b"binary").expect("write dummy exe");
        let models_dir = dir.path().join("models");
        std::fs::create_dir_all(&models_dir).expect("create models dir");

        let mut state = SetupState {
            server_path: String::new(),
            models_dir: models_dir.to_string_lossy().into_owned(),
            picker: FilePicker::new(dir.path().to_path_buf(), PickerMode::File),
            theme: Theme::default(),
            current_step: 0,
            error_message: None,
            should_exit: false,
        };

        // Select the exe file in the picker (index 1 after "../", or sorted first/second)
        let exe_idx = state
            .picker
            .entries
            .iter()
            .position(|p| p.name == "llama-server")
            .expect("exe entry present");
        state.picker.selected_index = exe_idx;

        let enter = Event::Key(KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        });
        handle_event(&mut state, &enter);
        assert_eq!(state.current_step, 2);
        assert_eq!(state.picker.mode, PickerMode::File);
    }
}
