//! `LlamaHerd` binary entrypoint.
//! Handles command-line arguments, global configuration loading, and starts the TUI or setup wizard.

#![forbid(unsafe_code)]
#![allow(clippy::multiple_crate_versions)]
use llama_herd::tui::app::AppState;
use llama_herd::{config, discovery, launcher, tui};

use std::collections::HashMap;

fn show_help() {
    println!(concat!(
        "🦙 LLAMA-HERD ",
        env!("APP_VERSION"),
        " - Rust Edition\n",
        "Native cross-platform server launcher for llama.cpp\n\n",
        "Usage:\n",
        "  llama-herd [options]\n\n",
        "Options:\n",
        "  -h, --help     Show this help documentation.\n",
        "  --ini          Generate models-preset.ini dynamically inside the models directory and exit.\n",
        "  --router       Launch the TUI and immediately start Router Mode.\n\n",
        "Configuration (config.toml):\n",
        "  Configuration is stored in a platform-specific directory:\n",
        "  - Unix: ~/.config/llama-herd/config.toml\n",
        "  - Windows: %APPDATA%\\llama-herd\\config.toml\n\n",
        "  The 'llama-server' path and 'models-dir' can be configured there.\n",
        "  If missing, an interactive setup wizard will guide you on startup.\n\n",
        "Global Settings in config.toml:\n",
        "  host = \"127.0.0.1\"      # Host IP to bind the server\n",
        "  port = 9931             # Port to listen on\n",
        "  flash-attn = \"auto\"     # Enable flash attention (\"auto\", \"1\", \"0\")\n",
        "  cache-type-k = \"f16\"    # KV cache key quantization (\"f16\", \"q8_0\", etc.)\n",
        "  cache-type-v = \"f16\"    # KV cache value quantization (\"f16\", \"q8_0\", etc.)\n",
        "  kv-unified = true       # Enable unified KV cache (\"true\", \"false\")\n",
        "  models-max = 1          # Max active models loaded concurrently in Router Mode\n",
        "  batch-size = 2048       # Prompt processing batch size (-b)\n",
        "  ubatch-size = 512       # Prompt processing micro-batch size (-ub)\n",
        "  threads = -1            # Explicit CPU thread count override (-t), -1 = auto\n",
        "  api-key = \"disabled\"    # API key for authorization (\"disabled\" or key)\n",
        "  metrics = false         # Enable Prometheus metrics endpoint (\"true\", \"false\")\n",
        "  ui = true               # Global Web UI enablement toggle\n"
    ));
}

#[allow(clippy::too_many_lines)]
fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let cli = config::parse_cli_args(&args);

    if cli.show_help {
        show_help();
        return std::process::ExitCode::SUCCESS;
    }

    let lh_dir = config::get_llama_herd_dir();
    if !lh_dir.exists() {
        let _ = std::fs::create_dir_all(&lh_dir);
    }

    let global_config_path = lh_dir.join("config.toml");
    let global_config = if global_config_path.exists() {
        match config::load_toml_safe(&global_config_path) {
            Ok(cfg) => cfg,
            Err(e) => {
                eprintln!(
                    "CRITICAL: Failed to load config.toml: {e}. Aborting to prevent unsafe defaults."
                );
                return std::process::ExitCode::FAILURE;
            }
        }
    } else {
        HashMap::new()
    };

    if cli.generate_ini {
        let Some(models_dir) = config::resolve_models_dir(&global_config) else {
            eprintln!(
                "CRITICAL: Failed to resolve models directory. Please set 'models-dir' in config.toml or run the setup wizard."
            );
            return std::process::ExitCode::FAILURE;
        };
        let models_dir = std::path::absolute(&models_dir).unwrap_or(models_dir);
        let preset_ini_path = models_dir.join("models-preset.ini");

        if let Err(e) =
            discovery::generate_presets_ini(&models_dir, &preset_ini_path, &global_config)
        {
            eprintln!("CRITICAL: Failed to generate presets configuration: {e}.");
            return std::process::ExitCode::FAILURE;
        }
        println!(
            "Generated presets configuration at '{}'",
            preset_ini_path.to_string_lossy()
        );
        return std::process::ExitCode::SUCCESS;
    }

    let (server_exe, models_dir, global_config) = if let (Some(exe), Some(dir)) = (
        config::resolve_server_executable(&global_config),
        config::resolve_models_dir(&global_config),
    ) {
        (exe, dir, global_config)
    } else if let Some(res) = llama_herd::setup::run_wizard(&lh_dir, global_config) {
        res
    } else {
        eprintln!(
            "Setup cancelled or failed. Please configure 'config.toml' manually or run the wizard again."
        );
        return std::process::ExitCode::FAILURE;
    };

    let server_exe = if server_exe.is_relative() {
        std::path::absolute(&server_exe).unwrap_or(server_exe)
    } else {
        server_exe
    };
    let models_dir = std::path::absolute(&models_dir).unwrap_or(models_dir);

    let preset_ini_path = models_dir.join("models-preset.ini");

    // Terminate any stray servers on startup
    launcher::kill_existing_servers();

    // Dynamically scan model directories and generate settings
    if let Err(e) = discovery::generate_presets_ini(&models_dir, &preset_ini_path, &global_config) {
        eprintln!("CRITICAL: Failed to generate presets configuration: {e}.");
        return std::process::ExitCode::FAILURE;
    }

    // Retrieve active presets list
    let (presets, fallback_to_hidden) = {
        let active = discovery::discover_presets_from_ini(&preset_ini_path);
        if active.is_empty() {
            let hidden_presets = discovery::discover_hidden_presets(&models_dir);
            if hidden_presets.is_empty() {
                eprintln!("Error: No valid presets discovered in models-preset.ini.");
                return std::process::ExitCode::FAILURE;
            }
            (hidden_presets, true)
        } else {
            (active, false)
        }
    };

    // Load Theme
    let theme_path = lh_dir.join("theme.toml");
    let theme_str = config::get_global_config_string(&global_config, "theme", "default");
    let theme_preset = tui::theme::ThemePreset::from_id(&theme_str);
    let theme_transparent = global_config
        .get("llama-herd")
        .and_then(|lh| lh.get("theme-transparent"))
        .or_else(|| global_config.get("theme-transparent"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(theme_preset == tui::theme::ThemePreset::Default);
    let theme = theme_preset.build_theme(Some(&theme_path), theme_transparent);

    // Run Ratatui Dashboard
    let mut app_state = AppState::new(
        presets,
        models_dir,
        preset_ini_path,
        global_config,
        server_exe,
        theme,
    );
    if fallback_to_hidden {
        app_state.show_hidden = true;
        app_state.rebuild_grouped_models();
    }

    if let Err(err) = tui::run_tui_with_options(app_state, cli.start_router) {
        eprintln!("TUI Error: {err}");
        launcher::kill_existing_servers();
        return std::process::ExitCode::FAILURE;
    }

    // Clean up server on normal exit
    launcher::kill_existing_servers();
    std::process::ExitCode::SUCCESS
}
