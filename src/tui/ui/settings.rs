use super::{
    centered_rect, centered_rect_with_height, modals, render_option_selector_popup, truncate_middle,
};
use crate::tui::app::{AppScreen, AppState};
use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, Wrap},
};

/// Representation of a global settings parameter item.
#[derive(Debug)]
pub struct SettingItem {
    /// Friendly label/name of the setting.
    pub label: &'static str,
    /// Configuration key in the INI/TOML files.
    pub key: &'static str,
    /// Default fallback value as string.
    pub default_val: &'static str,
    /// Decorative emoji icon for the setting.
    pub emoji: &'static str,
    /// Brief description of the setting's purpose.
    pub description: &'static str,
    /// Tab/visual category group name.
    pub group: &'static str,
}

/// The list of global settings items displayed in Tab 2.
pub const SETTINGS: &[SettingItem] = &[
    // Group: llama herd
    SettingItem {
        label: "Llama Server Path",
        key: "llama-server",
        default_val: "(System PATH)",
        emoji: "🚀",
        description: "The absolute path to the llama-server executable. If not set, LlamaHerd will search your system PATH.",
        group: "llama herd",
    },
    SettingItem {
        label: "Models Directory",
        key: "models-dir",
        default_val: "./models",
        emoji: "📂",
        description: "The directory where your GGUF models are located. LlamaHerd will automatically discover models and presets in this folder.",
        group: "llama herd",
    },
    SettingItem {
        label: "Max Active Models",
        key: "models-max",
        default_val: "1",
        emoji: "🔀",
        description: "The maximum number of active models loaded concurrently when running in Router Mode.",
        group: "llama herd",
    },
    SettingItem {
        label: "Sleep Idle Seconds",
        key: "sleep-idle-seconds",
        default_val: "-1",
        emoji: "💤",
        description: "Number of seconds of idle time before llama-server unloads models to sleep (-1 = disabled).",
        group: "llama herd",
    },
    SettingItem {
        label: "Models Memory Margin (MiB)",
        key: "models-memory-margin",
        default_val: "0",
        emoji: "🧹",
        description: "Device memory margin in MiB required before loading a new model in Router Mode, triggering LRU eviction (--models-memory-margin, 0 = disabled).",
        group: "llama herd",
    },
    SettingItem {
        label: "Theme Preset",
        key: "theme",
        default_val: "default",
        emoji: "🎨",
        description: "Color palette theme for the TUI interface. Choose between authentic developer IDE themes (Gruvbox Dark, VS Code Dark+, IntelliJ Dark, Catppuccin Mocha, Tokyo Night, Nord, One Dark) or custom theme.toml.",
        group: "llama herd",
    },
    SettingItem {
        label: "Transparent Background",
        key: "theme-transparent",
        default_val: "false",
        emoji: "🪟",
        description: "Enable native terminal background transparency for the active theme (sets background to Color::Reset). When disabled, themes use their authentic solid dark background colors.",
        group: "llama herd",
    },
    // Group: Common params
    SettingItem {
        label: "Server Host IP",
        key: "host",
        default_val: "127.0.0.1",
        emoji: "🌐",
        description: "The host IP address that llama-server binds to. Defaults to '127.0.0.1' for local-only access.",
        group: "Common params",
    },
    SettingItem {
        label: "Server Port",
        key: "port",
        default_val: "9931",
        emoji: "🔌",
        description: "The port number for llama-server. Defaults to '9931'. If set to 'auto', it binds to the first sequentially free port.",
        group: "Common params",
    },
    SettingItem {
        label: "CPU Threads",
        key: "threads",
        default_val: "-1",
        emoji: "🧠",
        description: "Number of CPU threads to use for generation. Defaults to '-1' for auto-detection.",
        group: "Common params",
    },
    SettingItem {
        label: "Flash Attention",
        key: "flash-attn",
        default_val: "auto",
        emoji: "⚡",
        description: "Enable Flash Attention for faster inference. Options: 'auto', 'on', 'off'.",
        group: "Common params",
    },
    SettingItem {
        label: "Cache Type K",
        key: "cache-type-k",
        default_val: "f16",
        emoji: "🔑",
        description: "Quantization format for the KV cache keys (e.g. 'f16', 'bf16', 'q8_0', 'q4_0'). Lower values save VRAM.",
        group: "Common params",
    },
    SettingItem {
        label: "Cache Type V",
        key: "cache-type-v",
        default_val: "f16",
        emoji: "📦",
        description: "Quantization format for the KV cache values (e.g. 'f16', 'bf16', 'q8_0', 'q4_0'). Lower values save VRAM.",
        group: "Common params",
    },
    SettingItem {
        label: "Unified KV Cache",
        key: "kv-unified",
        default_val: "true",
        emoji: "🔗",
        description: "Enable unified KV cache buffer shared across all sequences. Maps to llama-server --kv-unified flag.",
        group: "Common params",
    },
    SettingItem {
        label: "Load Mode (load-mode)",
        key: "load-mode",
        default_val: "auto",
        emoji: "💾",
        description: "How to load model weights into memory ('auto', 'none', 'mmap', 'mlock', 'mmap+mlock', 'dio'). Replaces legacy --no-mmap and --mlock flags.",
        group: "Common params",
    },
    SettingItem {
        label: "Auto-Fit VRAM (fit)",
        key: "fit",
        default_val: "on",
        emoji: "📐",
        description: "Automatically adjust offload and context parameters to fit available device VRAM ('on' or 'off'). Maps to -fit.",
        group: "Common params",
    },
    SettingItem {
        label: "Fit Target Margin (fitt)",
        key: "fitt",
        default_val: "1024",
        emoji: "🎯",
        description: "Target free VRAM margin in MiB per device when auto-fitting (-fitt). Defaults to 1024 MiB.",
        group: "Common params",
    },
    SettingItem {
        label: "Tensor Split",
        key: "tensor-split",
        default_val: "auto",
        emoji: "⚖️",
        description: "How to split model tensors across multiple GPUs ('auto' = auto-detect topology, 'none' = single GPU, or comma-separated ratios like '3,1').",
        group: "Common params",
    },
    SettingItem {
        label: "MoE Cache Size (MiB)",
        key: "moe-cache-mib",
        default_val: "0",
        emoji: "⚡",
        description: "GPU cache size in MiB for CPU MoE experts (--moe-cache-mib). Set to 0 to disable.",
        group: "Common params",
    },
    SettingItem {
        label: "Parallel Slots (np)",
        key: "np",
        default_val: "-1",
        emoji: "👥",
        description: "Number of parallel slots/requests to support simultaneously. Defaults to '-1' (auto).",
        group: "Common params",
    },
    SettingItem {
        label: "Prompt Batch Size",
        key: "batch-size",
        default_val: "2048",
        emoji: "📊",
        description: "The logical batch size used for prompt processing. Maps to llama-server --batch-size flag.",
        group: "Common params",
    },
    SettingItem {
        label: "Prompt Micro-Batch",
        key: "ubatch-size",
        default_val: "512",
        emoji: "📉",
        description: "The physical batch size used for prompt processing. Maps to llama-server --ubatch-size flag.",
        group: "Common params",
    },
    SettingItem {
        label: "API Key",
        key: "api-key",
        default_val: "disabled",
        emoji: "🔑",
        description: "Set a static API key for server authorization to secure the HTTP endpoints. Use 'disabled' to turn off.",
        group: "Common params",
    },
    SettingItem {
        label: "Log Verbosity",
        key: "log-verbosity",
        default_val: "3",
        emoji: "📢",
        description: "Set the verbosity threshold. Messages with a higher verbosity will be ignored. Values: 0 (generic output), 1 (error), 2 (warning), 3 (info), 4 (trace / more info), 5 (debug).",
        group: "Common params",
    },
    SettingItem {
        label: "NUMA Optimizations",
        key: "numa",
        default_val: "none",
        emoji: "💻",
        description: "Attempt NUMA system memory optimizations (distribute, isolate, numactl, or none).",
        group: "Common params",
    },
    SettingItem {
        label: "GPU Split Mode",
        key: "split-mode",
        default_val: "layer",
        emoji: "🥞",
        description: "How to split model across multiple GPUs (layer, row, tensor, none).",
        group: "Common params",
    },
    SettingItem {
        label: "GPU Devices",
        key: "device",
        default_val: "auto",
        emoji: "🎮",
        description: "Compute devices to use for LLM offloading (llama-server --device). Options: 'auto' (all GPUs / default), specific device IDs (e.g. 'CUDA0' or 'CUDA0,CUDA1'), or 'none' (CPU only — no GPU offload).",
        group: "Common params",
    },
    SettingItem {
        label: "MMProj Device",
        key: "mmproj-device",
        default_val: "auto",
        emoji: "👁️",
        description: "Compute device for multimodal vision projector offloading (llama-server --mmproj-device). Options: 'auto' (follow --device), specific device ID (e.g. 'CUDA1'), or 'none' (CPU / no offload).",
        group: "Common params",
    },
    SettingItem {
        label: "API Keys File",
        key: "api-key-file",
        default_val: "none",
        emoji: "🔑",
        description: "The path to a file containing authorized API keys, one per line.",
        group: "Common params",
    },
    SettingItem {
        label: "SSL Private Key File",
        key: "ssl-key-file",
        default_val: "none",
        emoji: "🔑",
        description: "Path to a PEM-encoded private key file to enable secure HTTPS communication.",
        group: "Common params",
    },
    SettingItem {
        label: "SSL Certificate File",
        key: "ssl-cert-file",
        default_val: "none",
        emoji: "📜",
        description: "Path to a PEM-encoded SSL certificate file to enable secure HTTPS communication.",
        group: "Common params",
    },
    // Group: Server-specific params
    SettingItem {
        label: "Context Checkpoints",
        key: "ctx-checkpoints",
        default_val: "32",
        emoji: "🔄",
        description: "Number of context checkpoints to keep in memory (for caching). Defaults to 32. Higher values prevent prompt re-processing on long chats.",
        group: "Server-specific params",
    },
    SettingItem {
        label: "Checkpoint Min Step",
        key: "checkpoint-min-step",
        default_val: "8192",
        emoji: "📏",
        description: "Minimum spacing between context checkpoints in tokens. Defaults to 8192. Lower values speed up cache matching but use more system RAM.",
        group: "Server-specific params",
    },
    SettingItem {
        label: "Enable Metrics",
        key: "metrics",
        default_val: "false",
        emoji: "📈",
        description: "Enable the /metrics Prometheus endpoint on llama-server. Maps to --metrics when enabled.",
        group: "Server-specific params",
    },
    SettingItem {
        label: "Enable Web UI",
        key: "ui",
        default_val: "true",
        emoji: "💻",
        description: "Enable/disable the built-in HTML/web chat interface provided by llama-server. Maps to --no-ui when disabled.",
        group: "Server-specific params",
    },
    SettingItem {
        label: "Cache RAM Size",
        key: "cache-ram",
        default_val: "8192",
        emoji: "💾",
        description: "Maximum cache size in MiB for context swapping/checkpoints (-1 = no limit, 0 = disable).",
        group: "Server-specific params",
    },
    SettingItem {
        label: "Cache Prompt",
        key: "cache-prompt",
        default_val: "true",
        emoji: "🧠",
        description: "Enable prompt caching to avoid re-evaluating common prompt prefixes. Maps to --no-cache-prompt when disabled.",
        group: "Server-specific params",
    },
    SettingItem {
        label: "Context Shift",
        key: "context-shift",
        default_val: "false",
        emoji: "⏩",
        description: "Use context shift to automatically slide context window on infinite text generation.",
        group: "Server-specific params",
    },
];

/// Renders the global settings tab with configuration items and edit modals.
#[allow(clippy::too_many_lines)]
pub fn render_settings_tab(f: &mut Frame<'_>, state: &mut AppState, area: Rect) {
    let theme = &state.theme;
    let block = Block::default()
        .borders(Borders::TOP | Borders::BOTTOM)
        .title(" Global Settings ")
        .style(Style::default().bg(theme.bg).fg(theme.fg))
        .border_style(Style::default().fg(theme.primary));

    let inner_area = block.inner(area);
    f.render_widget(block, area);

    let is_narrow = inner_area.width < 100;
    // Split Content Area into Settings Table and Details Pane
    let content_layout = if is_narrow {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(inner_area)
    } else {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(inner_area)
    };

    let filtered_indices = state.filtered_setting_indices();
    let label_col_width: u16 = if is_narrow { 24 } else { 30 };
    let mut selected_row_idx: Option<usize> = None;
    let mut rows = Vec::new();
    let mut last_group = "";
    if filtered_indices.is_empty() {
        rows.push(Row::new(vec![
            Cell::from(""),
            Cell::from(Span::styled(
                "No settings match filter",
                Style::default().fg(theme.secondary),
            )),
            Cell::from(""),
        ]));
    } else {
        for &idx in &filtered_indices {
            let item = &SETTINGS[idx];
            if item.group != last_group {
                last_group = item.group;
                rows.push(Row::new(vec![
                    Cell::from(""),
                    Cell::from(Span::styled(
                        format!("── {} ──", item.group),
                        Style::default()
                            .fg(theme.accent)
                            .add_modifier(Modifier::BOLD),
                    )),
                    Cell::from(""),
                ]));
            }

            let is_selected = idx == state.settings_index;
            if is_selected {
                selected_row_idx = Some(rows.len());
            }

            let label_str = if theme.show_emojis {
                format!("{} {}", item.emoji, item.label)
            } else {
                item.label.to_owned()
            };

            let val_str = match item.key {
                "llama-server" => state.server_exe.to_string_lossy().to_string(),
                "models-dir" => state.models_dir.to_string_lossy().to_string(),
                "theme" => state.theme_preset.display_name().to_owned(),
                "theme-transparent" => {
                    if state.theme_transparent {
                        "true (transparent)".to_owned()
                    } else {
                        "false (solid)".to_owned()
                    }
                }
                _ => crate::config::get_global_config_string(
                    &state.global_config,
                    item.key,
                    item.default_val,
                ),
            };

            let truncate_len = (content_layout[0].width as usize)
                .saturating_sub(usize::from(label_col_width) + 5)
                .max(10);
            let display_val = super::truncate_middle_cols(&val_str, truncate_len);

            let cell_indicator = if is_selected {
                Cell::from(" ➤ ").style(
                    Style::default()
                        .fg(theme.selection)
                        .add_modifier(Modifier::BOLD),
                )
            } else {
                Cell::from("   ")
            };

            let cell_label = Cell::from(label_str).style(if is_selected {
                Style::default()
                    .fg(theme.primary)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.fg)
            });

            let cell_value = Cell::from(display_val).style(if is_selected {
                Style::default()
                    .fg(theme.success)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(theme.secondary)
            });

            rows.push(Row::new(vec![cell_indicator, cell_label, cell_value]));
        }
    }

    let table_border_block = Block::default()
        .borders(if is_narrow {
            Borders::BOTTOM
        } else {
            Borders::RIGHT
        })
        .border_style(Style::default().fg(theme.secondary))
        .border_type(theme.border_type);
    state.settings_table_state.select(selected_row_idx);

    if state.settings_filter_active || !state.settings_filter.is_empty() {
        let inner = table_border_block.inner(content_layout[0]);
        f.render_widget(table_border_block, content_layout[0]);
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(1), Constraint::Min(1)])
            .split(inner);
        let cursor_suffix = if state.settings_filter_active {
            "_"
        } else {
            ""
        };
        let filter_line = Line::from(vec![
            Span::styled(
                " / ",
                Style::default()
                    .fg(theme.accent)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{}{cursor_suffix}", state.settings_filter),
                Style::default().fg(theme.fg),
            ),
        ]);
        f.render_widget(Paragraph::new(filter_line), chunks[0]);
        let table = Table::new(
            rows,
            [
                Constraint::Length(4),
                Constraint::Length(label_col_width),
                Constraint::Min(10),
            ],
        );
        f.render_stateful_widget(table, chunks[1], &mut state.settings_table_state);
    } else {
        let table = Table::new(
            rows,
            [
                Constraint::Length(4),
                Constraint::Length(label_col_width),
                Constraint::Min(10),
            ],
        )
        .block(table_border_block);
        f.render_stateful_widget(table, content_layout[0], &mut state.settings_table_state);
    }

    // Right Column: Details Card
    let selected_item = SETTINGS.get(state.settings_index).unwrap_or(&SETTINGS[0]);
    let selected_val = match selected_item.key {
        "llama-server" => state.server_exe.to_string_lossy().to_string(),
        "models-dir" => state.models_dir.to_string_lossy().to_string(),
        "theme" => format!(
            "{} [{}]",
            state.theme_preset.display_name(),
            state.theme_preset.license()
        ),
        "theme-transparent" => {
            if state.theme_transparent {
                "true (transparent)".to_owned()
            } else {
                "false (solid)".to_owned()
            }
        }
        _ => crate::config::get_global_config_string(
            &state.global_config,
            selected_item.key,
            selected_item.default_val,
        ),
    };

    let detail_block = Block::default()
        .borders(Borders::NONE)
        .style(Style::default().bg(theme.bg).fg(theme.fg));

    let detail_area = detail_block.inner(content_layout[1]);
    f.render_widget(detail_block, content_layout[1]);

    let detail_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(2), // Title
            Constraint::Length(1), // Key
            Constraint::Length(1), // Group/Category
            Constraint::Length(1), // Default
            Constraint::Length(1), // Current Value
            Constraint::Length(1), // Spacer
            Constraint::Min(5),    // Description
        ])
        .split(detail_area);

    let title_span = Span::styled(
        if theme.show_emojis {
            format!("{} {}", selected_item.emoji, selected_item.label)
        } else {
            selected_item.label.to_owned()
        },
        Style::default()
            .fg(theme.primary)
            .add_modifier(Modifier::BOLD),
    );
    f.render_widget(Paragraph::new(Line::from(title_span)), detail_layout[0]);

    let key_line = Line::from(vec![
        Span::styled(" TOML Key:      ", Style::default().fg(theme.secondary)),
        Span::styled(selected_item.key, Style::default().fg(theme.accent)),
    ]);
    f.render_widget(Paragraph::new(key_line), detail_layout[1]);

    let group_line = Line::from(vec![
        Span::styled(" Group:         ", Style::default().fg(theme.secondary)),
        Span::styled(selected_item.group, Style::default().fg(theme.accent)),
    ]);
    f.render_widget(Paragraph::new(group_line), detail_layout[2]);

    let default_line = Line::from(vec![
        Span::styled(" Default Value: ", Style::default().fg(theme.secondary)),
        Span::styled(selected_item.default_val, Style::default().fg(theme.fg)),
    ]);
    f.render_widget(Paragraph::new(default_line), detail_layout[3]);

    let val_line = Line::from(vec![
        Span::styled(" Current Value: ", Style::default().fg(theme.secondary)),
        Span::styled(
            truncate_middle(
                &selected_val,
                (detail_layout[4].width as usize).saturating_sub(18).max(10),
            ),
            Style::default()
                .fg(theme.success)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    f.render_widget(Paragraph::new(val_line), detail_layout[4]);

    let desc_lines = match selected_item.key {
        "theme" => {
            let p = state.theme_preset;
            vec![
                Line::from(vec![
                    Span::styled("Active Preset: ", Style::default().fg(theme.secondary)),
                    Span::styled(
                        p.display_name(),
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled(
                        format!("  [{}]", p.license()),
                        Style::default().fg(theme.accent),
                    ),
                ]),
                Line::from(""),
                Line::from(Span::styled(p.description(), Style::default().fg(theme.fg))),
                Line::from(""),
                Line::from(Span::styled(
                    "── Palette Swatches ──",
                    Style::default().fg(theme.secondary),
                )),
                Line::from(vec![
                    Span::styled(
                        "■ Primary ",
                        Style::default()
                            .fg(theme.primary)
                            .add_modifier(Modifier::BOLD),
                    ),
                    Span::styled("■ Secondary ", Style::default().fg(theme.secondary)),
                    Span::styled("■ Accent ", Style::default().fg(theme.accent)),
                    Span::styled("■ Success ", Style::default().fg(theme.success)),
                ]),
                Line::from(vec![
                    Span::styled("■ Error   ", Style::default().fg(theme.error)),
                    Span::styled("■ Selection ", Style::default().fg(theme.selection)),
                    Span::styled(
                        if state.theme_transparent {
                            "■ BG: Trans "
                        } else {
                            "■ BG: Solid "
                        },
                        Style::default().fg(theme.secondary),
                    ),
                    Span::styled("■ Text", Style::default().fg(theme.fg)),
                ]),
                Line::from(""),
                Line::from(Span::styled(
                    if theme.show_emojis {
                        "💡 Press [Enter] to browse and select theme presets."
                    } else {
                        "Tip: Press [Enter] to browse and select theme presets."
                    },
                    Style::default().fg(theme.accent),
                )),
            ]
        }
        "theme-transparent" => {
            let status_str = if state.theme_transparent {
                "ON (Color::Reset — Native Terminal Transparency)"
            } else {
                "OFF (Solid Authentic Palette Background)"
            };
            vec![
                Line::from(vec![
                    Span::styled("Status: ", Style::default().fg(theme.secondary)),
                    Span::styled(
                        status_str,
                        Style::default()
                            .fg(if state.theme_transparent {
                                theme.success
                            } else {
                                theme.accent
                            })
                            .add_modifier(Modifier::BOLD),
                    ),
                ]),
                Line::from(""),
                Line::from(Span::styled(
                    selected_item.description,
                    Style::default().fg(theme.fg),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    if theme.show_emojis {
                        "💡 Press [Space] or [Enter] to toggle transparency on/off."
                    } else {
                        "Tip: Press [Space] or [Enter] to toggle transparency on/off."
                    },
                    Style::default().fg(theme.accent),
                )),
            ]
        }
        "device" | "mmproj-device" => {
            let mut lines = vec![
                Line::from(Span::styled(
                    selected_item.description,
                    Style::default().fg(theme.fg),
                )),
                Line::from(""),
                Line::from(Span::styled(
                    "── Detected Compute Devices ──",
                    Style::default().fg(theme.secondary),
                )),
            ];
            if state.detected_devices.is_empty() {
                lines.push(Line::from(Span::styled(
                    "No compute devices detected — press [R] to rescan.",
                    Style::default().fg(theme.error),
                )));
            } else {
                for dev in &state.detected_devices {
                    let vram_info = match (dev.free_vram_mb, dev.total_vram_mb) {
                        (Some(free), Some(total)) => {
                            format!(" ({free} / {total} MiB free)")
                        }
                        (None, Some(total)) => format!(" ({total} MiB)"),
                        (Some(free), None) => format!(" ({free} MiB free)"),
                        (None, None) => String::new(),
                    };
                    lines.push(Line::from(vec![
                        Span::styled(
                            format!("• {} ", dev.id),
                            Style::default()
                                .fg(theme.primary)
                                .add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(&dev.name, Style::default().fg(theme.fg)),
                        Span::styled(vram_info, Style::default().fg(theme.accent)),
                    ]));
                }
            }
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                if theme.show_emojis {
                    "💡 Press [Enter] to select device, [R] to rescan."
                } else {
                    "Tip: Press [Enter] to select device, [R] to rescan."
                },
                Style::default().fg(theme.accent),
            )));
            lines
        }
        _ => vec![Line::from(Span::styled(
            selected_item.description,
            Style::default().fg(theme.fg),
        ))],
    };

    let desc_para = Paragraph::new(desc_lines).wrap(Wrap { trim: true }).block(
        Block::default()
            .borders(Borders::TOP)
            .title(" Description ")
            .border_style(Style::default().fg(theme.secondary))
            .border_type(theme.border_type),
    );
    f.render_widget(desc_para, detail_layout[6]);

    // Render Picker Modal if active
    if let Some(picker) = &state.picker {
        let popup_area = centered_rect(80, 80, f.area());
        f.render_widget(Clear, popup_area);
        picker.render(f, popup_area, theme);
    }

    // Render text input popup overlay for EditingGlobalSetting
    if state.screen == AppScreen::EditingGlobalSetting {
        let title = format!(" Edit {} ", selected_item.label);
        let prompt = format!(
            "Enter new value for {} (Default: {}):",
            selected_item.label, selected_item.default_val
        );

        let desired_height = if state.validation_error.is_some() {
            9
        } else {
            7
        };
        let popup_area = centered_rect_with_height(60, desired_height, f.area());
        f.render_widget(Clear, popup_area); // clears the background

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
            modals::build_text_input_line(
                &state.input_buffer,
                state.effective_input_cursor(),
                inner_w,
                theme,
            ),
        ];
        if let Some(ref err) = state.validation_error {
            let prefix = modals::validation_error_prefix(theme);
            popup_text.push(Line::from(""));
            popup_text.push(Line::from(Span::styled(
                format!("{prefix}{err}"),
                Style::default().fg(theme.error),
            )));
        }

        let popup_para = Paragraph::new(popup_text)
            .block(popup_block)
            .alignment(Alignment::Center);
        f.render_widget(popup_para, popup_area);
    }

    // Render option list selector popup overlay for SelectingGlobalSettingOption
    if state.screen == AppScreen::SelectingGlobalSettingOption {
        let title = format!(" Select {} ", selected_item.label);
        render_option_selector_popup(
            f,
            f.area(),
            theme,
            &title,
            &state.option_selector_list,
            state.option_selector_index,
        );
    }
}
