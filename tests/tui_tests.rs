#![allow(
    missing_docs,
    unused_qualifications,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::cargo,
    clippy::restriction
)]

pub mod tui {
    pub mod app;
    pub mod logs;
    pub mod picker;
    pub mod ui;
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
    use llama_herd::tui::theme::Theme;
    use llama_herd::tui::{
        AppScreen, AppState, DashboardFocus, DashboardParam, TuiEvent, handle_key_event,
    };
    use std::collections::HashMap;
    use std::path::PathBuf;

    #[test]
    fn test_handle_key_event_quit() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        let key = KeyEvent {
            code: KeyCode::Char('q'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        assert!(handle_key_event(&mut state, key, &tx));
    }

    #[test]
    fn test_ctrl_c_exits_globally_from_logs_and_modal() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // Plain 'c' on Logs view does not quit (copies logs)
        state.screen = AppScreen::Logs;
        state.active_tab = 2;
        let plain_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::NONE);
        assert!(!handle_key_event(&mut state, plain_c, &tx));

        // Ctrl+C on Logs view exits immediately
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(handle_key_event(&mut state, ctrl_c, &tx));

        // Ctrl+C while in WarnDiscardChanges modal with unsaved changes still exits immediately
        state.screen = AppScreen::WarnDiscardChanges;
        state.ctx = 12345;
        let ctrl_upper_c = KeyEvent::new(KeyCode::Char('C'), KeyModifiers::CONTROL);
        assert!(handle_key_event(&mut state, ctrl_upper_c, &tx));
    }

    #[test]
    fn test_autostart_router_surfaces_error_on_empty_presets() {
        use ratatui::{Terminal, backend::TestBackend};
        let temp = tempfile::tempdir().unwrap();
        let preset_path = temp.path().join("models-preset.ini");
        let mut state = AppState::new(
            vec![],
            temp.path().to_path_buf(),
            preset_path,
            HashMap::new(),
            PathBuf::from("nonexistent-llama-server"),
            Theme::default(),
        );
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        let res = llama_herd::tui::autostart_router(&mut state, &tx);
        assert!(
            res.is_err(),
            "Expected error when no non-hidden presets exist"
        );
        assert!(
            state.startup_error.is_some(),
            "Expected startup_error to be populated for TUI display"
        );

        let backend = TestBackend::new(100, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| {
                llama_herd::tui::ui::draw(f, &mut state);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let full_screen: String = (0..24)
            .map(|y| {
                (0..100)
                    .map(|x| buffer[(x, y)].symbol().chars().next().unwrap_or(' '))
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            full_screen.contains("Router auto-start"),
            "Expected warning bar to render startup_error, got:\n{full_screen}"
        );
    }

    #[test]
    fn test_ui_header_displays_version() {
        use ratatui::{Terminal, backend::TestBackend};
        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        terminal
            .draw(|f| {
                llama_herd::tui::ui::draw(f, &mut state);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let mut row_str = String::new();
        for x in 0..80 {
            row_str.push(buffer[(x, 0)].symbol().chars().next().unwrap_or(' '));
        }
        let expected_version = env!("APP_VERSION");
        assert!(
            row_str.contains(expected_version),
            "Row 0 string '{}' did not contain version '{}'",
            row_str,
            expected_version
        );
    }

    #[test]
    fn test_ui_header_narrow_screen() {
        use ratatui::{Terminal, backend::TestBackend};
        let backend = TestBackend::new(30, 24); // Very narrow screen
        let mut terminal = Terminal::new(backend).unwrap();
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        terminal
            .draw(|f| {
                llama_herd::tui::ui::draw(f, &mut state);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let mut row_str = String::new();
        for x in 0..30 {
            row_str.push(buffer[(x, 0)].symbol().chars().next().unwrap_or(' '));
        }

        // In narrow mode (< 60), logo should be just "🦙"
        assert!(row_str.contains('🦙'));
        assert!(!row_str.contains("LlamaHerd"));

        // In narrow mode (< 45), version should be hidden
        let expected_version = env!("APP_VERSION");
        assert!(!row_str.contains(expected_version));
    }

    #[test]
    fn test_ui_dashboard_responsive_layout() {
        use ratatui::{Terminal, backend::TestBackend};
        let mut state = AppState::new(
            vec![("test".to_owned(), PathBuf::from("test.gguf"))],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.screen = AppScreen::Dashboard;

        // 1. Wide screen (>= 110)
        {
            let backend = TestBackend::new(120, 30);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal
                .draw(|f| {
                    llama_herd::tui::ui::draw(f, &mut state);
                })
                .unwrap();
            let buffer = terminal.backend().buffer();

            // Check footer for "Launch Preset" (full text)
            let mut footer_str = String::new();
            for x in 0..120 {
                footer_str.push(buffer[(x, 28)].symbol().chars().next().unwrap_or(' '));
            }
            assert!(footer_str.contains("Launch Preset"));
        }

        // 2. Narrow screen (< 110)
        {
            let backend = TestBackend::new(100, 30);
            let mut terminal = Terminal::new(backend).unwrap();
            terminal
                .draw(|f| {
                    llama_herd::tui::ui::draw(f, &mut state);
                })
                .unwrap();
            let buffer = terminal.backend().buffer();

            // Check footer for "Launch" (compact text)
            let mut footer_str = String::new();
            for x in 0..100 {
                footer_str.push(buffer[(x, 28)].symbol().chars().next().unwrap_or(' '));
            }
            assert!(footer_str.contains("Launch"));
            assert!(!footer_str.contains("Launch Preset"));
        }
    }

    #[test]
    fn test_handle_key_event_edit_ctx() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.ctx = 123;
        state.ctx_str = "123".to_owned();
        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = 5; // Context Size
        let key = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        handle_key_event(&mut state, key, &tx);
        assert_eq!(state.screen, AppScreen::SelectingCtx);
        state.option_selector_index = state.option_selector_list.len() - 1; // (Custom / Manual...)
        handle_key_event(&mut state, key, &tx);
        assert_eq!(state.screen, AppScreen::EditingCtx);
        assert_eq!(state.input_buffer, "123");
    }

    #[test]
    fn test_handle_key_event_editing_flow() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.screen = AppScreen::EditingNgl;
        state.input_buffer = "auto".to_owned();

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // Type '1'
        let key_1 = KeyEvent {
            code: KeyCode::Char('1'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_1, &tx);
        assert_eq!(state.input_buffer, "auto1");

        // Backspace
        let key_bs = KeyEvent {
            code: KeyCode::Backspace,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_bs, &tx);
        assert_eq!(state.input_buffer, "auto");

        // Enter
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.ngl, "auto");
    }

    #[test]
    fn test_handle_key_event_edit_spec_draft_params() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.spec_draft_n_max = "4".to_owned();
        state.spec_draft_p_min = "0.0".to_owned();

        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = DashboardParam::SpecDraftNMax.to_index(); // Spec Draft N Max

        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // Go to spec-draft-n-max edit screen
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingSpecDraftNMax);
        assert_eq!(state.input_buffer, "4");

        // Save new val
        state.input_buffer = "8".to_owned();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.spec_draft_n_max, "8");

        // Go to spec-draft-p-min edit screen
        state.dashboard_param_index = DashboardParam::SpecDraftPMin.to_index();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingSpecDraftPMin);
        assert_eq!(state.input_buffer, "0.0");

        // Save new val
        state.input_buffer = "0.85".to_owned();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.spec_draft_p_min, "0.85");
    }

    #[test]
    fn test_handle_key_event_selecting_option() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.toml");

        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.config_path = config_path;
        state.screen = AppScreen::Settings;
        let flash_attn_idx = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|item| item.key == "flash-attn")
            .unwrap();
        state.settings_index = flash_attn_idx;

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Enter key -> opens option list popup
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingGlobalSettingOption);
        assert_eq!(state.option_selector_list.len(), 4);
        assert_eq!(state.option_selector_list[0], "auto");
        assert_eq!(state.option_selector_list[1], "on");

        // 2. Down key -> moves selector to the next item
        let key_down = KeyEvent {
            code: KeyCode::Down,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_down, &tx);
        assert_eq!(state.option_selector_index, 1); // Selected "on"

        // 3. Enter key -> saves standard option and returns to Settings
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert_eq!(
            state
                .global_config
                .get("flash-attn")
                .unwrap()
                .as_str()
                .unwrap(),
            "on"
        );

        // 4. Open option list again
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingGlobalSettingOption);

        // 5. Select "(Custom / Manual...)" (which is the last item: index 3)
        state.option_selector_index = 3;

        // 6. Enter key -> transitions to text entry
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingGlobalSetting);
        assert_eq!(state.input_buffer, "on");
    }

    #[test]
    fn test_handle_key_event_editing_global_settings_manual() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.toml");

        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.config_path = config_path;
        state.screen = AppScreen::EditingGlobalSetting;

        let fitt_idx = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|item| item.key == "fitt")
            .unwrap();
        state.settings_index = fitt_idx;
        state.input_buffer = "2048".to_owned();

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };

        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Settings);

        let saved_val = state
            .global_config
            .get("fitt")
            .and_then(|v| v.as_i64())
            .unwrap();
        assert_eq!(saved_val, 2048);
    }

    #[test]
    fn test_handle_key_event_selecting_mmproj() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.mmproj_list = vec![
            None,
            Some(PathBuf::from("mmproj-1.gguf")),
            Some(PathBuf::from("mmproj-2.gguf")),
        ];
        state.mmproj_index = 0;
        state.screen = AppScreen::Dashboard;

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Enter key -> enters MMProj selection popup
        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = 7; // MMProj
        let key_v = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_v, &tx);
        assert_eq!(state.screen, AppScreen::SelectingMMProj);

        // 2. Down key -> moves selection to index 1
        let key_down = KeyEvent {
            code: KeyCode::Down,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_down, &tx);
        assert_eq!(state.mmproj_index, 1);

        // 3. Enter key -> saves & exits selection popup
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.mmproj_index, 1);

        // 4. Press 'v' again -> enters selection popup
        handle_key_event(&mut state, key_v, &tx);
        assert_eq!(state.screen, AppScreen::SelectingMMProj);
        assert_eq!(state.mmproj_index_backup, 1);

        // 5. Down key -> moves selection to index 2
        handle_key_event(&mut state, key_down, &tx);
        assert_eq!(state.mmproj_index, 2);

        // 6. Esc key -> cancels and resets to index 1
        let key_esc = KeyEvent {
            code: KeyCode::Esc,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_esc, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.mmproj_index, 1);
    }

    #[test]
    fn test_handle_key_event_selecting_draft_model() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.draft_list = vec![None, Some(PathBuf::from("draft-1.gguf"))];
        state.draft_index = 0;
        state.draft_ngl = "".to_owned();
        state.screen = AppScreen::Dashboard;

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Enter key -> enters Draft model selection popup
        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = DashboardParam::DraftModel.to_index(); // Draft Model
        let key_d = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_d, &tx);
        assert_eq!(state.screen, AppScreen::SelectingDraftModel);

        // 2. Down key -> moves selection to index 1
        let key_down = KeyEvent {
            code: KeyCode::Down,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_down, &tx);
        assert_eq!(state.draft_index, 1);

        // 3. Enter key -> saves & exits, sets draft_ngl to "auto" since it is empty
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.draft_index, 1);
        assert_eq!(state.draft_ngl, "auto");

        // 4. Press 'd' again -> enters selection popup
        handle_key_event(&mut state, key_d, &tx);
        assert_eq!(state.screen, AppScreen::SelectingDraftModel);
        assert_eq!(state.draft_index_backup, 1);

        // 5. Down key -> cycles selection back to index 0
        handle_key_event(&mut state, key_down, &tx);
        assert_eq!(state.draft_index, 0);

        // 6. Esc key -> cancels and resets to index 1
        let key_esc = KeyEvent {
            code: KeyCode::Esc,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_esc, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.draft_index, 1);
    }

    #[test]
    fn test_model_config_loading_and_saving() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        // Create a fake model file
        let model_gguf = models_dir.join("test-model-7b.gguf");
        std::fs::write(&model_gguf, b"").unwrap();

        // Create a matching TOML config file
        let model_toml = models_dir.join("test-model-7b.toml");
        let toml_content = r#"
[llama-herd]
total-layers = 32
draft = "test-draft.gguf"

[llama-server-long]
ctx-size = 4096
ngl = "auto"
temp = 0.7
"#;
        std::fs::write(&model_toml, toml_content.as_bytes()).unwrap();

        // Generate the preset INI file first
        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &preset_path, &HashMap::new());

        let presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);
        assert_eq!(presets.len(), 1);

        let mut state = AppState::new(
            presets,
            models_dir.clone(),
            preset_path.clone(),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        // 1. Verify config is loaded automatically on AppState creation/preset selection
        assert_eq!(state.config_file_name, "test-model-7b.toml");
        assert_eq!(state.ctx_str, "4096");
        assert_eq!(state.ngl, "auto");
        assert_eq!(state.temp, "0.7");
        assert_eq!(state.total_layers, Some(32));

        // 2. Modify values in State (simulating the inline editing inputs)
        state.temp = "0.9".to_owned();
        state.ctx_str = "8192".to_owned();
        state.top_p = "0.99".to_owned();
        state.config_file_name = "shared-prefix-config.toml".to_owned();

        // 3. Save config (simulating Enter on ConfirmSaveConfig screen with backup disabled)
        state.save_current_preset_config(false).unwrap();

        // Verify new TOML file is created
        let new_toml = models_dir.join("shared-prefix-config.toml");
        assert!(new_toml.exists());

        // Load new TOML file and check content
        let new_config = llama_herd::config::load_toml_silent(&new_toml);
        let long_opts = new_config
            .get("llama-server-long")
            .unwrap()
            .as_object()
            .unwrap();
        assert_eq!(long_opts.get("temp").unwrap().as_f64().unwrap(), 0.9);
        assert_eq!(long_opts.get("ctx-size").unwrap().as_str().unwrap(), "8k");
        assert_eq!(long_opts.get("top-p").unwrap().as_f64().unwrap(), 0.99);

        // 4. Modify temp and non-1024 ctx_str and save with backup enabled to test backup generation
        state.temp = "0.95".to_owned();
        state.ctx_str = "5000".to_owned();
        state.save_current_preset_config(true).unwrap();

        let updated_config = llama_herd::config::load_toml_silent(&new_toml);
        let updated_long_opts = updated_config
            .get("llama-server-long")
            .unwrap()
            .as_object()
            .unwrap();
        assert_eq!(
            updated_long_opts.get("ctx-size").unwrap().as_i64().unwrap(),
            5000
        );

        // Verify that a backup file with suffix .bak.<timestamp> was created
        let backup_files: Vec<_> = std::fs::read_dir(&models_dir)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with("shared-prefix-config.toml.bak.")
            })
            .collect();
        assert!(!backup_files.is_empty(), "Backup file should be created!");

        // Verify presets were regenerated
        let new_presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);
        assert_eq!(new_presets.len(), 1);
    }

    #[test]
    fn test_resolve_toml_path_prefix_matching() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();

        let model_gguf = models_dir.join("my-awesome-model-13b-q5_k_m.gguf");
        std::fs::write(&model_gguf, b"").unwrap();

        // 1. If no TOML exist, fallback path should be exact matching GGUF stem name with .toml extension
        let path = llama_herd::config::resolve_toml_path(&model_gguf, &models_dir);
        assert_eq!(path, models_dir.join("my-awesome-model-13b-q5_k_m.toml"));

        // 2. If a prefix matching TOML exists, use it
        let shared_toml = models_dir.join("my-awesome-model-13b.toml");
        std::fs::write(&shared_toml, b"").unwrap();

        let path = llama_herd::config::resolve_toml_path(&model_gguf, &models_dir);
        assert_eq!(path, shared_toml);

        // 3. If a more specific exact matching TOML exists, use it instead of prefix
        let exact_toml = models_dir.join("my-awesome-model-13b-q5_k_m.toml");
        std::fs::write(&exact_toml, b"").unwrap();

        let path = llama_herd::config::resolve_toml_path(&model_gguf, &models_dir);
        assert_eq!(path, exact_toml);
    }

    #[test]
    fn test_dashboard_tab_toggle_and_shortcuts() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        assert_eq!(state.dashboard_focus, DashboardFocus::Left);
        assert_eq!(state.dashboard_param_index, 0);

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Tab should toggle to right panel focus
        let key_tab = KeyEvent {
            code: KeyCode::Tab,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_tab, &tx);
        assert_eq!(state.dashboard_focus, DashboardFocus::Right);

        // 2. Down key should increment parameter index when focused on right panel
        let key_down = KeyEvent {
            code: KeyCode::Down,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_down, &tx);
        assert_eq!(state.dashboard_param_index, 1);

        // 3. Tab should toggle back to left panel focus
        handle_key_event(&mut state, key_tab, &tx);
        assert_eq!(state.dashboard_focus, DashboardFocus::Left);

        // 4. F2 key should switch active tab to Settings
        let key_f2 = KeyEvent {
            code: KeyCode::F(2),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_f2, &tx);
        assert_eq!(state.active_tab, 1);
        assert_eq!(state.screen, AppScreen::Settings);
    }

    #[test]
    fn test_config_filename_editing_suggestions() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        // GGUF model
        let model_gguf = models_dir.join("my-model-7b-q4_0.gguf");
        std::fs::write(&model_gguf, b"").unwrap();

        // Similar TOMLs
        let toml1 = models_dir.join("my-model-7b.toml");
        std::fs::write(&toml1, b"").unwrap();
        let toml2 = models_dir.join("my-model-7b-q4_0.toml");
        std::fs::write(&toml2, b"").unwrap();

        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &preset_path, &HashMap::new());
        let presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);

        let mut state = AppState::new(
            presets,
            models_dir.clone(),
            preset_path.clone(),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // Trigger config filename edit screen (index 1 on right pane)
        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = 1; // Target Config File
        let key_f = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_f, &tx);

        assert_eq!(state.screen, AppScreen::EditingConfigFileName);
        // Similar config files should contain our two TOMLs
        assert_eq!(state.similar_config_files.len(), 2);
        assert!(
            state
                .similar_config_files
                .contains(&"my-model-7b.toml".to_owned())
        );
        assert!(
            state
                .similar_config_files
                .contains(&"my-model-7b-q4_0.toml".to_owned())
        );

        // Press Down to cycle selection
        let key_down = KeyEvent {
            code: KeyCode::Down,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_down, &tx);

        assert!(state.similar_config_index.is_some());
        assert!(!state.input_buffer.is_empty());
    }

    #[test]
    fn test_unsaved_changes_preset_change_warning() {
        let mut state = AppState::new(
            vec![
                ("model-1".to_owned(), PathBuf::from("model-1.gguf")),
                ("model-2".to_owned(), PathBuf::from("model-2.gguf")),
            ],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        assert_eq!(state.preset_index, 0);
        assert_eq!(state.dashboard_focus, DashboardFocus::Left);

        // Make parameter change (dirty state)
        state.temp = "0.95".to_owned();
        assert!(state.has_unsaved_changes());

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // Trigger preset selection change Down
        let key_down = KeyEvent {
            code: KeyCode::Down,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_down, &tx);

        // Verify warning screen is active and preset index has not changed yet
        assert_eq!(state.screen, AppScreen::WarnDiscardChanges);
        assert_eq!(state.preset_index, 0);
        assert_eq!(
            state.pending_discard_action,
            Some(llama_herd::tui::app::PendingDiscardAction::SwitchPreset(1))
        );

        // Press 'n' to cancel switching
        let key_n = KeyEvent {
            code: KeyCode::Char('n'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_n, &tx);

        // Verify back to dashboard, preset index still 0
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.preset_index, 0);
        assert_eq!(state.pending_discard_action, None);

        // Trigger down again
        handle_key_event(&mut state, key_down, &tx);
        assert_eq!(state.screen, AppScreen::WarnDiscardChanges);

        // Confirm switch using Enter
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_enter, &tx);

        // Verify preset index successfully switched to 1
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.preset_index, 1);
        assert_eq!(state.pending_discard_action, None);
    }

    #[test]
    fn test_get_models_dir_state_and_stability() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();

        // Initially empty
        let state1 = llama_herd::tui::app::get_models_dir_state(&models_dir).unwrap();
        assert!(state1.files.is_empty());

        // Create a model file
        let gguf_path = models_dir.join("model1.gguf");
        std::fs::write(&gguf_path, b"hello").unwrap();

        let state2 = llama_herd::tui::app::get_models_dir_state(&models_dir).unwrap();
        assert_eq!(state2.files.len(), 1);
        assert_eq!(state2.files[0].0, gguf_path);
        assert_eq!(state2.files[0].2, 5); // size
    }

    #[test]
    fn test_check_models_dir_changes_invalidation() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("/non/existent/path/for/sure"),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        state.check_models_dir_changes();
        assert!(state.models_dir_invalid);
    }

    #[test]
    fn test_check_models_dir_changes_dirty_state() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        let gguf_path = models_dir.join("model1.gguf");
        std::fs::write(&gguf_path, b"test").unwrap();

        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &preset_path, &HashMap::new());
        let presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);

        let mut state = AppState::new(
            presets,
            models_dir.clone(),
            preset_path,
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        // Make state dirty
        state.temp = "0.95".to_owned();
        assert!(state.has_unsaved_changes());

        // Introduce a new file and simulate ticks to settle
        let gguf_path2 = models_dir.join("model2.gguf");
        std::fs::write(&gguf_path2, b"test").unwrap();

        // First check sees the new file, directory is not stable (new file appearing)
        state.check_models_dir_changes();
        assert!(!state.models_dir_changed_dirty);

        // Second check sees file is now stable
        state.check_models_dir_changes();
        assert!(state.models_dir_changed_dirty);

        // Revert dirty state manually
        state.temp = "".to_owned();
        state.check_models_dir_changes();
        assert!(!state.models_dir_changed_dirty);
    }

    #[test]
    fn test_handle_key_event_selecting_log_verbosity() {
        let temp_dir = tempfile::tempdir().unwrap();
        let config_path = temp_dir.path().join("config.toml");

        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.config_path = config_path;
        state.screen = AppScreen::Settings;
        // Find index of log-verbosity in SETTINGS
        let log_verbosity_idx = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|item| item.key == "log-verbosity")
            .unwrap();
        state.settings_index = log_verbosity_idx;

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Enter key -> opens option list popup
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingGlobalSettingOption);
        assert_eq!(state.option_selector_list.len(), 7);
        assert_eq!(state.option_selector_list[0], "0");
        assert_eq!(state.option_selector_list[5], "5");

        // 2. Down key -> moves selector to the next item
        let key_down = KeyEvent {
            code: KeyCode::Down,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_down, &tx);
        assert_eq!(state.option_selector_index, 4); // Selected "4" (since default is "3" at index 3)

        // 3. Enter key -> saves standard option as a Number (4) and returns to Settings
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert_eq!(
            state
                .global_config
                .get("log-verbosity")
                .unwrap()
                .as_i64()
                .unwrap(),
            4
        );
    }

    #[test]
    fn test_mask_sensitive_args() {
        use llama_herd::tui::ui::mask_sensitive_args;

        // 1. Without sensitive args
        let args = vec![
            "llama-server".to_owned(),
            "--model".to_owned(),
            "model.gguf".to_owned(),
        ];
        assert_eq!(
            mask_sensitive_args(&args),
            "llama-server --model model.gguf"
        );

        // 2. With api-key arg
        let args_with_key = vec![
            "llama-server".to_owned(),
            "--api-key".to_owned(),
            "secret-12345".to_owned(),
            "--model".to_owned(),
            "model.gguf".to_owned(),
        ];
        assert_eq!(
            mask_sensitive_args(&args_with_key),
            "llama-server --api-key [MASKED] --model model.gguf"
        );

        // 3. Edgecase: api-key at the end of the argument list without a value
        let args_edge = vec!["llama-server".to_owned(), "--api-key".to_owned()];
        assert_eq!(mask_sensitive_args(&args_edge), "llama-server --api-key");
    }

    #[test]
    fn test_load_settings_from_draft_config_fallbacks() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();

        let model_path = models_dir.join("main.gguf");
        std::fs::write(&model_path, b"main").unwrap();

        let draft_path = models_dir.join("draft.gguf");
        std::fs::write(&draft_path, b"draft").unwrap();

        // Draft config with spec-draft-n-max
        let draft_config_path = models_dir.join("draft.toml");
        std::fs::write(
            &draft_config_path,
            r#"[llama-herd]
total-layers = 4
is-draft-only = true

[llama-server-long]
spec-draft-n-max = 2
spec-draft-p-min = 0.85
spec-type = "draft-eagle3"
"#,
        )
        .unwrap();

        // Main config (no speculative settings overrides)
        let main_config_path = models_dir.join("main.toml");
        std::fs::write(&main_config_path, "").unwrap();

        let preset_path = temp_dir.path().join("models-preset.ini");
        std::fs::write(
            &preset_path,
            r#"[main]
model = main.gguf
model-draft = draft.gguf
gpu-layers-draft = 4
"#,
        )
        .unwrap();
        let presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);

        let mut state = AppState::new(
            presets,
            models_dir.clone(),
            preset_path,
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        // Load the settings
        state.load_current_preset_settings(None);

        assert_eq!(state.spec_draft_n_max, "2");
        assert_eq!(state.spec_draft_p_min, "0.85");
        assert_eq!(state.spec_type, "draft-eagle3");
    }

    #[test]
    fn test_tui_input_validation_temp() {
        let mut state = AppState::new(
            vec![("test".to_owned(), PathBuf::from("test.gguf"))],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.screen = AppScreen::EditingTemp;
        state.input_buffer = "invalid_temp".to_owned();

        let key = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        let _ = handle_key_event(&mut state, key, &tx);

        // Should refuse to close and set validation error
        assert_eq!(state.screen, AppScreen::EditingTemp);
        assert!(state.validation_error.is_some());

        // Typing a char should clear validation error
        let type_key = KeyEvent {
            code: KeyCode::Char('1'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let _ = handle_key_event(&mut state, type_key, &tx);
        assert!(state.validation_error.is_none());
    }

    #[test]
    fn test_f4_keybinding_dispatches_control_signal() {
        use llama_herd::tui::logs::ActiveServer;
        use std::path::Path;

        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // Test 1: When active_server is None
        let key = KeyEvent {
            code: KeyCode::F(4),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let result = handle_key_event(&mut state, key, &tx);
        assert!(!result, "handle_key_event for F4 should return false");

        // Test 2: When active_server is Some
        let params = if cfg!(target_os = "windows") {
            vec![
                "ping".to_owned(),
                "127.0.0.1".to_owned(),
                "-n".to_owned(),
                "10".to_owned(),
            ]
        } else {
            vec!["sleep".to_owned(), "10".to_owned()]
        };

        if let Ok(server) = ActiveServer::spawn(&params, Path::new("."), None, None) {
            state.active_server = Some(server);
            let result = handle_key_event(&mut state, key, &tx);
            assert!(!result, "handle_key_event for F4 should return false");

            {
                let active_server = state.active_server.as_ref().unwrap();
                let raw_hist = active_server.raw_history.lock().unwrap();
                let has_msg = raw_hist
                    .iter()
                    .any(|line| line.contains("[CONTROL] F4 pressed"));
                assert!(has_msg, "raw_history should contain F4 control log line");

                let logs = active_server.logs.lock().unwrap();
                let has_log = logs.iter().any(|l| {
                    l.spans
                        .iter()
                        .any(|s| s.text.contains("[CONTROL] F4 pressed"))
                });
                assert!(has_log, "logs should contain F4 control log line");
            }

            if let Some(ref mut active_server) = state.active_server {
                active_server.kill();
            }
        }
    }

    #[test]
    fn test_autoscroll_toggle_keybinding() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.screen = AppScreen::Logs;
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        state.auto_scroll = true;

        let key_a = KeyEvent {
            code: KeyCode::Char('a'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_a, &tx);
        assert!(!state.auto_scroll);

        let key_cap_a = KeyEvent {
            code: KeyCode::Char('A'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_cap_a, &tx);
        assert!(state.auto_scroll);

        let key_space = KeyEvent {
            code: KeyCode::Char(' '),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_space, &tx);
        assert!(!state.auto_scroll);
    }

    #[test]
    fn test_draw_logs_screen_footer_and_metrics() {
        use llama_herd::tui::logs::ActiveServer;
        use ratatui::{Terminal, backend::TestBackend};
        use std::path::Path;

        let mut state = AppState::new(
            vec![("preset1".to_owned(), PathBuf::from("preset1.gguf"))],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.screen = AppScreen::Logs;

        // 1. Verify wide screen footer text and metrics
        {
            let backend = TestBackend::new(120, 30);
            let mut terminal = Terminal::new(backend).unwrap();

            let params = if cfg!(target_os = "windows") {
                vec![
                    "ping".to_owned(),
                    "127.0.0.1".to_owned(),
                    "-n".to_owned(),
                    "10".to_owned(),
                ]
            } else {
                vec!["sleep".to_owned(), "10".to_owned()]
            };

            if let Ok(server) = ActiveServer::spawn(&params, Path::new("."), None, None) {
                if let Ok(mut m) = server.metrics.lock() {
                    m.status = "HEALTHY".to_owned();
                    m.pid = Some(9999);
                    m.active_model = Some("Qwen-7B.gguf".to_owned());
                    m.active_port = Some(8080);
                    m.ram_usage = Some((4096, 16384));
                    m.vram_usage = Some((8192, 12288));
                }
                state.active_server = Some(server);
            }

            terminal
                .draw(|f| {
                    llama_herd::tui::ui::draw(f, &mut state);
                })
                .unwrap();
            let buffer = terminal.backend().buffer();

            // Check footer line 1 for updated keybindings
            let mut footer_str = String::new();
            for x in 0..120 {
                footer_str.push(buffer[(x, 28)].symbol().chars().next().unwrap_or(' '));
            }
            assert!(
                footer_str.contains("[A/Space] Auto-scroll"),
                "Footer line 1 should contain '[A/Space] Auto-scroll', got: '{}'",
                footer_str
            );
            assert!(
                footer_str.contains("[P] Pause"),
                "Footer line 1 should contain '[P] Pause', got: '{}'",
                footer_str
            );
            assert!(
                footer_str.contains("[W]"),
                "Footer line 1 should contain '[W]', got: '{}'",
                footer_str
            );
            assert!(
                footer_str.contains("[C] Copy"),
                "Footer line 1 should contain '[C] Copy', got: '{}'",
                footer_str
            );
            assert!(
                footer_str.contains("[F4] Cancel"),
                "Footer line 1 should contain '[F4] Cancel', got: '{}'",
                footer_str
            );

            // Verify status panel metrics output in buffer
            let mut buf_text = String::new();
            for y in 0..30 {
                for x in 0..120 {
                    buf_text.push(buffer[(x, y)].symbol().chars().next().unwrap_or(' '));
                }
                buf_text.push('\n');
            }
            assert!(buf_text.contains("HEALTHY"));
            assert!(buf_text.contains("9999"));
            assert!(buf_text.contains("Qwen-7B.gguf"));
            assert!(buf_text.contains("8080"));

            if let Some(ref mut server) = state.active_server {
                server.kill();
            }
        }

        // 2. Verify narrow screen footer text and metrics
        {
            let backend = TestBackend::new(90, 30);
            let mut terminal = Terminal::new(backend).unwrap();

            let params = if cfg!(target_os = "windows") {
                vec![
                    "ping".to_owned(),
                    "127.0.0.1".to_owned(),
                    "-n".to_owned(),
                    "10".to_owned(),
                ]
            } else {
                vec!["sleep".to_owned(), "10".to_owned()]
            };

            if let Ok(server) = ActiveServer::spawn(&params, Path::new("."), None, None) {
                if let Ok(mut m) = server.metrics.lock() {
                    m.status = "RECOVERING".to_owned();
                    m.pid = Some(8888);
                    m.active_model = Some("Llama3-8B.gguf".to_owned());
                    m.active_port = Some(8081);
                }
                state.active_server = Some(server);
            }

            terminal
                .draw(|f| {
                    llama_herd::tui::ui::draw(f, &mut state);
                })
                .unwrap();
            let buffer = terminal.backend().buffer();

            let mut footer_str = String::new();
            for x in 0..90 {
                footer_str.push(buffer[(x, 28)].symbol().chars().next().unwrap_or(' '));
            }
            assert!(footer_str.contains("[A/Space] Auto-scroll"));
            assert!(footer_str.contains("[P] Pause"));
            assert!(footer_str.contains("[W] Wrap"));
            assert!(footer_str.contains("[C] Copy"));
            assert!(footer_str.contains("[F4] Cancel"));

            let mut buf_text = String::new();
            for y in 0..30 {
                for x in 0..90 {
                    buf_text.push(buffer[(x, y)].symbol().chars().next().unwrap_or(' '));
                }
                buf_text.push('\n');
            }
            assert!(buf_text.contains("RECOVERING"));
            assert!(buf_text.contains("8888"));

            if let Some(ref mut server) = state.active_server {
                server.kill();
            }
        }
    }

    #[test]
    fn test_handle_key_event_left_right_variant_cycling() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");
        let model_path = models_dir.join("model1.gguf");

        std::fs::write(
            &preset_path,
            r#"
[model1]
model = model1.gguf

[model1-draft]
model = model1.gguf
model-draft = draft.gguf
"#,
        )
        .unwrap();

        let presets = vec![
            ("model1".to_string(), model_path.clone()),
            ("model1-draft".to_string(), model_path.clone()),
        ];

        let mut state = AppState::new(
            presets,
            models_dir,
            preset_path,
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        assert_eq!(state.grouped_models.len(), 1);
        assert_eq!(state.grouped_models[0].variants.len(), 2);
        assert_eq!(state.grouped_models[0].selected_variant_index, 0);
        assert_eq!(state.preset_index, 0);
        assert_eq!(state.dashboard_focus, DashboardFocus::Left);

        // KeyCode::Right -> cycles to variant 1 (Draft)
        let key_right = KeyEvent {
            code: KeyCode::Right,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_right, &tx);
        assert_eq!(state.grouped_models[0].selected_variant_index, 1);
        assert_eq!(state.preset_index, 1);
        assert_eq!(state.presets[state.preset_index].0, "model1-draft");

        // KeyCode::Left -> cycles back to variant 0 (Base)
        let key_left = KeyEvent {
            code: KeyCode::Left,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_left, &tx);
        assert_eq!(state.grouped_models[0].selected_variant_index, 0);
        assert_eq!(state.preset_index, 0);
        assert_eq!(state.presets[state.preset_index].0, "model1");

        // With unsaved changes, Right triggers WarnDiscardChanges
        state.temp = "0.99".to_string();
        assert!(state.has_unsaved_changes());
        handle_key_event(&mut state, key_right, &tx);
        assert_eq!(state.screen, AppScreen::WarnDiscardChanges);
        assert_eq!(
            state.pending_discard_action,
            Some(llama_herd::tui::app::PendingDiscardAction::SwitchPreset(1))
        );
        assert_eq!(state.preset_index, 0);

        // Discard changes with Enter
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.preset_index, 1);
        assert_eq!(state.grouped_models[0].selected_variant_index, 1);
        assert_eq!(state.selected_model_index, 0);
    }

    #[test]
    fn test_handle_key_event_up_down_model_navigation() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");
        let model1_path = models_dir.join("model1.gguf");
        let model2_path = models_dir.join("model2.gguf");

        std::fs::write(
            &preset_path,
            r#"
[model1]
model = model1.gguf

[model2]
model = model2.gguf
"#,
        )
        .unwrap();

        let presets = vec![
            ("model1".to_string(), model1_path.clone()),
            ("model2".to_string(), model2_path.clone()),
        ];

        let mut state = AppState::new(
            presets,
            models_dir,
            preset_path,
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        assert_eq!(state.grouped_models.len(), 2);
        assert_eq!(state.selected_model_index, 0);
        assert_eq!(state.preset_index, 0);

        // KeyCode::Down -> moves to model 1
        let key_down = KeyEvent {
            code: KeyCode::Down,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_down, &tx);
        assert_eq!(state.selected_model_index, 1);
        assert_eq!(state.preset_index, 1);
        assert_eq!(state.presets[state.preset_index].0, "model2");

        // KeyCode::Up -> moves back to model 0
        let key_up = KeyEvent {
            code: KeyCode::Up,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_up, &tx);
        assert_eq!(state.selected_model_index, 0);
        assert_eq!(state.preset_index, 0);
        assert_eq!(state.presets[state.preset_index].0, "model1");
    }

    #[test]
    fn test_ui_dashboard_renders_left_panel_with_badges() {
        use ratatui::{Terminal, backend::TestBackend};
        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).unwrap();

        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");
        let model1_path = models_dir.join("model1.gguf");
        let model2_path = models_dir.join("model2.gguf");

        std::fs::write(
            &preset_path,
            r#"
[model1]
model = model1.gguf

[model1-draft]
model = model1.gguf
model-draft = draft.gguf

[model2]
model = model2.gguf
"#,
        )
        .unwrap();

        let presets = vec![
            ("model1".to_string(), model1_path.clone()),
            ("model1-draft".to_string(), model1_path.clone()),
            ("model2".to_string(), model2_path.clone()),
        ];

        let mut state = AppState::new(
            presets,
            models_dir,
            preset_path,
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );

        terminal
            .draw(|f| {
                llama_herd::tui::ui::draw(f, &mut state);
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        let mut buffer_text = String::new();
        for y in 0..40 {
            for x in 0..120 {
                buffer_text.push(buffer[(x, y)].symbol().chars().next().unwrap_or(' '));
            }
            buffer_text.push('\n');
        }

        assert!(buffer_text.contains("model1"));
        assert!(buffer_text.contains("[B]"));
        assert!(buffer_text.contains("[D]"));
        assert!(buffer_text.contains("model2"));
    }

    #[test]
    fn test_picking_models_dir_rebuilds_grouped_models() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir_1 = temp_dir.path().join("models1");
        let models_dir_2 = temp_dir.path().join("models2");
        std::fs::create_dir_all(&models_dir_1).unwrap();
        std::fs::create_dir_all(&models_dir_2).unwrap();

        let model1_path = models_dir_1.join("model1.gguf");
        let model2_path = models_dir_2.join("model2.gguf");
        std::fs::write(&model1_path, b"dummy1").unwrap();
        std::fs::write(&model2_path, b"dummy2").unwrap();

        let preset_path = temp_dir.path().join("models-preset.ini");
        let config_path = temp_dir.path().join("config.toml");

        // Generate initial presets for models_dir_1
        let mut global_config = HashMap::new();
        global_config.insert(
            "models-dir".to_string(),
            serde_json::Value::String(models_dir_1.to_string_lossy().to_string()),
        );

        let _ = llama_herd::discovery::generate_presets_ini(
            &models_dir_1,
            &preset_path,
            &global_config,
        );
        let initial_presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);

        let mut state = AppState::new(
            initial_presets,
            models_dir_1.clone(),
            preset_path,
            global_config,
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        state.config_path = config_path;

        // Verify initial state has model1 in grouped_models
        assert_eq!(state.grouped_models.len(), 1);
        assert_eq!(state.grouped_models[0].base_name, "model1");
        assert_eq!(state.grouped_models[0].model_path, model1_path);
        assert!(
            state.grouped_models[0]
                .variants
                .iter()
                .any(|v| v.preset_name == "model1")
        );

        // Simulate opening the directory picker for models_dir_2
        state.screen = AppScreen::PickingModelsDir;
        state.picker = Some(llama_herd::tui::picker::FilePicker::new(
            models_dir_2.clone(),
            llama_herd::tui::picker::PickerMode::Directory,
        ));

        // Press Enter on ".[Select current directory]"
        let key = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        let quit = handle_key_event(&mut state, key, &tx);

        assert!(!quit);
        assert_eq!(state.screen, AppScreen::Settings);
        assert_eq!(state.models_dir, models_dir_2);

        // Verify grouped_models has been rebuilt to reflect model2
        assert_eq!(state.grouped_models.len(), 1);
        assert_eq!(state.grouped_models[0].base_name, "model2");
        assert_eq!(state.grouped_models[0].model_path, model2_path);
        assert!(
            state.grouped_models[0]
                .variants
                .iter()
                .any(|v| v.preset_name == "model2")
        );
    }

    #[test]
    fn test_dashboard_enter_and_esc_focus_switching() {
        let mut state = AppState::new(
            vec![("model1".to_string(), PathBuf::from("model1.gguf"))],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // Initially Left is focused
        assert_eq!(state.dashboard_focus, DashboardFocus::Left);

        // Pressing Enter on Left panel switches focus to Right panel (Parameters)
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.dashboard_focus, DashboardFocus::Right);

        // Pressing Esc on Right panel switches focus back to Left panel (Models)
        let key_esc = KeyEvent {
            code: KeyCode::Esc,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_esc, &tx);
        assert_eq!(state.dashboard_focus, DashboardFocus::Left);
    }

    #[test]
    fn test_handle_key_event_editing_variants() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.variants = "all".to_owned();
        state.original_variants = "all".to_owned();
        assert!(!state.has_unsaved_changes());

        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = 3; // Variants

        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Enter key -> opens SelectingVariants screen
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingVariants);
        state.option_selector_index = state.option_selector_list.len() - 1; // (Custom / Manual...)
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingVariants);
        assert_eq!(state.input_buffer, "all");

        // 2. Type new variants and submit
        state.input_buffer = "base, draft-vision".to_owned();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.variants, "base, draft-vision");
        assert!(state.has_unsaved_changes());
    }

    #[test]
    fn test_save_variants_config_updates_presets_and_badges() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        // Create base model and draft model
        let model_gguf = models_dir.join("my-model.gguf");
        std::fs::write(&model_gguf, b"").unwrap();
        let draft_gguf = models_dir.join("my-model-draft.gguf");
        std::fs::write(&draft_gguf, b"").unwrap();

        // Initial config with draft model
        let model_toml = models_dir.join("my-model.toml");
        let toml_content = r#"
[llama-herd]
draft = "my-model-draft.gguf"
"#;
        std::fs::write(&model_toml, toml_content.as_bytes()).unwrap();

        let draft_toml = models_dir.join("my-model-draft.toml");
        std::fs::write(&draft_toml, b"[llama-herd]\nis-draft = true\n").unwrap();

        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &preset_path, &HashMap::new());
        let presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);
        // Generates my-model + my-model-draft = 2 presets
        assert_eq!(presets.len(), 2);

        let mut state = AppState::new(
            presets,
            models_dir.clone(),
            preset_path.clone(),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        // 1 grouped model: "my-model"
        assert_eq!(state.grouped_models.len(), 1);
        assert_eq!(state.grouped_models[0].base_name, "my-model");
        assert_eq!(state.grouped_models[0].variants.len(), 2);
        assert_eq!(state.variants, "all");

        // Select my-model (index 0)
        state.select_model(0);

        // Restrict variants to only "base"
        state.variants = "base".to_owned();
        assert!(state.has_unsaved_changes());

        // Save config
        state.save_current_preset_config(false).unwrap();
        assert!(!state.has_unsaved_changes());

        // Verify TOML file updated with variants = "base" in [llama-herd]
        let saved_config = llama_herd::config::load_toml_silent(&model_toml);
        let herd = saved_config.get("llama-herd").unwrap().as_object().unwrap();
        assert_eq!(herd.get("variants").unwrap().as_str().unwrap(), "base");

        // Verify presets and grouped models reloaded with only 1 variant for my-model
        assert_eq!(state.presets.len(), 1);
        assert_eq!(state.grouped_models.len(), 1);
        assert_eq!(state.grouped_models[0].variants.len(), 1);
        assert_eq!(
            state.grouped_models[0].variants[0].variant,
            llama_herd::tui::app::ModelVariant::Base
        );
    }

    #[test]
    fn test_save_variants_config_draft_vision_preserves_selection() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        let model_file = models_dir.join("gemma-4-12B-it-heretic.Q8_0.gguf");
        std::fs::write(&model_file, b"gemma content").unwrap();

        let model_toml = models_dir.join("gemma-4-12B-it-heretic.Q8_0.toml");
        std::fs::write(
            &model_toml,
            b"[llama-herd]\ndraft = \"mtp-gemma-4-12b-it-Q8_0.gguf\"\nvariants = \"all\"\n",
        )
        .unwrap();

        let draft_file = models_dir.join("mtp-gemma-4-12b-it-Q8_0.gguf");
        std::fs::write(&draft_file, b"draft content").unwrap();
        let draft_toml = models_dir.join("mtp-gemma-4-12b-it-Q8_0.toml");
        std::fs::write(&draft_toml, b"[llama-herd]\nis-draft = true\n").unwrap();

        let mmproj_file = models_dir.join("gemma-4-12b-it-mmproj-F32.gguf");
        std::fs::write(&mmproj_file, b"mmproj content").unwrap();

        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &preset_path, &HashMap::new());
        let presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);
        // base + vision + draft + draft-vision = 4 presets
        assert_eq!(presets.len(), 4);

        let mut state = AppState::new(
            presets,
            models_dir.clone(),
            preset_path.clone(),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        // Select model 0 (gemma), and cycle to draft-vision variant
        state.select_model(0);
        while {
            let m = &state.grouped_models[0];
            m.variants[m.selected_variant_index].variant
                != llama_herd::tui::app::ModelVariant::DraftVision
        } {
            state.cycle_variant_next();
        }

        // Set variants = "draft-vision" and save
        state.variants = "draft-vision".to_owned();
        state.save_current_preset_config(false).unwrap();

        // After save, the selected variant should be DraftVision, NOT reset to Base or default
        assert_eq!(state.selected_model_index, 0);
        let current_model = &state.grouped_models[0];
        assert_eq!(
            current_model.variants[current_model.selected_variant_index].variant,
            llama_herd::tui::app::ModelVariant::DraftVision
        );
        let current_preset_name = &state.presets[state.preset_index].0;
        assert!(
            current_preset_name.contains("draft-vision"),
            "Expected current preset to contain draft-vision, got: {current_preset_name}"
        );
    }

    #[test]
    fn test_save_variant_preserves_mmproj_when_saving_from_non_vision_variant() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        let model_file = models_dir.join("gemma-4-E2B-it-heretic.Q8_0.gguf");
        std::fs::write(&model_file, b"gemma content").unwrap();

        let model_toml = models_dir.join("gemma-4-E2B-it-heretic.Q8_0.toml");
        std::fs::write(
            &model_toml,
            b"[llama-herd]\nmmproj = \"gemma-4-E2B-it-mmproj-BF16.gguf\"\ndraft = \"mtp-gemma-4-E2B-it-Q8_0.gguf\"\nvariants = \"all\"\n",
        )
        .unwrap();

        let draft_file = models_dir.join("mtp-gemma-4-E2B-it-Q8_0.gguf");
        std::fs::write(&draft_file, b"draft content").unwrap();
        let draft_toml = models_dir.join("mtp-gemma-4-E2B-it-Q8_0.toml");
        std::fs::write(&draft_toml, b"[llama-herd]\nis-draft = true\n").unwrap();

        let mmproj_file = models_dir.join("gemma-4-E2B-it-mmproj-BF16.gguf");
        std::fs::write(&mmproj_file, b"mmproj content").unwrap();

        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &preset_path, &HashMap::new());
        let presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);

        let mut state = AppState::new(
            presets,
            models_dir.clone(),
            preset_path.clone(),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        // Select model 0, and cycle to Draft variant (which does not use vision)
        state.select_model(0);
        while {
            let m = &state.grouped_models[0];
            m.variants[m.selected_variant_index].variant
                != llama_herd::tui::app::ModelVariant::Draft
        } {
            state.cycle_variant_next();
        }

        // Change variants = "draft, draft-vision" and save while on Draft variant
        state.variants = "draft, draft-vision".to_owned();
        state.save_current_preset_config(false).unwrap();

        // Check model_toml: mmproj MUST NOT have been deleted!
        let saved_toml = std::fs::read_to_string(&model_toml).unwrap();
        assert!(
            saved_toml.contains("mmproj = \"gemma-4-E2B-it-mmproj-BF16.gguf\""),
            "Expected mmproj to be preserved in TOML, but TOML content was:\n{saved_toml}"
        );
    }

    #[test]
    fn test_save_variant_preserves_draft_when_saving_from_non_draft_variant() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        let model_file = models_dir.join("gemma-4-E2B-it-heretic.Q8_0.gguf");
        std::fs::write(&model_file, b"gemma content").unwrap();

        let model_toml = models_dir.join("gemma-4-E2B-it-heretic.Q8_0.toml");
        std::fs::write(
            &model_toml,
            b"[llama-herd]\nmmproj = \"gemma-4-E2B-it-mmproj-BF16.gguf\"\ndraft = \"mtp-gemma-4-E2B-it-Q8_0.gguf\"\nvariants = \"all\"\n",
        )
        .unwrap();

        let draft_file = models_dir.join("mtp-gemma-4-E2B-it-Q8_0.gguf");
        std::fs::write(&draft_file, b"draft content").unwrap();
        let draft_toml = models_dir.join("mtp-gemma-4-E2B-it-Q8_0.toml");
        std::fs::write(&draft_toml, b"[llama-herd]\nis-draft = true\n").unwrap();

        let mmproj_file = models_dir.join("gemma-4-E2B-it-mmproj-BF16.gguf");
        std::fs::write(&mmproj_file, b"mmproj content").unwrap();

        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &preset_path, &HashMap::new());
        let presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);

        let mut state = AppState::new(
            presets,
            models_dir.clone(),
            preset_path.clone(),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        // Select model 0, and cycle to Vision variant (which does not use draft)
        state.select_model(0);
        while {
            let m = &state.grouped_models[0];
            m.variants[m.selected_variant_index].variant
                != llama_herd::tui::app::ModelVariant::Vision
        } {
            state.cycle_variant_next();
        }

        // Change variants = "vision, draft-vision" and save while on Vision variant
        state.variants = "vision, draft-vision".to_owned();
        state.save_current_preset_config(false).unwrap();

        // Check model_toml: draft MUST NOT have been deleted!
        let saved_toml = std::fs::read_to_string(&model_toml).unwrap();
        assert!(
            saved_toml.contains("draft = \"mtp-gemma-4-E2B-it-Q8_0.gguf\""),
            "Expected draft to be preserved in TOML, but TOML content was:\n{saved_toml}"
        );
    }

    #[test]
    fn test_dashboard_param_navigation() {
        let mut state = AppState::new(
            vec![("test-preset".to_owned(), PathBuf::from("test-model.gguf"))],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );

        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = 0;

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let key_up = KeyEvent {
            code: KeyCode::Up,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let key_down = KeyEvent {
            code: KeyCode::Down,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let key_esc = KeyEvent {
            code: KeyCode::Esc,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };

        // 1. Up from 0 wraps to last parameter (COUNT - 1)
        handle_key_event(&mut state, key_up, &tx);
        assert_eq!(state.dashboard_param_index, DashboardParam::COUNT - 1);

        // 2. Down from last parameter wraps to 0
        handle_key_event(&mut state, key_down, &tx);
        assert_eq!(state.dashboard_param_index, 0);

        // 3. Enter on index 0 opens EditingCustomName
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingCustomName);

        // Edit custom name and submit
        state.input_buffer = "My Custom Preset".to_owned();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.current_custom_name(), "My Custom Preset");
        assert!(state.has_unsaved_changes());

        // 4. Index 1 opens EditingConfigFileName
        state.dashboard_param_index = 1;
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingConfigFileName);
        handle_key_event(&mut state, key_esc, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);

        // 5. Index 2 opens EditingTotalLayers
        state.dashboard_param_index = 2;
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingTotalLayers);
        handle_key_event(&mut state, key_esc, &tx);

        // 6. Index 3 opens SelectingVariants
        state.dashboard_param_index = 3;
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingVariants);
        handle_key_event(&mut state, key_esc, &tx);

        // 7. Index 5 opens SelectingCtx and selecting "32768 (32k)" sets ctx_str="32k", ctx=32768
        state.dashboard_param_index = 5;
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingCtx);
        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == "32768 (32k)")
            .unwrap();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.ctx_str, "32k");
        assert_eq!(state.ctx, 32768);

        // 8. MmprojDevice, NCpuMoe, and MoeCacheMib
        state.dashboard_param_index = DashboardParam::MmprojDevice.to_index();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingMmprojDevice);
        handle_key_event(&mut state, key_esc, &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);

        state.dashboard_param_index = DashboardParam::NCpuMoe.to_index();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingNCpuMoe);
        state.input_buffer = "12".to_owned();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.n_cpu_moe, "12");

        state.dashboard_param_index = DashboardParam::MoeCacheMib.to_index();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingMoeCacheMib);
        state.input_buffer = "2048".to_owned();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.moe_cache_mib, "2048");

        // 9. ReasoningEffort and ReasoningPreserve
        state.dashboard_param_index = DashboardParam::ReasoningEffort.to_index();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingReasoningEffort);
        handle_key_event(&mut state, key_down, &tx);
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.reasoning_effort, "default");

        state.dashboard_param_index = DashboardParam::ReasoningPreserve.to_index();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingReasoningPreserve);
        handle_key_event(&mut state, key_down, &tx);
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.reasoning_preserve, "true");

        // 10. SpecDraftNUbatch and SpecDraftSampling
        state.dashboard_param_index = DashboardParam::SpecDraftNUbatch.to_index();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingSpecDraftNUbatch);
        state.input_buffer = "16".to_owned();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.spec_draft_n_ubatch, "16");

        state.dashboard_param_index = DashboardParam::SpecDraftSampling.to_index();
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingSpecDraftSampling);
        handle_key_event(&mut state, key_down, &tx);
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.spec_draft_sampling, "greedy");
    }

    #[test]
    fn test_h_key_toggles_show_hidden_in_left_panel() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.dashboard_focus = DashboardFocus::Left;
        assert!(!state.show_hidden);

        let key_h = KeyEvent {
            code: KeyCode::Char('h'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        handle_key_event(&mut state, key_h, &tx);
        assert!(state.show_hidden);

        let key_upper_h = KeyEvent {
            code: KeyCode::Char('H'),
            modifiers: KeyModifiers::SHIFT,
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_upper_h, &tx);
        assert!(!state.show_hidden);

        // Right panel focus should NOT toggle show_hidden
        state.dashboard_focus = DashboardFocus::Right;
        handle_key_event(&mut state, key_h, &tx);
        assert!(!state.show_hidden);
    }

    #[test]
    fn test_hidden_param_toggle_at_index_4() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = 4;
        state.hidden = false;
        state.original_hidden = false;
        assert!(!state.has_unsaved_changes());

        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // Enter toggles hidden to true
        handle_key_event(&mut state, key_enter, &tx);
        assert!(state.hidden);
        assert!(state.has_unsaved_changes());

        // Space toggles hidden back to false
        let key_space = KeyEvent {
            code: KeyCode::Char(' '),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_space, &tx);
        assert!(!state.hidden);
        assert!(!state.has_unsaved_changes());
    }

    #[test]
    fn test_f5_launch_guard_blocks_hidden_model() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        let mut state = AppState::new(
            vec![(
                "hidden-model".to_owned(),
                PathBuf::from("hidden-model.gguf"),
            )],
            models_dir,
            preset_path,
            HashMap::new(),
            PathBuf::from("llama-server.exe"),
            Theme::default(),
        );
        // Case A: state.hidden is true
        state.hidden = true;
        assert!(state.active_server.is_none());

        let key_f5 = KeyEvent {
            code: KeyCode::F(5),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        let handled = handle_key_event(&mut state, key_f5, &tx);
        assert!(!handled);
        assert!(state.active_server.is_none());

        // Case B: selected model in grouped_models has is_hidden = true
        state.hidden = false;
        if !state.grouped_models.is_empty() {
            state.grouped_models[state.selected_model_index].is_hidden = true;
        }
        let handled = handle_key_event(&mut state, key_f5, &tx);
        assert!(!handled);
        assert!(state.active_server.is_none());
    }

    #[test]
    fn test_ui_renders_hidden_model_badge_and_param_row() {
        use ratatui::{Terminal, backend::TestBackend};
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        let model1_path = models_dir.join("model-visible.gguf");
        let model2_path = models_dir.join("model-hidden.gguf");
        std::fs::write(&model1_path, b"").unwrap();
        std::fs::write(&model2_path, b"").unwrap();

        let hidden_toml = models_dir.join("model-hidden.toml");
        std::fs::write(&hidden_toml, b"[llama-herd]\nhidden = true\n").unwrap();

        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &preset_path, &HashMap::new());
        let presets = llama_herd::discovery::discover_presets_from_ini(&preset_path);

        let mut state = AppState::new(
            presets,
            models_dir,
            preset_path,
            HashMap::new(),
            PathBuf::from("llama-server.exe"),
            Theme::default(),
        );
        state.screen = AppScreen::Dashboard;
        state.show_hidden = true;
        state.rebuild_grouped_models();

        let backend = TestBackend::new(140, 40);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| {
                llama_herd::tui::ui::draw(f, &mut state);
            })
            .unwrap();

        let buffer = terminal.backend().buffer();
        let mut full_text = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                full_text.push(buffer[(x, y)].symbol().chars().next().unwrap_or(' '));
            }
            full_text.push('\n');
        }

        assert!(
            full_text.contains("[H]"),
            "Buffer should contain [H] badge for hidden model"
        );
        assert!(
            full_text.contains("Hidden"),
            "Buffer should contain Hidden parameter row"
        );
        assert!(
            full_text.contains("(H: Hide Hidden)"),
            "Buffer should contain (H: Hide Hidden) in left panel title when focused and show_hidden is true"
        );

        // Case 2: Left panel focused, show_hidden = false
        state.show_hidden = false;
        terminal
            .draw(|f| {
                llama_herd::tui::ui::draw(f, &mut state);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let mut text_case2 = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                text_case2.push(buffer[(x, y)].symbol().chars().next().unwrap_or(' '));
            }
            text_case2.push('\n');
        }
        assert!(
            text_case2.contains("(H: Show Hidden)"),
            "Buffer should contain (H: Show Hidden) when focused and show_hidden is false"
        );

        // Case 3: Right panel focused (unfocused left), show_hidden = false
        state.dashboard_focus = DashboardFocus::Right;
        terminal
            .draw(|f| {
                llama_herd::tui::ui::draw(f, &mut state);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let mut text_case3 = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                text_case3.push(buffer[(x, y)].symbol().chars().next().unwrap_or(' '));
            }
            text_case3.push('\n');
        }
        assert!(
            text_case3.contains("Models (Tab/Esc: Focus)"),
            "Buffer should contain Models (Tab/Esc: Focus) when unfocused and show_hidden is false"
        );

        // Case 4: Right panel focused (unfocused left), show_hidden = true
        state.show_hidden = true;
        terminal
            .draw(|f| {
                llama_herd::tui::ui::draw(f, &mut state);
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let mut text_case4 = String::new();
        for y in 0..buffer.area.height {
            for x in 0..buffer.area.width {
                text_case4.push(buffer[(x, y)].symbol().chars().next().unwrap_or(' '));
            }
            text_case4.push('\n');
        }
        assert!(
            text_case4.contains("Models [All incl. Hidden] (Tab/Esc: Focus)"),
            "Buffer should contain Models [All incl. Hidden] (Tab/Esc: Focus) when unfocused and show_hidden is true"
        );
    }

    #[test]
    fn test_f5_launch_passes_effective_model_alias() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        let model_file = models_dir.join("my-cool-model.gguf");
        std::fs::write(&model_file, b"").unwrap();

        std::fs::write(
            &preset_path,
            r#"
[my-cool-model]
model = my-cool-model.gguf
"#,
        )
        .unwrap();

        #[cfg(windows)]
        let dummy_exe = PathBuf::from("whoami.exe");
        #[cfg(not(windows))]
        let dummy_exe = PathBuf::from("/bin/true");

        let mut state = AppState::new(
            vec![("my-cool-model".to_owned(), model_file)],
            models_dir,
            preset_path,
            HashMap::new(),
            dummy_exe,
            Theme::default(),
        );

        let key_f5 = KeyEvent {
            code: KeyCode::F(5),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Without custom name: passes auto-generated alias
        handle_key_event(&mut state, key_f5, &tx);
        let alias_pos = state
            .last_launch_args
            .iter()
            .position(|r| r == "--alias")
            .expect("--alias must be present in launch args");
        assert_eq!(state.last_launch_args[alias_pos + 1], "my-cool-model");

        // 2. With custom name: passes custom name as alias
        state.screen = AppScreen::Dashboard;
        state.set_current_custom_name("My Super Custom Name".to_string());
        handle_key_event(&mut state, key_f5, &tx);
        let alias_pos2 = state
            .last_launch_args
            .iter()
            .position(|r| r == "--alias")
            .expect("--alias must be present in launch args");
        assert_eq!(
            state.last_launch_args[alias_pos2 + 1],
            "My Super Custom Name"
        );
        state.stop_active_server();
    }

    #[test]
    fn test_dspark_draft_sidecar_and_new_reasoning_params() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");

        let main_model = models_dir.join("Qwen3-8B-Q4_K_M.gguf");
        let dspark_draft = models_dir.join("dspark-Qwen3-8B-LiliCorr-Q8_0.gguf");
        std::fs::write(&main_model, b"").unwrap();
        std::fs::write(&dspark_draft, b"").unwrap();

        let main_toml = models_dir.join("Qwen3-8B-Q4_K_M.toml");
        std::fs::write(
            &main_toml,
            r#"
[llama-server-long]
reasoning-effort = "high"
reasoning-preserve = true
"#,
        )
        .unwrap();

        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &preset_path, &HashMap::new());
        let ini_content = std::fs::read_to_string(&preset_path).unwrap();
        assert!(ini_content.contains("model-draft = "));
        assert!(ini_content.contains("dspark-Qwen3-8B-LiliCorr-Q8_0.gguf"));
        assert!(ini_content.contains("spec-type = draft-dspark"));
        assert!(ini_content.contains("reasoning-effort = high"));
        assert!(ini_content.contains("reasoning-preserve = true"));

        let mut global_config = HashMap::new();
        global_config.insert(
            "models-memory-margin".to_owned(),
            serde_json::Value::Number(1024.into()),
        );
        let router_args = llama_herd::launcher::build_router_launch_parameters(
            &models_dir,
            &preset_path,
            &global_config,
            9931,
        );
        let mm_pos = router_args
            .iter()
            .position(|a| a == "--models-memory-margin")
            .expect("--models-memory-margin must be present");
        assert_eq!(router_args[mm_pos + 1], "1024");
    }

    #[test]
    fn test_interactive_theme_preset_selection_and_transparency_toggle() {
        use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers};
        use ratatui::style::Color;

        let temp_dir = tempfile::tempdir().unwrap();
        let config_file = temp_dir.path().join("config.toml");

        let mut state = AppState::new(
            vec![],
            temp_dir.path().to_path_buf(),
            temp_dir.path().join("models-preset.ini"),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.config_path = config_file;
        state.screen = AppScreen::Settings;

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Locate "theme" in SETTINGS
        let theme_setting_idx = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|s| s.key == "theme")
            .expect("theme setting must exist");
        state.settings_index = theme_setting_idx;

        // 2. Press Enter to open theme selection popup
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingGlobalSettingOption);
        assert!(
            state
                .option_selector_list
                .contains(&"Gruvbox Dark".to_owned())
        );

        // 3. Select "Gruvbox Dark" and press Enter
        let gruvbox_opt_idx = state
            .option_selector_list
            .iter()
            .position(|opt| opt == "Gruvbox Dark")
            .expect("Gruvbox Dark option must exist");
        state.option_selector_index = gruvbox_opt_idx;
        handle_key_event(&mut state, key_enter, &tx);

        assert_eq!(state.screen, AppScreen::Settings);
        assert_eq!(
            state.theme_preset,
            llama_herd::tui::theme::ThemePreset::GruvboxDark
        );
        assert_eq!(state.theme.bg, Color::Rgb(0x28, 0x28, 0x28));
        assert_eq!(
            state.global_config.get("theme").unwrap().as_str().unwrap(),
            "gruvbox-dark"
        );

        // 4. Locate "theme-transparent" in SETTINGS
        let trans_setting_idx = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|s| s.key == "theme-transparent")
            .expect("theme-transparent setting must exist");
        state.settings_index = trans_setting_idx;

        // 5. Press Space to toggle transparent background ON
        let key_space = KeyEvent {
            code: KeyCode::Char(' '),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_space, &tx);
        assert!(state.theme_transparent);
        assert_eq!(state.theme.bg, Color::Reset);
        assert_eq!(
            state
                .global_config
                .get("theme-transparent")
                .unwrap()
                .as_bool()
                .unwrap(),
            true
        );

        // 6. Press Space again to toggle OFF -> restores authentic Gruvbox dark background
        handle_key_event(&mut state, key_space, &tx);
        assert!(!state.theme_transparent);
        assert_eq!(state.theme.bg, Color::Rgb(0x28, 0x28, 0x28));

        // 7. Press Enter on theme-transparent -> toggles ON again
        handle_key_event(&mut state, key_enter, &tx);
        assert!(state.theme_transparent);
        assert_eq!(state.theme.bg, Color::Reset);
    }

    #[test]
    fn test_f7_dispatches_background_router_reload_using_server_config_snapshot() {
        use llama_herd::tui::logs::{ActiveServer, MAX_LOGS, SupervisorConfig, push_log_line};
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let dir = tempfile::tempdir().expect("tempdir");
        let models_dir = dir.path().join("models");
        std::fs::create_dir_all(&models_dir).expect("create models dir");
        let model_path = models_dir.join("test.gguf");
        std::fs::write(&model_path, b"gguf").expect("write model");
        let preset_path = dir.path().join("models-preset.ini");

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock router");
        let port = listener.local_addr().expect("addr").port();
        let server_handle = std::thread::spawn(move || {
            loop {
                let (mut stream, _) = listener.accept().expect("accept connection");
                let mut buf = [0_u8; 2048];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                if req.starts_with("GET /models?reload=true ") {
                    stream
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                        )
                        .expect("write");
                    let _ = stream.flush();
                    let _ = stream.shutdown(std::net::Shutdown::Write);
                    return req;
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"status\":\"ok\"}",
                );
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Write);
            }
        });

        let mut launch_global_config = HashMap::new();
        launch_global_config.insert(
            "llama-server-long".to_owned(),
            serde_json::json!({
                "host": "0.0.0.0",
                "port": port,
                "api-key": "launch-key"
            }),
        );

        let mut state = AppState::new(
            vec![("test".to_owned(), model_path)],
            models_dir.clone(),
            preset_path.clone(),
            launch_global_config.clone(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        let generated_ini = llama_herd::discovery::generate_presets_ini(
            &models_dir,
            &preset_path,
            &state.global_config,
        )
        .expect("generate ini");
        let router_args = llama_herd::launcher::build_router_launch_parameters(
            &state.server_exe,
            &generated_ini,
            &state.global_config,
            port,
        );

        let sleep_params = if cfg!(target_os = "windows") {
            vec![
                "ping".to_owned(),
                "127.0.0.1".to_owned(),
                "-n".to_owned(),
                "10".to_owned(),
            ]
        } else {
            vec!["sleep".to_owned(), "10".to_owned()]
        };
        let mut sup_cfg =
            SupervisorConfig::from_launch(sleep_params, models_dir, None, &launch_global_config);
        sup_cfg.port = port;
        sup_cfg.api_key = Some("snapshot-key".to_owned());

        let server = ActiveServer::spawn_supervised(sup_cfg, None).expect("spawn");
        // Verify push_log_line enforces MAX_LOGS cap cleanly
        for i in 0..(MAX_LOGS + 10) {
            push_log_line(&server.raw_history, &server.logs, format!("line-{i}"));
        }
        assert_eq!(server.raw_history.lock().unwrap().len(), MAX_LOGS);
        assert_eq!(server.logs.lock().unwrap().len(), MAX_LOGS);

        state.last_launch_args = router_args;
        state.is_router_mode = true;
        state.router_sync_state = llama_herd::tui::RouterSyncState::NeedsRestart;
        state.active_server = Some(server);

        let (tx, rx) = std::sync::mpsc::channel::<TuiEvent>();
        let f7 = KeyEvent {
            code: KeyCode::F(7),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        assert!(!handle_key_event(&mut state, f7, &tx));

        let mut got_reload_event = false;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while std::time::Instant::now() < deadline {
            if let Ok(ev) = rx.recv_timeout(std::time::Duration::from_millis(100))
                && let TuiEvent::RouterReloadFinished {
                    ok,
                    message,
                    fallback_restart,
                } = ev
            {
                assert!(ok, "Expected RouterReloadFinished ok=true, got: {message}");
                assert!(!fallback_restart);
                got_reload_event = true;
                break;
            }
        }
        assert!(got_reload_event, "Expected TuiEvent::RouterReloadFinished");

        let raw_req = server_handle.join().expect("join");
        let lower = raw_req.to_ascii_lowercase();
        assert!(raw_req.contains("GET /models?reload=true HTTP/1.1"));
        assert!(lower.contains("authorization: bearer snapshot-key"));

        if let Some(ref mut srv) = state.active_server {
            srv.kill();
        }
    }

    #[test]
    fn test_confirm_save_diff_tracks_all_missing_fields_and_blocks_path_traversal() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.dry_multiplier = "0.8".to_owned();
        state.dry_base = "1.75".to_owned();
        state.dry_allowed_length = "2".to_owned();
        state.dry_penalty_last_n = "-1".to_owned();
        state.dry_sequence_breaker = "[\"\\n\"]".to_owned();
        state.spec_type = "ngram-simple".to_owned();
        state.spec_draft_n_max = "8".to_owned();
        state.spec_draft_p_min = "0.5".to_owned();
        state.hidden = true;
        state
            .custom_names
            .insert("base".to_owned(), "Renamed".to_owned());

        let changes = state.collect_unsaved_changes();
        let labels: Vec<&str> = changes.iter().map(|c| c.label.as_str()).collect();
        assert!(labels.contains(&"DRY Multiplier"));
        assert!(labels.contains(&"DRY Base"));
        assert!(labels.contains(&"DRY Allowed Length"));
        assert!(labels.contains(&"DRY Penalty Last N"));
        assert!(labels.contains(&"DRY Seq Breaker"));
        assert!(labels.contains(&"Speculative Type"));
        assert!(labels.contains(&"Spec Draft N Max"));
        assert!(labels.contains(&"Spec Draft P Min"));
        assert!(labels.contains(&"Hidden"));
        assert!(labels.contains(&"Custom Name"));
        assert!(state.has_unsaved_changes());

        assert!(
            llama_herd::tui::app::preset_io::sanitize_config_filename("../../etc/passwd").is_err()
        );
        assert!(llama_herd::tui::app::preset_io::sanitize_config_filename("foo/bar.toml").is_err());
        assert!(
            llama_herd::tui::app::preset_io::sanitize_config_filename("foo\\bar.toml").is_err()
        );
        assert!(llama_herd::tui::app::preset_io::sanitize_config_filename(".hidden.toml").is_err());
        assert!(llama_herd::tui::app::preset_io::sanitize_config_filename("..").is_err());
        assert!(llama_herd::tui::app::preset_io::sanitize_config_filename("   ").is_err());
        assert_eq!(
            llama_herd::tui::app::preset_io::sanitize_config_filename("model.toml").expect("ok"),
            "model.toml"
        );
        assert_eq!(
            llama_herd::tui::app::preset_io::sanitize_config_filename("model").expect("ok"),
            "model.toml"
        );
        assert_eq!(
            llama_herd::tui::app::preset_io::resolve_sanitized_config_filename("", "fallback")
                .expect("ok"),
            "fallback.toml"
        );

        state.config_file_name = "../escape.toml".to_owned();
        assert!(state.save_current_preset_config(false).is_err());
    }

    #[test]
    fn test_global_f2_ignored_inside_editing_modal() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.screen = AppScreen::EditingCustomName;
        let f2 = KeyEvent {
            code: KeyCode::F(2),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        handle_key_event(&mut state, f2, &tx);
        assert_eq!(state.screen, AppScreen::EditingCustomName);

        state.screen = AppScreen::ConfirmSaveConfig;
        let f1 = KeyEvent {
            code: KeyCode::F(1),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, f1, &tx);
        assert_eq!(state.screen, AppScreen::ConfirmSaveConfig);

        state.screen = AppScreen::WarnDiscardChanges;
        let f3 = KeyEvent {
            code: KeyCode::F(3),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, f3, &tx);
        assert_eq!(state.screen, AppScreen::WarnDiscardChanges);
    }

    #[test]
    fn test_ctrl_s_sets_needs_restart_when_router_active() {
        let dir = tempfile::tempdir().expect("tempdir");
        let model = dir.path().join("demo.gguf");
        std::fs::write(&model, b"GGUF").expect("gguf");
        let ini_path = dir.path().join("models-preset.ini");
        let mut state = AppState::new(
            vec![("demo".to_owned(), model)],
            dir.path().to_path_buf(),
            ini_path,
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        state.is_router_mode = true;
        state.temp = "0.65".to_owned();
        assert!(state.save_current_preset_config(false).is_ok());
        state.mark_router_dirty_if_active_for_test(true);
        assert_eq!(
            state.router_sync_state,
            llama_herd::tui::app::RouterSyncState::NeedsRestart
        );
    }

    #[test]
    fn test_quit_and_toggle_hidden_guard_unsaved_changes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let models_dir = dir.path().to_path_buf();
        let m1 = models_dir.join("visible.gguf");
        let m2 = models_dir.join("secret.gguf");
        std::fs::write(&m1, b"GGUF").expect("m1");
        std::fs::write(&m2, b"GGUF").expect("m2");
        std::fs::write(
            models_dir.join("secret.toml"),
            b"[llama-herd]\nhidden = true\n",
        )
        .expect("toml");
        let ini_path = models_dir.join("models-preset.ini");
        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &ini_path, &HashMap::new())
                .expect("ini");
        let presets = llama_herd::discovery::discover_presets_from_ini(&ini_path);
        let mut state = AppState::new(
            presets,
            models_dir,
            ini_path,
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // Dirty state: 'H' opens WarnDiscardChanges instead of toggling immediately
        state.temp = "0.77".to_owned();
        let key_h = KeyEvent {
            code: KeyCode::Char('h'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        assert!(!handle_key_event(&mut state, key_h, &tx));
        assert_eq!(state.screen, AppScreen::WarnDiscardChanges);
        assert_eq!(
            state.pending_discard_action,
            Some(llama_herd::tui::app::PendingDiscardAction::ToggleShowHidden)
        );
        assert!(!state.show_hidden);

        // Confirm discard with 'y'
        let key_y = KeyEvent {
            code: KeyCode::Char('y'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        assert!(!handle_key_event(&mut state, key_y, &tx));
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert!(state.show_hidden);
        assert!(!state.has_unsaved_changes());

        // Hidden model has preset_index == None
        let hidden_model = state
            .grouped_models
            .iter()
            .find(|m| m.is_hidden)
            .expect("hidden model present");
        assert_eq!(hidden_model.variants[0].preset_index, None);

        // Dirty state: 'q' opens WarnDiscardChanges with QuitApp instead of exiting
        state.temp = "0.88".to_owned();
        let key_q = KeyEvent {
            code: KeyCode::Char('q'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        assert!(!handle_key_event(&mut state, key_q, &tx));
        assert_eq!(state.screen, AppScreen::WarnDiscardChanges);
        assert_eq!(
            state.pending_discard_action,
            Some(llama_herd::tui::app::PendingDiscardAction::QuitApp)
        );

        // Cancel with 'n' stays in Dashboard
        let key_n = KeyEvent {
            code: KeyCode::Char('n'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        assert!(!handle_key_event(&mut state, key_n, &tx));
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert!(state.has_unsaved_changes());

        // Press 'q' then confirm with Enter -> returns true (quits)
        assert!(!handle_key_event(&mut state, key_q, &tx));
        let key_enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        assert!(handle_key_event(&mut state, key_enter, &tx));
    }

    #[test]
    fn test_save_mmproj_none_and_preserve_spec_keys_on_base_variant() {
        let dir = tempfile::tempdir().expect("tempdir");
        let models_dir = dir.path().to_path_buf();
        let model = models_dir.join("llama-model.gguf");
        let mmproj = models_dir.join("llama-model-mmproj-BF16.gguf");
        std::fs::write(&model, b"GGUF").expect("model");
        std::fs::write(&mmproj, b"GGUF").expect("mmproj");
        let model_toml = models_dir.join("llama-model.toml");
        std::fs::write(
            &model_toml,
            "[llama-herd]\nvariants = \"all\"\n\n[llama-server-long]\nspec-type = \"ngram-simple\"\nspec-draft-n-max = 8\nspec-extra = \"keep\"\n",
        )
        .expect("toml");

        let ini_path = models_dir.join("models-preset.ini");
        let _ =
            llama_herd::discovery::generate_presets_ini(&models_dir, &ini_path, &HashMap::new())
                .expect("ini");
        let presets = llama_herd::discovery::discover_presets_from_ini(&ini_path);
        let mut state = AppState::new(
            presets,
            models_dir,
            ini_path,
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );

        // Saving on [B] variant preserves spec-* keys
        state.temp = "0.75".to_owned();
        state.save_current_preset_config(false).expect("save base");
        let saved_toml = std::fs::read_to_string(&model_toml).expect("read toml");
        assert!(
            saved_toml.contains("spec-type = \"ngram-simple\""),
            "spec-type should be preserved:\n{saved_toml}"
        );
        assert!(
            saved_toml.contains("spec-draft-n-max = 8"),
            "spec-draft-n-max should be preserved:\n{saved_toml}"
        );
        assert!(
            saved_toml.contains("spec-extra = \"keep\""),
            "unrelated spec-* key should be preserved:\n{saved_toml}"
        );

        // Cycle to [V] variant and clear mmproj -> writes explicit mmproj = "none"
        while state.current_variant_key() != "vision" {
            state.cycle_variant_next();
        }
        assert!(state.mmproj_index > 0);
        state.mmproj_index = 0;
        state
            .save_current_preset_config(false)
            .expect("save vision");
        let saved_after = std::fs::read_to_string(&model_toml).expect("read toml after");
        assert!(
            saved_after.contains("mmproj = \"none\""),
            "clearing mmproj must write explicit mmproj = \"none\":\n{saved_after}"
        );
    }

    #[test]
    fn test_logs_view_stop_clears_router_mode_and_quit_guards_unsaved() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        state.screen = AppScreen::Logs;
        state.active_tab = 2;
        state.is_router_mode = true;
        state.router_sync_state = llama_herd::tui::app::RouterSyncState::NeedsRestart;

        let key_s = KeyEvent {
            code: KeyCode::Char('s'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        assert!(!handle_key_event(&mut state, key_s, &tx));
        assert!(!state.is_router_mode);
        assert_eq!(
            state.router_sync_state,
            llama_herd::tui::app::RouterSyncState::Synced
        );
        assert_eq!(state.screen, AppScreen::Dashboard);

        // Returning to Logs with unsaved changes: 'q' opens WarnDiscardChanges
        state.screen = AppScreen::Logs;
        state.active_tab = 2;
        state.temp = "0.55".to_owned();
        let key_q = KeyEvent {
            code: KeyCode::Char('q'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        assert!(!handle_key_event(&mut state, key_q, &tx));
        assert_eq!(state.screen, AppScreen::WarnDiscardChanges);
        assert_eq!(
            state.pending_discard_action,
            Some(llama_herd::tui::app::PendingDiscardAction::QuitApp)
        );
    }

    #[test]
    fn test_confirm_save_modal_renders_33_param_diffs_and_single_toml_suffix() {
        use ratatui::{Terminal, backend::TestBackend};
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.config_file_name = "demo.toml".to_owned();
        state.original_config_file_name = "demo.toml".to_owned();
        state.dry_multiplier = "0.8".to_owned();
        state.spec_type = "ngram-simple".to_owned();
        state.screen = AppScreen::ConfirmSaveConfig;

        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).expect("term");
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw");
        let buf_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(buf_text.contains("DRY Multiplier"));
        assert!(buf_text.contains("Speculative Type"));
        assert!(buf_text.contains("demo.toml"));
        assert!(!buf_text.contains("demo.toml.toml"));
    }

    #[test]
    fn test_editing_config_filename_rejects_traversal_and_settings_models_dir_guards_unsaved() {
        let dir = tempfile::tempdir().expect("tempdir");
        let gguf = dir.path().join("m1.gguf");
        std::fs::write(&gguf, b"gguf").expect("write gguf");
        let mut state = AppState::new(
            vec![("m1".to_owned(), gguf)],
            dir.path().to_path_buf(),
            dir.path().join("models-preset.ini"),
            HashMap::new(),
            dir.path().join("settings.toml"),
            Theme::default(),
        );
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. EditingConfigFileName blocks traversal on Enter
        state.screen = AppScreen::EditingConfigFileName;
        state.input_buffer = "../evil.toml".to_owned();
        let enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, enter, &tx);
        assert_eq!(state.screen, AppScreen::EditingConfigFileName);
        assert!(state.validation_error.is_some());

        // 2. Settings models-dir Enter with unsaved changes opens WarnDiscardChanges
        state.screen = AppScreen::Settings;
        state.active_tab = 1;
        state.temp = "0.66".to_owned();
        state.settings_index = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|s| s.key == "models-dir")
            .expect("models-dir setting");
        handle_key_event(&mut state, enter, &tx);
        assert_eq!(state.screen, AppScreen::WarnDiscardChanges);
        assert_eq!(
            state.pending_discard_action,
            Some(llama_herd::tui::app::PendingDiscardAction::OpenModelsDirPicker)
        );

        // Confirming opens PickingModelsDir and discards edits
        handle_key_event(&mut state, enter, &tx);
        assert_eq!(state.screen, AppScreen::PickingModelsDir);
        assert!(!state.has_unsaved_changes());
    }

    #[test]
    fn test_sanitize_config_filename_multibyte_utf8() {
        assert_eq!(
            llama_herd::tui::app::preset_io::sanitize_config_filename("éabcd")
                .expect("multibyte utf8 without suffix"),
            "éabcd.toml"
        );
        assert_eq!(
            llama_herd::tui::app::preset_io::sanitize_config_filename("éabcd.TOML")
                .expect("multibyte utf8 with uppercase suffix"),
            "éabcd.toml"
        );
        assert_eq!(
            llama_herd::tui::app::preset_io::resolve_sanitized_config_filename("", "éabcd")
                .expect("multibyte utf8 fallback"),
            "éabcd.toml"
        );
    }

    #[test]
    fn test_truncate_middle_handles_small_widths_without_panic() {
        assert_eq!(
            llama_herd::tui::ui::dashboard::truncate_middle("abcdef", 3),
            "abc"
        );
        assert_eq!(
            llama_herd::tui::ui::dashboard::truncate_middle("abcdef", 2),
            "ab"
        );
        assert_eq!(
            llama_herd::tui::ui::dashboard::truncate_middle("abcdef", 0),
            ""
        );
    }

    #[test]
    fn test_editing_global_setting_renders_validation_error_and_esc_clears_it() {
        use ratatui::{Terminal, backend::TestBackend};
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.settings_index = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|s| s.key == "port")
            .expect("port setting");
        state.screen = AppScreen::EditingGlobalSetting;
        state.active_tab = 1;
        state.validation_error = Some("Port must be numeric".to_owned());

        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).expect("term");
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw");
        let buf_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(buf_text.contains("Port must be numeric"));

        let esc = KeyEvent {
            code: KeyCode::Esc,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        handle_key_event(&mut state, esc, &tx);
        assert!(state.validation_error.is_none());
        assert_eq!(state.screen, AppScreen::Settings);
    }

    #[test]
    fn test_parse_color_accepts_uppercase_rgb_and_indexed() {
        assert_eq!(
            llama_herd::tui::theme::parse_color("RGB(10, 20, 30)"),
            Some(ratatui::style::Color::Rgb(10, 20, 30))
        );
        assert_eq!(
            llama_herd::tui::theme::parse_color("Indexed(42)"),
            Some(ratatui::style::Color::Indexed(42))
        );
        assert_eq!(
            llama_herd::tui::theme::parse_color("COLOR(7)"),
            Some(ratatui::style::Color::Indexed(7))
        );
    }

    #[test]
    fn test_browse_file_passes_parent_dir_not_file_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        let cert_file = dir.path().join("cert.pem");
        std::fs::write(&cert_file, b"CERT").expect("write cert");

        let mut global_config = HashMap::new();
        global_config.insert(
            "ssl-cert-file".to_owned(),
            serde_json::Value::String(cert_file.to_string_lossy().into_owned()),
        );

        let mut state = AppState::new(
            vec![],
            dir.path().to_path_buf(),
            dir.path().join("models-preset.ini"),
            global_config,
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        state.screen = AppScreen::Settings;
        state.active_tab = 1;
        state.settings_index = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|s| s.key == "ssl-cert-file")
            .expect("ssl-cert-file setting");

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        let enter = KeyEvent {
            code: KeyCode::Enter,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, enter, &tx);
        assert_eq!(state.screen, AppScreen::SelectingGlobalSettingOption);

        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == "(Browse File...)")
            .expect("(Browse File...) option");
        handle_key_event(&mut state, enter, &tx);
        assert_eq!(state.screen, AppScreen::PickingGlobalSettingFile);
        let picker = state.picker.as_ref().expect("picker open");
        assert_eq!(picker.current_path, dir.path());
    }

    #[test]
    fn test_models_list_state_scrolls_long_model_list() {
        use ratatui::{Terminal, backend::TestBackend};
        let dir = tempfile::tempdir().expect("tempdir");
        let models_dir = dir.path().to_path_buf();
        let mut presets = Vec::new();
        for i in 0..30 {
            let name = format!("model-{i:02}");
            let path = models_dir.join(format!("{name}.gguf"));
            std::fs::write(&path, b"GGUF").expect("write model");
            presets.push((name, path));
        }

        let mut state = AppState::new(
            presets,
            models_dir,
            dir.path().join("models-preset.ini"),
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        state.select_model(29);
        assert_eq!(state.models_list_state.selected(), Some(29));

        let backend = TestBackend::new(120, 15);
        let mut terminal = Terminal::new(backend).expect("term");
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw");
        let buf_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(
            buf_text.contains("model-29"),
            "scrolled models list should display model-29:\n{buf_text}"
        );
    }

    #[test]
    fn test_confirm_save_modal_scrolls_long_changes_and_keeps_footer_visible() {
        use ratatui::{Terminal, backend::TestBackend};
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.config_file_name = "demo.toml".to_owned();
        state.original_config_file_name = "demo.toml".to_owned();
        state.ngl = "12".to_owned();
        state.n_cpu_moe = "4".to_owned();
        state.moe_cache_mib = "1024".to_owned();
        state.temp = "0.7".to_owned();
        state.top_p = "0.9".to_owned();
        state.top_k = "40".to_owned();
        state.min_p = "0.05".to_owned();
        state.repeat_penalty = "1.1".to_owned();
        state.repeat_last_n = "64".to_owned();
        state.dry_multiplier = "0.8".to_owned();
        state.dry_base = "1.75".to_owned();
        state.dry_allowed_length = "2".to_owned();
        state.dry_penalty_last_n = "128".to_owned();
        state.dry_sequence_breaker = "none".to_owned();
        state.reasoning = "on".to_owned();
        state.reasoning_format = "deepseek".to_owned();
        state.reasoning_budget = "1024".to_owned();
        state.reasoning_effort = "high".to_owned();
        state.reasoning_preserve = "true".to_owned();
        state.spec_type = "ngram-simple".to_owned();
        state.spec_draft_n_max = "8".to_owned();
        state.spec_draft_p_min = "0.5".to_owned();
        state.spec_draft_n_ubatch = "16".to_owned();
        state.spec_draft_sampling = "greedy".to_owned();
        state.screen = AppScreen::ConfirmSaveConfig;

        let backend = TestBackend::new(110, 20);
        let mut terminal = Terminal::new(backend).expect("term");
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw");
        let buf_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(
            buf_text.contains("[Enter]"),
            "footer [Enter] action must remain visible:\n{buf_text}"
        );
        assert!(
            buf_text.contains("demo.toml"),
            "target filename must remain visible:\n{buf_text}"
        );

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        let down = KeyEvent {
            code: KeyCode::Down,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        for _ in 0..20 {
            handle_key_event(&mut state, down, &tx);
        }
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw scrolled");
        let scrolled_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(
            scrolled_text.contains("Spec Draft Sampling"),
            "scrolled modal must show tail entry:\n{scrolled_text}"
        );
    }

    #[test]
    fn test_option_selector_scrolls_long_option_lists() {
        use ratatui::{Terminal, backend::TestBackend};
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.screen = AppScreen::SelectingGlobalSettingOption;
        state.active_tab = 1;
        state.option_selector_list = (0..25).map(|i| format!("option-{i:02}")).collect();
        state.option_selector_index = 24;

        let backend = TestBackend::new(100, 18);
        let mut terminal = Terminal::new(backend).expect("term");
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw");
        let buf_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(
            buf_text.contains("option-24"),
            "scrollable option selector must show option-24:\n{buf_text}"
        );
    }

    #[test]
    fn test_logs_y_masks_secrets_and_logs_banner_within_cap() {
        use llama_herd::tui::logs::{ActiveServer, MAX_LOGS, SupervisorConfig, push_log_line};

        let dir = tempfile::tempdir().expect("tempdir");
        let sleep_params = if cfg!(target_os = "windows") {
            vec![
                "ping".to_owned(),
                "127.0.0.1".to_owned(),
                "-n".to_owned(),
                "10".to_owned(),
            ]
        } else {
            vec!["sleep".to_owned(), "10".to_owned()]
        };
        let sup_cfg = SupervisorConfig::from_launch(
            sleep_params,
            dir.path().to_path_buf(),
            None,
            &HashMap::new(),
        );
        let server = ActiveServer::spawn_supervised(sup_cfg, None).expect("spawn");
        for i in 0..MAX_LOGS {
            push_log_line(&server.raw_history, &server.logs, format!("seed-{i}"));
        }

        let mut state = AppState::new(
            vec![],
            dir.path().to_path_buf(),
            dir.path().join("models-preset.ini"),
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        state.screen = AppScreen::Logs;
        state.active_tab = 2;
        state.last_launch_args = vec![
            "llama-server".to_owned(),
            "--api-key".to_owned(),
            "super-secret-value-xyz".to_owned(),
        ];
        state.active_server = Some(server);

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        let key_y = KeyEvent {
            code: KeyCode::Char('Y'),
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        };
        handle_key_event(&mut state, key_y, &tx);

        let srv = state.active_server.as_ref().expect("active server");
        let hist = srv.raw_history.lock().expect("lock");
        assert_eq!(hist.len(), MAX_LOGS);
        let last = hist.back().expect("last log line");
        assert!(last.contains("[CLIPBOARD]"), "got: {last}");
        assert!(
            last.contains("secrets redacted") || last.contains("Failed to copy"),
            "unexpected clipboard banner: {last}"
        );
        assert!(!last.contains("super-secret-value-xyz"));
        drop(hist);
        state.stop_active_server();
    }

    #[test]
    fn test_logs_viewport_slicing_renders_visible_window_and_wrapping() {
        use llama_herd::tui::logs::{ActiveServer, SupervisorConfig, push_log_line};
        use ratatui::{Terminal, backend::TestBackend};

        let dir = tempfile::tempdir().expect("tempdir");
        let sleep_params = if cfg!(target_os = "windows") {
            vec![
                "ping".to_owned(),
                "127.0.0.1".to_owned(),
                "-n".to_owned(),
                "10".to_owned(),
            ]
        } else {
            vec!["sleep".to_owned(), "10".to_owned()]
        };
        let sup_cfg = SupervisorConfig::from_launch(
            sleep_params,
            dir.path().to_path_buf(),
            None,
            &HashMap::new(),
        );
        let server = ActiveServer::spawn_supervised(sup_cfg, None).expect("spawn");
        for i in 0..200 {
            push_log_line(
                &server.raw_history,
                &server.logs,
                format!("log-entry-{i:03}"),
            );
        }

        let mut state = AppState::new(
            vec![],
            dir.path().to_path_buf(),
            dir.path().join("models-preset.ini"),
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        state.screen = AppScreen::Logs;
        state.active_tab = 2;
        state.active_server = Some(server);

        let backend = TestBackend::new(100, 20);
        let mut terminal = Terminal::new(backend).expect("term");
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw auto-scroll");
        let auto_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(auto_text.contains("log-entry-199"));
        assert!(!auto_text.contains("log-entry-000"));

        state.auto_scroll = false;
        state.log_scroll_offset = 10;
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw manual scroll");
        let manual_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(manual_text.contains("log-entry-010"));
        assert!(!manual_text.contains("log-entry-199"));

        state.logs_wrap = true;
        state.log_scroll_offset = 10;
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw wrapped");
        let wrapped_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(wrapped_text.contains("log-entry-010"));
        state.stop_active_server();
    }

    #[test]
    fn test_picker_selection_fg_not_reset_when_theme_bg_is_reset() {
        use llama_herd::tui::picker::{FilePicker, PickerMode};
        use ratatui::{Terminal, backend::TestBackend, style::Color};

        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("alpha.txt"), b"a").expect("write");
        let picker = FilePicker::new(dir.path().to_path_buf(), PickerMode::File);
        let theme = Theme::default();
        assert_eq!(theme.bg, Color::Reset);

        let backend = TestBackend::new(60, 12);
        let mut terminal = Terminal::new(backend).expect("term");
        terminal
            .draw(|f| picker.render(f, f.area(), &theme))
            .expect("draw picker");

        let buf = terminal.backend().buffer();
        let selected_cells: Vec<_> = buf
            .content()
            .iter()
            .filter(|c| c.bg == theme.selection)
            .collect();
        assert!(
            !selected_cells.is_empty(),
            "picker should render a selected row with theme.selection bg"
        );
        assert!(
            selected_cells.iter().all(|c| c.fg != Color::Reset),
            "selected row fg must not be Color::Reset when theme.bg is Color::Reset"
        );
    }

    #[test]
    fn test_app_state_ignores_legacy_is_default_at_startup() {
        let dir = tempfile::tempdir().expect("tempdir");
        let m0 = dir.path().join("alpha.gguf");
        let m1 = dir.path().join("zeta.gguf");
        std::fs::write(&m0, b"GGUF").expect("m0");
        std::fs::write(&m1, b"GGUF").expect("m1");
        std::fs::write(
            dir.path().join("zeta.toml"),
            "[llama-herd]\nis-default = true\n",
        )
        .expect("zeta toml");

        let state = AppState::new(
            vec![("alpha".to_owned(), m0), ("zeta".to_owned(), m1)],
            dir.path().to_path_buf(),
            dir.path().join("models-preset.ini"),
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        assert_eq!(state.preset_index, 0);
    }

    fn test_key(code: KeyCode) -> KeyEvent {
        KeyEvent {
            code,
            modifiers: KeyModifiers::empty(),
            kind: KeyEventKind::Press,
            state: KeyEventState::empty(),
        }
    }

    fn mock_server_devices() -> Vec<llama_herd::topology::ServerDevice> {
        vec![
            llama_herd::topology::ServerDevice {
                id: "CUDA0".to_owned(),
                name: "NVIDIA GeForce RTX 3090".to_owned(),
                total_vram_mb: Some(24576),
                free_vram_mb: Some(22000),
            },
            llama_herd::topology::ServerDevice {
                id: "CUDA1".to_owned(),
                name: "NVIDIA GeForce RTX 3050".to_owned(),
                total_vram_mb: Some(6144),
                free_vram_mb: Some(5900),
            },
        ]
    }

    #[test]
    fn test_settings_device_and_mmproj_device_selector_maps_display_labels_to_canonical_values() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let config_path = temp_dir.path().join("config.toml");

        let mut state = AppState::new(
            vec![],
            temp_dir.path().to_path_buf(),
            temp_dir.path().join("models-preset.ini"),
            HashMap::new(),
            PathBuf::from("nonexistent-llama-server-test.exe"),
            Theme::default(),
        );
        state.config_path = config_path;
        state.detected_devices = mock_server_devices();
        state.detected_devices_dirty = false;
        state.screen = AppScreen::Settings;
        state.active_tab = 1;

        let device_idx = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|item| item.key == "device")
            .expect("device setting must exist");
        let mmproj_device_idx = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|item| item.key == "mmproj-device")
            .expect("mmproj-device setting must exist");
        assert_eq!(
            mmproj_device_idx,
            device_idx + 1,
            "mmproj-device should appear directly after device in SETTINGS"
        );
        assert_eq!(
            llama_herd::tui::ui::SETTINGS[device_idx].default_val,
            "auto",
            "device default_val should be auto"
        );
        assert_eq!(
            llama_herd::tui::ui::SETTINGS[mmproj_device_idx].default_val,
            "auto",
            "mmproj-device default_val should be auto"
        );
        assert_eq!(
            llama_herd::tui::ui::SETTINGS[mmproj_device_idx].label,
            "MMProj Device"
        );
        assert_eq!(llama_herd::tui::ui::SETTINGS[mmproj_device_idx].emoji, "👁️");
        assert_eq!(
            llama_herd::tui::ui::SETTINGS[mmproj_device_idx].group,
            "Common params"
        );

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Open "device" selector
        state.settings_index = device_idx;
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::SelectingGlobalSettingOption);
        assert_eq!(
            state.option_selector_list,
            vec![
                "auto (All GPUs / Default)".to_owned(),
                "CUDA0 — NVIDIA GeForce RTX 3090 (24576 MiB)".to_owned(),
                "CUDA1 — NVIDIA GeForce RTX 3050 (6144 MiB)".to_owned(),
                "All detected (CUDA0,CUDA1)".to_owned(),
                "none (CPU only — no GPU offload)".to_owned(),
                llama_herd::tui::app::RESCAN_DEVICES_LABEL.to_owned(),
                llama_herd::tui::app::CUSTOM_MANUAL_LABEL.to_owned(),
            ]
        );
        assert_eq!(
            state.option_selector_values,
            vec![
                "auto".to_owned(),
                "CUDA0".to_owned(),
                "CUDA1".to_owned(),
                "CUDA0,CUDA1".to_owned(),
                "none".to_owned(),
                llama_herd::tui::app::RESCAN_DEVICES_LABEL.to_owned(),
                llama_herd::tui::app::CUSTOM_MANUAL_LABEL.to_owned(),
            ]
        );
        assert_eq!(state.option_selector_index, 0);

        // 2. Select CUDA1 (index 2) and save
        handle_key_event(&mut state, test_key(KeyCode::Down), &tx);
        handle_key_event(&mut state, test_key(KeyCode::Down), &tx);
        assert_eq!(state.option_selector_index, 2);
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);

        assert_eq!(state.screen, AppScreen::Settings);
        assert!(state.option_selector_values.is_empty());
        assert_eq!(
            llama_herd::config::get_global_config_string(&state.global_config, "device", "auto"),
            "CUDA1"
        );

        // Re-opening "device" pre-selects CUDA1 (index 2); Esc clears option_selector_values
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.option_selector_index, 2);
        handle_key_event(&mut state, test_key(KeyCode::Esc), &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert!(state.option_selector_values.is_empty());

        // Selecting "All detected (CUDA0,CUDA1)" stores canonical "CUDA0,CUDA1" and pre-selects index 3
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        state.option_selector_index = 3;
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(
            llama_herd::config::get_global_config_string(&state.global_config, "device", "auto"),
            "CUDA0,CUDA1"
        );
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.option_selector_index, 3);
        handle_key_event(&mut state, test_key(KeyCode::Esc), &tx);

        // Custom unknown value falls back to (Custom / Manual...)
        state
            .global_config
            .insert("device".to_owned(), serde_json::json!("Vulkan9"));
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(
            state.option_selector_index,
            state.option_selector_list.len() - 1
        );
        handle_key_event(&mut state, test_key(KeyCode::Esc), &tx);

        // 3. Open "mmproj-device" selector and select "none (CPU / No Offload)"
        state.settings_index = mmproj_device_idx;
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::SelectingGlobalSettingOption);
        assert_eq!(
            state.option_selector_list,
            vec![
                "auto (Follow --device)".to_owned(),
                "CUDA0 — NVIDIA GeForce RTX 3090 (24576 MiB)".to_owned(),
                "CUDA1 — NVIDIA GeForce RTX 3050 (6144 MiB)".to_owned(),
                "none (CPU / No Offload)".to_owned(),
                llama_herd::tui::app::RESCAN_DEVICES_LABEL.to_owned(),
                llama_herd::tui::app::CUSTOM_MANUAL_LABEL.to_owned(),
            ]
        );
        assert_eq!(
            state.option_selector_values,
            vec![
                "auto".to_owned(),
                "CUDA0".to_owned(),
                "CUDA1".to_owned(),
                "none".to_owned(),
                llama_herd::tui::app::RESCAN_DEVICES_LABEL.to_owned(),
                llama_herd::tui::app::CUSTOM_MANUAL_LABEL.to_owned(),
            ]
        );

        state.option_selector_index = 3;
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert!(state.option_selector_values.is_empty());
        assert_eq!(
            llama_herd::config::get_global_config_string(
                &state.global_config,
                "mmproj-device",
                "auto"
            ),
            "none"
        );

        // 4. Selecting "auto (Follow --device)" removes "mmproj-device" from global_config
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.option_selector_index, 3);
        state.option_selector_index = 0;
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert!(!state.global_config.contains_key("mmproj-device"));
    }

    #[test]
    fn test_settings_mmproj_device_custom_manual_persists_and_clears_on_auto_or_empty() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let config_path = temp_dir.path().join("config.toml");

        let mut state = AppState::new(
            vec![],
            temp_dir.path().to_path_buf(),
            temp_dir.path().join("models-preset.ini"),
            HashMap::new(),
            PathBuf::from("nonexistent-llama-server-test.exe"),
            Theme::default(),
        );
        state.config_path = config_path;
        state.detected_devices = mock_server_devices();
        state.detected_devices_dirty = false;
        state.screen = AppScreen::Settings;
        state.active_tab = 1;
        state.settings_index = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|item| item.key == "mmproj-device")
            .expect("mmproj-device setting");

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Choose "(Custom / Manual...)" -> clears option_selector_values & input_buffer
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::SelectingGlobalSettingOption);
        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == llama_herd::tui::app::CUSTOM_MANUAL_LABEL)
            .expect("custom manual entry");
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::EditingGlobalSetting);
        assert!(state.option_selector_values.is_empty());
        assert_eq!(state.input_buffer, "");

        // Rejects injection string
        state.input_buffer = "--evil".to_owned();
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::EditingGlobalSetting);
        assert!(state.validation_error.is_some());

        // 2. Type "CUDA1" and press Enter -> persists
        state.input_buffer.clear();
        for c in "CUDA1".chars() {
            handle_key_event(&mut state, test_key(KeyCode::Char(c)), &tx);
        }
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert_eq!(
            llama_herd::config::get_global_config_string(
                &state.global_config,
                "mmproj-device",
                "auto"
            ),
            "CUDA1"
        );

        // 3. Edit again to "AUTO" -> removes "mmproj-device" from global_config
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == llama_herd::tui::app::CUSTOM_MANUAL_LABEL)
            .expect("custom manual entry");
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.input_buffer, "CUDA1");
        state.input_buffer = "AUTO".to_owned();
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert!(!state.global_config.contains_key("mmproj-device"));

        // 4. Empty string also removes nested llama-server-long key
        state.global_config.insert(
            "llama-server-long".to_owned(),
            serde_json::json!({ "mmproj-device": "CUDA0" }),
        );
        state.screen = AppScreen::EditingGlobalSetting;
        state.input_buffer = "   ".to_owned();
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Settings);

        // 5. Typing "NONE" normalizes to lowercase "none" in global_config
        state.screen = AppScreen::EditingGlobalSetting;
        state.input_buffer = "NONE".to_owned();
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert_eq!(
            llama_herd::config::get_global_config_string(
                &state.global_config,
                "mmproj-device",
                "auto"
            ),
            "none"
        );
        assert!(!state.global_config.contains_key("llama-server-long"));
    }

    #[test]
    fn test_settings_rescan_devices_option_and_r_hotkey() {
        let temp_dir = tempfile::tempdir().expect("tempdir");
        let mut state = AppState::new(
            vec![],
            temp_dir.path().to_path_buf(),
            temp_dir.path().join("models-preset.ini"),
            HashMap::new(),
            PathBuf::from("nonexistent-llama-server-rescan.exe"),
            Theme::default(),
        );
        state.config_path = temp_dir.path().join("config.toml");
        state.screen = AppScreen::Settings;
        state.active_tab = 1;
        state.settings_index = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|item| item.key == "device")
            .expect("device setting");

        let sentinel = llama_herd::topology::ServerDevice {
            id: "SENTINEL99".to_owned(),
            name: "Sentinel Mock Device".to_owned(),
            total_vram_mb: Some(1234),
            free_vram_mb: Some(1000),
        };
        state.detected_devices = vec![sentinel.clone()];
        state.detected_devices_dirty = false;

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Open selector (does not rescan away mock while not dirty/empty)
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::SelectingGlobalSettingOption);
        assert!(
            state
                .option_selector_values
                .iter()
                .any(|v| v == "SENTINEL99")
        );

        // 2. Select "(Rescan Devices...)" -> forces rescan and stays in modal
        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == llama_herd::tui::app::RESCAN_DEVICES_LABEL)
            .expect("rescan option");
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::SelectingGlobalSettingOption);
        assert!(
            !state.detected_devices.iter().any(|d| d.id == "SENTINEL99"),
            "Rescan Devices option must replace cached devices"
        );
        assert!(
            !state
                .option_selector_values
                .iter()
                .any(|v| v == "SENTINEL99"),
            "Rebuilt option_selector_values must drop stale sentinel"
        );
        assert_eq!(
            state.option_selector_list.len(),
            state.option_selector_values.len()
        );

        // 3. Return to Settings, inject sentinel, and test lowercase 'r' and uppercase 'R'
        handle_key_event(&mut state, test_key(KeyCode::Esc), &tx);
        assert_eq!(state.screen, AppScreen::Settings);

        state.detected_devices = vec![sentinel.clone()];
        handle_key_event(&mut state, test_key(KeyCode::Char('r')), &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert!(!state.detected_devices.iter().any(|d| d.id == "SENTINEL99"));

        state.detected_devices = vec![sentinel];
        handle_key_event(&mut state, test_key(KeyCode::Char('R')), &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert!(!state.detected_devices.iter().any(|d| d.id == "SENTINEL99"));
    }

    #[test]
    fn test_settings_device_details_pane_and_server_picker_refresh() {
        use ratatui::{Terminal, backend::TestBackend};

        let temp_dir = tempfile::tempdir().expect("tempdir");
        let server_file = temp_dir.path().join("mock-llama-server.bin");
        std::fs::write(&server_file, b"binary").expect("write mock server");

        let mut state = AppState::new(
            vec![],
            temp_dir.path().to_path_buf(),
            temp_dir.path().join("models-preset.ini"),
            HashMap::new(),
            PathBuf::from("nonexistent-llama-server-details.exe"),
            Theme::default(),
        );
        state.config_path = temp_dir.path().join("config.toml");
        state.screen = AppScreen::Settings;
        state.active_tab = 1;
        state.settings_index = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|item| item.key == "device")
            .expect("device setting");

        // 1. Details pane with populated devices
        state.detected_devices = mock_server_devices();
        let backend = TestBackend::new(140, 32);
        let mut terminal = Terminal::new(backend).expect("term");
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw populated");
        let populated_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(populated_text.contains("Detected Compute Devices"));
        assert!(populated_text.contains("CUDA0"));
        assert!(populated_text.contains("NVIDIA GeForce RTX 3090"));
        assert!(populated_text.contains("22000"));
        assert!(populated_text.contains("24576"));
        assert!(populated_text.contains("Press [Enter] to select device, [R] to rescan."));

        // 2. Details pane with empty devices
        state.detected_devices.clear();
        state.settings_index = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|item| item.key == "mmproj-device")
            .expect("mmproj-device setting");
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw empty");
        let empty_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(empty_text.contains("No compute devices detected"));

        // 3. PickingServerPath invalidates cache and refreshes detected_devices
        state.detected_devices = vec![llama_herd::topology::ServerDevice {
            id: "SENTINEL99".to_owned(),
            name: "Sentinel".to_owned(),
            total_vram_mb: Some(1234),
            free_vram_mb: Some(1000),
        }];
        state.detected_devices_dirty = false;
        state.screen = AppScreen::PickingServerPath;
        let mut picker = llama_herd::tui::picker::FilePicker::new(
            temp_dir.path().to_path_buf(),
            llama_herd::tui::picker::PickerMode::File,
        );
        picker.selected_index = picker
            .entries
            .iter()
            .position(|e| e.name == "mock-llama-server.bin")
            .expect("mock server entry in picker");
        state.picker = Some(picker);

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Settings);
        assert_eq!(state.server_exe, server_file);
        assert!(!state.detected_devices_dirty);
        assert!(
            !state.detected_devices.iter().any(|d| d.id == "SENTINEL99"),
            "PickingServerPath must invalidate cache and refresh detected_devices"
        );
    }

    #[test]
    fn test_dashboard_load_preset_does_not_leak_global_ini_mmproj_device() {
        let dir = tempfile::tempdir().expect("tempdir");
        let models_dir = dir.path().join("models");
        std::fs::create_dir(&models_dir).expect("create models dir");

        let model_path = models_dir.join("vision-model.gguf");
        std::fs::write(&model_path, b"GGUF").expect("write model");
        let mmproj_path = models_dir.join("mmproj-vision-model.gguf");
        std::fs::write(&mmproj_path, b"GGUF").expect("write mmproj");
        std::fs::write(
            models_dir.join("vision-model.toml"),
            "[llama-server-long]\nctx-size = \"16k\"\n",
        )
        .expect("write model toml without mmproj-device");

        let preset_path = dir.path().join("models-preset.ini");
        std::fs::write(
            &preset_path,
            "[*]\nmmproj-device = none\n\n[vision-model-vision]\nmodel = vision-model.gguf\nmmproj = mmproj-vision-model.gguf\n",
        )
        .expect("write preset ini");

        let mut global_config = HashMap::new();
        global_config.insert("mmproj-device".to_owned(), serde_json::json!("none"));

        let presets = vec![("vision-model-vision".to_owned(), model_path)];
        let mut state = AppState::new(
            presets,
            models_dir,
            preset_path,
            global_config,
            PathBuf::from("nonexistent-llama-server-ini.exe"),
            Theme::default(),
        );

        assert!(
            state.mmproj_device.is_empty(),
            "mmproj_device must stay empty instead of leaking global [*] ini mmproj-device: {:?}",
            state.mmproj_device
        );
        assert!(
            state.original_mmproj_device.is_empty(),
            "original_mmproj_device must stay empty instead of leaking global [*] ini mmproj-device: {:?}",
            state.original_mmproj_device
        );
        assert!(
            !state.has_unsaved_changes(),
            "freshly loaded preset must not have unsaved changes"
        );

        // Rendering Dashboard displays "MMProj Device" and "Inherit (none)"
        use ratatui::{Terminal, backend::TestBackend};
        let backend = TestBackend::new(140, 50);
        let mut terminal = Terminal::new(backend).expect("term");
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw dashboard");
        let rendered: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(
            rendered.contains("MMProj Device"),
            "Dashboard must render MMProj Device row"
        );
        assert!(
            rendered.contains("Inherit (none)"),
            "Dashboard must render Inherit (none) when global mmproj-device is none"
        );
    }

    #[test]
    fn test_dashboard_mmproj_device_select_custom_diff_and_save() {
        use ratatui::{Terminal, backend::TestBackend};

        let dir = tempfile::tempdir().expect("tempdir");
        let models_dir = dir.path().join("models");
        std::fs::create_dir(&models_dir).expect("create models dir");

        let model_path = models_dir.join("model-a.gguf");
        std::fs::write(&model_path, b"GGUF").expect("write model");
        let mmproj_path = models_dir.join("mmproj-model-a.gguf");
        std::fs::write(&mmproj_path, b"GGUF").expect("write mmproj");
        let toml_path = models_dir.join("model-a.toml");
        std::fs::write(&toml_path, "[llama-server-long]\nctx-size = \"16k\"\n")
            .expect("write initial toml");

        let preset_path = dir.path().join("models-preset.ini");
        let mut global_config = HashMap::new();
        global_config.insert("mmproj-device".to_owned(), serde_json::json!("CUDA1"));

        let presets = vec![("model-a-vision".to_owned(), model_path)];
        let mut state = AppState::new(
            presets,
            models_dir,
            preset_path,
            global_config,
            PathBuf::from("nonexistent-llama-server-dash.exe"),
            Theme::default(),
        );
        state.detected_devices = mock_server_devices();
        state.detected_devices_dirty = false;
        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = DashboardParam::MmprojDevice.to_index();

        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Open DashboardParam::MmprojDevice with Enter
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::SelectingMmprojDevice);
        assert_eq!(
            state.option_selector_list,
            vec![
                "Inherit (Global: CUDA1)".to_owned(),
                "CUDA0 — NVIDIA GeForce RTX 3090 (24576 MiB)".to_owned(),
                "CUDA1 — NVIDIA GeForce RTX 3050 (6144 MiB)".to_owned(),
                "none (CPU / No Offload)".to_owned(),
                llama_herd::tui::app::RESCAN_DEVICES_LABEL.to_owned(),
                llama_herd::tui::app::CUSTOM_MANUAL_LABEL.to_owned(),
            ]
        );
        assert_eq!(
            state.option_selector_values,
            vec![
                "".to_owned(),
                "CUDA0".to_owned(),
                "CUDA1".to_owned(),
                "none".to_owned(),
                llama_herd::tui::app::RESCAN_DEVICES_LABEL.to_owned(),
                llama_herd::tui::app::CUSTOM_MANUAL_LABEL.to_owned(),
            ]
        );
        assert_eq!(state.option_selector_index, 0);

        // Verify popup renders cleanly
        let backend = TestBackend::new(140, 45);
        let mut terminal = Terminal::new(backend).expect("term");
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw selector popup");
        let popup_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(popup_text.contains("Select MMProj Device"));
        assert!(popup_text.contains("Inherit (Global: CUDA1)"));

        // Verify Up wraps from 0 to last and Down wraps back to 0
        handle_key_event(&mut state, test_key(KeyCode::Up), &tx);
        assert_eq!(
            state.option_selector_index,
            state.option_selector_list.len() - 1
        );
        handle_key_event(&mut state, test_key(KeyCode::Down), &tx);
        assert_eq!(state.option_selector_index, 0);

        // Esc clears option_selector_values and returns to Dashboard
        handle_key_event(&mut state, test_key(KeyCode::Esc), &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert!(state.option_selector_values.is_empty());

        // 2. Open with Space and select "none (CPU / No Offload)"
        handle_key_event(&mut state, test_key(KeyCode::Char(' ')), &tx);
        assert_eq!(state.screen, AppScreen::SelectingMmprojDevice);
        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == "none (CPU / No Offload)")
            .expect("none option");
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);

        assert_eq!(state.screen, AppScreen::Dashboard);
        assert!(state.option_selector_values.is_empty());
        assert_eq!(state.mmproj_device, "none");
        assert!(state.has_unsaved_changes());

        let changes = state.collect_unsaved_changes();
        let entry = changes
            .iter()
            .find(|c| c.label == "MMProj Device")
            .expect("MMProj Device change entry must exist");
        assert_eq!(entry.old_val, "Inherit (Global)");
        assert_eq!(entry.new_val, "none");

        // Verify ConfirmSaveConfig renders "Inherit (Global) -> none" (not "none -> none")
        state.screen = AppScreen::ConfirmSaveConfig;
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .expect("draw confirm save");
        let confirm_text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(confirm_text.contains("MMProj Device: Inherit (Global) -> none"));
        state.screen = AppScreen::Dashboard;

        // 3. Verify get_user_settings().override_params.mmproj_device
        let settings = state.get_user_settings();
        assert_eq!(
            settings.override_params.mmproj_device,
            Some("none".to_owned())
        );

        // 4. Save preset config -> [llama-server-long] mmproj-device = "none"
        state
            .save_current_preset_config(false)
            .expect("save preset config");
        assert!(!state.has_unsaved_changes());
        assert_eq!(state.original_mmproj_device, "none");
        let saved_toml = std::fs::read_to_string(&toml_path).expect("read saved toml");
        let parsed_saved: toml::Value = toml::from_str(&saved_toml).expect("parse saved toml");
        assert_eq!(
            parsed_saved
                .get("llama-server-long")
                .and_then(|t| t.get("mmproj-device"))
                .and_then(toml::Value::as_str),
            Some("none"),
            "saved TOML must include [llama-server-long] mmproj-device = \"none\": {saved_toml}"
        );

        // 5. Reset back to Inherit ("") + save -> removes mmproj-device from [llama-server-long]
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::SelectingMmprojDevice);
        assert_eq!(
            state.option_selector_index, 3,
            "re-opening selector must pre-select 'none' at index 3"
        );
        state.option_selector_index = 0;
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert!(state.mmproj_device.is_empty());
        assert!(state.option_selector_values.is_empty());
        assert!(
            state
                .get_user_settings()
                .override_params
                .mmproj_device
                .is_none()
        );
        assert!(
            state.get_user_settings().clear_mmproj_device,
            "resetting to Inherit before saving must set clear_mmproj_device=true"
        );

        state
            .save_current_preset_config(false)
            .expect("save reset config");
        assert!(
            !state.get_user_settings().clear_mmproj_device,
            "after saving Inherit, clear_mmproj_device must return to false"
        );
        let reset_toml = std::fs::read_to_string(&toml_path).expect("read reset toml");
        let parsed_reset: toml::Value = toml::from_str(&reset_toml).expect("parse reset toml");
        assert!(
            parsed_reset
                .get("llama-server-long")
                .and_then(|t| t.get("mmproj-device"))
                .is_none(),
            "resetting to Inherit must remove mmproj-device from [llama-server-long]: {reset_toml}"
        );

        // 6. Test (Custom / Manual...) -> EditingMmprojDevice -> Esc restores backup, typing "CUDA1" saves
        state.mmproj_device = "none".to_owned();
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::SelectingMmprojDevice);
        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == llama_herd::tui::app::CUSTOM_MANUAL_LABEL)
            .expect("custom manual option");
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::EditingMmprojDevice);
        assert!(state.option_selector_values.is_empty());
        assert_eq!(state.input_buffer, "none");

        // Esc in EditingMmprojDevice restores mmproj_device_backup
        state.input_buffer = "Vulkan9".to_owned();
        handle_key_event(&mut state, test_key(KeyCode::Esc), &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.mmproj_device, "none");

        // Type invalid injection string -> stays in EditingMmprojDevice with validation_error
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == llama_herd::tui::app::CUSTOM_MANUAL_LABEL)
            .expect("custom manual option");
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        state.input_buffer = "--evil".to_owned();
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::EditingMmprojDevice);
        assert!(state.validation_error.is_some());

        // Type "CUDA1" + Enter -> sets state.mmproj_device == "CUDA1"
        state.input_buffer.clear();
        for ch in "CUDA1".chars() {
            handle_key_event(&mut state, test_key(KeyCode::Char(ch)), &tx);
        }
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.mmproj_device, "CUDA1");

        // Type "AUTO" + Enter -> normalizes to "" (inherit)
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == llama_herd::tui::app::CUSTOM_MANUAL_LABEL)
            .expect("custom manual option");
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        state.input_buffer = "AUTO".to_owned();
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert!(state.mmproj_device.is_empty());

        // Type "NONE" + Enter -> normalizes to lowercase "none"
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == llama_herd::tui::app::CUSTOM_MANUAL_LABEL)
            .expect("custom manual option");
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        state.input_buffer = "NONE".to_owned();
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.mmproj_device, "none");

        // 7. Test (Rescan Devices...) rescans and rebuilds in place
        let sentinel = llama_herd::topology::ServerDevice {
            id: "SENTINEL99".to_owned(),
            name: "Sentinel Mock Device".to_owned(),
            total_vram_mb: Some(1234),
            free_vram_mb: Some(1000),
        };
        state.detected_devices = vec![sentinel];
        state.detected_devices_dirty = false;
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::SelectingMmprojDevice);
        assert!(
            state
                .option_selector_values
                .iter()
                .any(|v| v == "SENTINEL99")
        );
        state.option_selector_index = state
            .option_selector_list
            .iter()
            .position(|o| o == llama_herd::tui::app::RESCAN_DEVICES_LABEL)
            .expect("rescan option");
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::SelectingMmprojDevice);
        assert!(!state.detected_devices.iter().any(|d| d.id == "SENTINEL99"));
        assert!(
            !state
                .option_selector_values
                .iter()
                .any(|v| v == "SENTINEL99")
        );
    }

    #[test]
    fn test_models_dir_asset_cache_populates_and_invalidates() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");
        let main_model = models_dir.join("MainModel-Q4_K_M.gguf");
        let mmproj_file = models_dir.join("mmproj-MainModel-F16.gguf");
        let draft_file = models_dir.join("dspark-MainModel-0.5B.gguf");

        std::fs::write(&main_model, b"GGUF").unwrap();
        std::fs::write(&mmproj_file, b"GGUF").unwrap();
        std::fs::write(&draft_file, b"GGUF").unwrap();

        let mut state = AppState::new(
            vec![("MainModel".to_owned(), main_model)],
            models_dir.clone(),
            preset_path,
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );

        assert!(!state.asset_cache_dirty);
        assert_eq!(state.cached_mmproj_files, vec![mmproj_file]);
        assert_eq!(state.cached_draft_files, vec![draft_file]);

        let new_state = llama_herd::tui::app::get_models_dir_state(&models_dir).unwrap();
        state.handle_models_dir_changed(new_state);
        assert!(!state.asset_cache_dirty);
    }

    #[test]
    fn test_dashboard_and_settings_table_state_persists_across_focus_and_renders() {
        use ratatui::{Terminal, backend::TestBackend};

        let mut state = AppState::new(
            vec![("m1".to_owned(), PathBuf::from("m1.gguf"))],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = DashboardParam::SpecDraftSampling.to_index();

        let backend = TestBackend::new(120, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .unwrap();
        let expected_row = DashboardParam::SpecDraftSampling.to_table_row_index();
        assert_eq!(
            state.dashboard_params_table_state.selected(),
            Some(expected_row)
        );

        // Switching focus back to Left must NOT reset dashboard_params_table_state to Some(0)
        state.dashboard_focus = DashboardFocus::Left;
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .unwrap();
        assert_eq!(
            state.dashboard_params_table_state.selected(),
            Some(expected_row)
        );

        // Settings table state also persists selection
        state.screen = AppScreen::Settings;
        state.active_tab = 1;
        state.settings_index = 15;
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .unwrap();
        assert!(state.settings_table_state.selected().is_some());
    }

    #[test]
    fn test_warn_discard_modal_context_and_narrow_height_80x24() {
        use llama_herd::tui::PendingDiscardAction;
        use ratatui::{Terminal, backend::TestBackend};

        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.screen = AppScreen::WarnDiscardChanges;
        state.active_tab = 1; // Opened from Settings
        state.pending_discard_action = Some(PendingDiscardAction::QuitApp);

        let backend = TestBackend::new(80, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .unwrap();

        let buf = terminal.backend().buffer();
        let rendered: String = (0..24)
            .map(|y| {
                (0..80)
                    .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");

        // Underlying screen should be Settings, not Dashboard
        assert!(rendered.contains("Global Settings"));
        // Text and buttons must match QuitApp and must NOT be clipped on 80x24
        assert!(rendered.contains("Exiting LlamaHerd"));
        assert!(rendered.contains("[Enter] / [y]"));
        assert!(rendered.contains("[Esc] / [n]"));
        assert!(rendered.contains("discard changes and quit"));
    }

    #[test]
    fn test_save_and_launch_errors_surface_in_startup_error() {
        let temp_dir = tempfile::tempdir().unwrap();
        let blocking_file = temp_dir.path().join("not_a_dir");
        std::fs::write(&blocking_file, b"file").unwrap();

        let mut state = AppState::new(
            vec![("m1".to_owned(), PathBuf::from("m1.gguf"))],
            blocking_file,
            temp_dir.path().join("models-preset.ini"),
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. F5 on hidden model sets startup_error
        state.hidden = true;
        handle_key_event(&mut state, test_key(KeyCode::F(5)), &tx);
        assert!(
            state
                .startup_error
                .as_deref()
                .is_some_and(|e| e.contains("hidden"))
        );

        // Esc dismisses startup_error on Dashboard Left
        handle_key_event(&mut state, test_key(KeyCode::Esc), &tx);
        assert!(state.startup_error.is_none());

        // 2. Save failure in ConfirmSaveConfig sets startup_error
        state.config_file_name = "test.toml".to_owned();
        state.screen = AppScreen::ConfirmSaveConfig;
        handle_key_event(&mut state, test_key(KeyCode::Enter), &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert!(
            state
                .startup_error
                .as_deref()
                .is_some_and(|e| e.contains("Failed to save config"))
        );
    }

    #[test]
    fn test_show_emojis_false_omits_ui_emojis_in_modals_and_settings() {
        use ratatui::{Terminal, backend::TestBackend};

        let mut theme = Theme::default();
        theme.show_emojis = false;
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            theme,
        );
        state.screen = AppScreen::Settings;
        state.active_tab = 1;
        state.settings_index = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|s| s.key == "theme")
            .unwrap();

        let backend = TestBackend::new(100, 30);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .unwrap();

        let mut text = String::new();
        let buf = terminal.backend().buffer();
        for y in 0..30 {
            for x in 0..100 {
                text.push_str(buf[(x, y)].symbol());
            }
        }
        assert!(!text.contains('💡'));
        assert!(text.contains("Tip: Press [Enter]"));

        // Option selector popup without emojis
        state.option_selector_list = vec!["Default".to_owned(), "Nord".to_owned()];
        state.option_selector_index = 0;
        state.screen = AppScreen::SelectingGlobalSettingOption;
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .unwrap();
        let buf2 = terminal.backend().buffer();
        let mut text2 = String::new();
        for y in 0..30 {
            for x in 0..100 {
                text2.push_str(buf2[(x, y)].symbol());
            }
        }
        assert!(!text2.contains('👉'));
    }

    #[test]
    fn test_logs_uppercase_shortcuts_and_settings_fit_space_toggle() {
        use ratatui::{Terminal, backend::TestBackend};

        let temp_dir = tempfile::tempdir().unwrap();
        let mut global_cfg = HashMap::new();
        let mut long_map = serde_json::Map::new();
        long_map.insert(
            "host".to_owned(),
            serde_json::Value::String("192.168.1.50".to_owned()),
        );
        global_cfg.insert(
            "llama-server-long".to_owned(),
            serde_json::Value::Object(long_map),
        );

        let mut state = AppState::new(
            vec![],
            temp_dir.path().to_path_buf(),
            temp_dir.path().join("models-preset.ini"),
            global_cfg,
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        state.config_path = temp_dir.path().join("config.toml");
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // 1. Settings Space toggles `fit` between on (default) and off
        state.screen = AppScreen::Settings;
        state.active_tab = 1;
        state.settings_index = llama_herd::tui::ui::SETTINGS
            .iter()
            .position(|s| s.key == "fit")
            .unwrap();
        handle_key_event(&mut state, test_key(KeyCode::Char(' ')), &tx);
        assert_eq!(
            llama_herd::config::get_global_config_string(&state.global_config, "fit", "on"),
            "off"
        );
        handle_key_event(&mut state, test_key(KeyCode::Char(' ')), &tx);
        assert_eq!(
            llama_herd::config::get_global_config_string(&state.global_config, "fit", "on"),
            "on"
        );

        // 2. Logs uppercase P/W/S + empty state + llama-server-long.host display
        state.screen = AppScreen::Logs;
        state.active_tab = 2;
        let backend = TestBackend::new(110, 24);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .unwrap();
        let buf = terminal.backend().buffer();
        let logs_text: String = (0..24)
            .map(|y| {
                (0..110)
                    .map(|x| buf[(x, y)].symbol().chars().next().unwrap_or(' '))
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(logs_text.contains("192.168.1.50"));
        assert!(logs_text.contains("No server running"));

        handle_key_event(&mut state, test_key(KeyCode::Char('P')), &tx);
        assert!(state.logs_paused);
        handle_key_event(&mut state, test_key(KeyCode::Char('W')), &tx);
        assert!(state.logs_wrap);
        handle_key_event(&mut state, test_key(KeyCode::Char('S')), &tx);
        assert_eq!(state.screen, AppScreen::Dashboard);
        assert_eq!(state.active_tab, 0);
    }

    #[test]
    fn test_cursor_based_text_editing_shortcuts() {
        let mut state = AppState::new(
            vec![],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();
        state.screen = AppScreen::EditingCustomName;
        state.set_input_buffer("hello world");

        // Move Home, insert 'X', move Right, Delete 'e'
        handle_key_event(&mut state, test_key(KeyCode::Home), &tx);
        handle_key_event(&mut state, test_key(KeyCode::Char('X')), &tx);
        assert_eq!(state.input_buffer, "Xhello world");
        handle_key_event(&mut state, test_key(KeyCode::Right), &tx);
        handle_key_event(&mut state, test_key(KeyCode::Delete), &tx);
        assert_eq!(state.input_buffer, "Xhllo world");

        // End + Ctrl+W deletes "world"
        handle_key_event(&mut state, test_key(KeyCode::End), &tx);
        handle_key_event(
            &mut state,
            KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL),
            &tx,
        );
        assert_eq!(state.input_buffer, "Xhllo ");

        // Ctrl+U clears buffer
        handle_key_event(
            &mut state,
            KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL),
            &tx,
        );
        assert!(state.input_buffer.is_empty());
    }

    #[test]
    fn test_list_paging_and_slash_filtering() {
        let temp_dir = tempfile::tempdir().unwrap();
        let models_dir = temp_dir.path().to_path_buf();
        let preset_path = models_dir.join("models-preset.ini");
        let presets: Vec<(String, PathBuf)> = (0..15)
            .map(|i| {
                let name = if i == 12 {
                    "special-qwen".to_owned()
                } else {
                    format!("model-{i:02}")
                };
                let p = models_dir.join(format!("{name}.gguf"));
                (name, p)
            })
            .collect();

        let mut state = AppState::new(
            presets,
            models_dir,
            preset_path,
            HashMap::new(),
            PathBuf::from("llama-server"),
            Theme::default(),
        );
        let (tx, _) = std::sync::mpsc::channel::<TuiEvent>();

        // PageDown, End, Home on models list
        handle_key_event(&mut state, test_key(KeyCode::PageDown), &tx);
        assert_eq!(state.selected_model_index, 10);
        handle_key_event(&mut state, test_key(KeyCode::End), &tx);
        assert_eq!(state.selected_model_index, 14);
        handle_key_event(&mut state, test_key(KeyCode::Home), &tx);
        assert_eq!(state.selected_model_index, 0);

        // '/' filter finds "special-qwen"
        handle_key_event(&mut state, test_key(KeyCode::Char('/')), &tx);
        assert!(state.model_filter_active);
        for ch in "qwen".chars() {
            handle_key_event(&mut state, test_key(KeyCode::Char(ch)), &tx);
        }
        assert_eq!(state.selected_model_index, 12);
        handle_key_event(&mut state, test_key(KeyCode::Esc), &tx);
        assert!(!state.model_filter_active);
        assert!(state.model_filter.is_empty());

        // Settings '/' filter and paging
        state.screen = AppScreen::Settings;
        state.active_tab = 1;
        handle_key_event(&mut state, test_key(KeyCode::PageDown), &tx);
        assert_eq!(state.settings_index, 10);
        handle_key_event(&mut state, test_key(KeyCode::Char('/')), &tx);
        for ch in "flash".chars() {
            handle_key_event(&mut state, test_key(KeyCode::Char(ch)), &tx);
        }
        assert_eq!(
            llama_herd::tui::ui::SETTINGS[state.settings_index].key,
            "flash-attn"
        );
    }

    #[test]
    fn test_truncate_middle_cols_handles_emoji_width() {
        let s = "🦙🦙🦙🦙🦙🦙";
        let truncated = llama_herd::tui::ui::truncate_middle_cols(s, 7);
        assert!(ratatui::text::Span::raw(&truncated).width() <= 7);
        assert!(truncated.contains("..."));
    }

    #[test]
    fn test_dashboard_readonly_rows_show_lock_or_ro_badge_and_suffix() {
        use ratatui::{Terminal, backend::TestBackend};

        let mut state = AppState::new(
            vec![("m1".to_owned(), PathBuf::from("m1.gguf"))],
            PathBuf::from("."),
            PathBuf::from("."),
            HashMap::new(),
            PathBuf::from("."),
            Theme::default(),
        );
        state.dashboard_focus = DashboardFocus::Right;
        state.dashboard_param_index = DashboardParam::SpecType.to_index();
        state.draft_total_layers = Some(5);

        let backend = TestBackend::new(120, 40);
        let mut terminal = Terminal::new(backend).unwrap();

        // 1. With show_emojis = true -> renders 🔒 and (read-only)
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .unwrap();
        let mut emoji_text = String::new();
        for y in 0..40 {
            for x in 0..120 {
                emoji_text.push_str(terminal.backend().buffer()[(x, y)].symbol());
            }
        }
        assert!(emoji_text.contains('🔒'));
        assert!(emoji_text.contains("(read-only)"));
        assert!(emoji_text.contains("Draft Total Layers"));

        // 2. With show_emojis = false -> renders [ro] and (read-only), no 🔒
        state.theme.show_emojis = false;
        terminal
            .draw(|f| llama_herd::tui::ui::draw(f, &mut state))
            .unwrap();
        let mut plain_text = String::new();
        for y in 0..40 {
            for x in 0..120 {
                plain_text.push_str(terminal.backend().buffer()[(x, y)].symbol());
            }
        }
        assert!(!plain_text.contains('🔒'));
        assert!(plain_text.contains("[ro]"));
        assert!(plain_text.contains("(read-only)"));
    }
}
