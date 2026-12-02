# Architecture & System Design

This document details the high-level architecture, module flow, and component organization of `Llama-Herd`.

## System Architecture

Llama-Herd is structured around isolated Rust modules separating configurations, launcher subprocesses, heuristics, health monitoring, and terminal render engines.

```mermaid
graph TD
    User([User / TUI Operator]) -->|TUI Shortcuts & Overrides| TUI[src/tui/]
    User -->|CLI Flags --ini, --router| Main[src/main.rs]
    Main -->|Resolve config.toml| Config[src/config.rs]
    Main -->|Scan GGUFs & Configs| Discovery[src/discovery.rs]
    Main -->|Scan GPU Topology| Topology[src/topology.rs]
    Discovery -->|Generate preset ini| PresetFile[(models-preset.ini)]
    TUI -->|F5 / F6 / --router Launch| Launcher[src/launcher.rs]
    Launcher -->|Spawn Child Process| LlamaServer[llama-server]
    LlamaServer -->|stdout / stderr logs with --log-colors on| LogStream[src/tui/logs.rs]
    LogStream -->|ANSI Escape Sequence Parsing| Parser[ANSI Parser]
    Parser -->|Styled Spans Ring Buffer| UI[src/tui/ui/]
    HealthPoller[src/health.rs] -->|GET /health polling| LlamaServer
    HealthPoller -->|HealthState update| TUI
    TUI -->|F4 Key: Cancel Generation| Control[src/control.rs]
    Control -->|POST /v1/chat/completions/control| LlamaServer
    Supervisor[Supervisor Thread] -->|Crash / OOM Detection| Launcher
    Launcher -.->|Auto-recovery with immutable params| LlamaServer
    UI -->|Render Terminal| Screen[Terminal Screen]
```

## Component Breakdown

1. **Entry Point & Command Router ([src/main.rs](../src/main.rs))**: Resolves configuration paths (loading from platform-specific directories), handles command-line arguments (`--ini` preset generation mode and `--router` immediate Router Mode auto-start via `run_tui_with_options`), loads global `config.toml`, and manages early-exit or terminal transitions.
2. **Subprocess Orchestrator & Supervisor ([src/launcher.rs](../src/launcher.rs), [src/tui/logs.rs](../src/tui/logs.rs))**: Constructs precise command line arguments required by `llama-server` for Single Preset and Router Modes. Tracks active subprocess PIDs in `active_pids.txt` with owner PID tagging (`<owner_pid>:<server_pid>`) for multi-instance isolation (preserving servers owned by concurrent alive LlamaHerd instances while reaping orphaned servers). Implements symmetric process tree termination (`terminate_process_tree`) using `taskkill /F /PID <pid> /T` with hidden window creation on Windows and recursive `sysinfo` child termination on Unix. Implements the **Subprocess Supervisor & Auto-Recovery Engine** with **Anti-Crash-Loop Protection**: monitors child process exit codes and automatically respawns crashed instances using immutable launch parameters (`SupervisorConfig`) without parameter drift, while fast-failing immediately upon detecting fatal CLI argument errors, corrupted/missing GGUF models, or rapid 4-crash cascades.
3. **Asset Discovery & Hardware Topology Scanner ([src/discovery.rs](../src/discovery.rs), [src/topology.rs](../src/topology.rs))**: 
   - Scans model directories, normalizes model names, and runs pairing heuristics to match compatible speculative drafts (`draft`/`assistant`/`dspark`/`dflash`/`eagle3`/`lilicorr` tokens and `mtp-`, `dspark-`, `dflash-`, `eagle3-` sidecars with auto `--spec-type` inference) and multimodal vision projectors (`mmproj`), stripping size tags, quants, and precision markers (`F32`, `FP32`, `BF16`, `F16`).
   - Supports preset variant filtering (`variants`), granular per-variant launch overrides (`[llama-herd.variant-overrides.<variant>]` for `ctx-size`, `ngl`, `temp`, `top-p`, `top-k`, `mmproj-device`), resolves custom preset section names (`[llama-herd.custom-name]`), and compiles clean configuration mappings into `models-preset.ini` (including resolved per-preset vision `mmproj-device`, keeping `[*]` clean so per-model `"auto"` follows `--device`) for on-demand loading (without redundant `[default]` sections), ensuring accurate variant selection persistence.
   - Identifies model hiding configurations (`hidden` / `is-hidden` TOML flags via `is_model_hidden`), strictly excluding hidden models from `models-preset.ini` and Router Mode serving, while supporting fallback discovery (`discover_hidden_presets`) for direct inspection when all models are hidden.
   - Probes live compute devices via `llama-server --list-devices` (`ServerDevice` with a 30-second `server_exe`-keyed TTL cache and fallback to system GPU hardware topology across CUDA (`nvidia-smi`), ROCm (`rocm-smi` / sysfs), and WDDM). Calculates ratio-based `--tensor-split` with a 10–15% (default 12%) safety headroom buffer and injects `--fit-on` / `-fitt 1024` flags for multi-GPU setups, while suppressing automatic `--tensor-split` for single-GPU or CPU-only (`device = "none"`) selections.
4. **Configuration Safety Layer ([src/config.rs](../src/config.rs))**: Implements strict TOML rule enforcement. Prevents key errors (keys with underscores or leading dashes are rejected), checks values against command/option injection (permitting `--<digits>` delta expressions only for GPU layer options in launcher/discovery paths), strictly validates context size suffixes (`'k'`/`'K'`), and maintains lists of restricted parameters (`RESTRICTED_KEYS`, including `custom-name`, `custom-names`, `variants`, `variant-overrides`, `hidden`, `is-hidden`, `alias`, `models-dir`, `device`, `mmproj-device`, `theme`, and `theme-transparent`, while keeping legacy options like `is-default` strictly restricted from passthrough).
5. **Health Monitoring Engine ([src/health.rs](../src/health.rs))**: Periodically polls `GET /health` on the active `llama-server` instance. Classifies statuses into `HealthState` (`Healthy`, `Loading`, `Unhealthy`, `Recovering`), prioritizes IPv4 socket resolution to eliminate Windows localhost IPv6 timeouts, enforces bounded response reads (`stream.take(8192)`), and implements startup confirmation guards to prevent transient Windows socket timeouts from downgrading verified healthy servers.
6. **Direct Control Dispatcher ([src/control.rs](../src/control.rs))**: Issues REST cancellation signals to `POST /v1/chat/completions/control` upon pressing `F4`, protected by an atomic concurrency lock (`cancel_in_progress.compare_exchange`) and bounded response reads, immediately interrupting in-flight inference generations without killing the server.
7. **Interactive UI Engine ([src/tui/mod.rs](../src/tui/mod.rs), [src/tui/app/](../src/tui/app/), [src/tui/input/](../src/tui/input/), [src/tui/ui/](../src/tui/ui/), [src/tui/theme.rs](../src/tui/theme.rs), [src/tui/picker.rs](../src/tui/picker.rs))**: An event-driven interface built with `ratatui` (0.30) and `crossterm` (0.29). Structured cleanly into decoupled submodules: modular keyboard/mouse-wheel input handling (`input/mod.rs`, `input/dashboard.rs`, `input/editing.rs`, `input/settings.rs`, `input/logs_view.rs`, `input/pickers.rs`), strongly typed configuration schemas (`src/config/model.rs`), router out-of-sync detection (`RouterSyncState` with `F7` hot reload), modular UI rendering (`ui/mod.rs`, `ui/chrome.rs`, `ui/modals.rs`, `ui/dashboard.rs`, `ui/settings.rs`, `ui/logs_view.rs`), strongly typed `DashboardParam` enum (`COUNT = 34`, `0..=33`), decomposed state machine (`app/models.rs`, `app/preset_io.rs`) with single-pass `models_dir` asset caching (`refresh_models_dir_asset_cache`), per-frame interactive event pacing in `run_tui_with_options`, persisted `TableState` across Dashboard/Settings, adaptive low-overhead models directory watcher (`ModelsDirWatcher`), model visibility filtering (Left panel `H` toggle and `[H]` badge rendering), `/` live filtering, `PgUp`/`PgDn`/`Home`/`End` and mouse wheel scrolling, cursor-aware text editing (`Left`/`Right`/`Home`/`End`/`Del`/`Ctrl+W`/`Ctrl+U`), responsive `<100`-column layouts, `F5` launch guard against executing hidden models (with errors surfaced via `startup_error`), parameter overrides (including `Custom Name` per variant, `Hidden` boolean toggle at index 4, and per-model `MMProj Device` override at index 8), interactive `device` and `mmproj-device` selectors with `[R]` device rescan and detected-devices card in Settings (`F2`), active-writes stability checks for hot reloading, themed components (8 built-in programmer presets with authentic solid backgrounds plus Custom `theme.toml`, 9 options total, and independent transparency toggle), live hot-reloading (in-memory switch and 1-second `theme.toml` mtime watcher), and interactive modal pickers.
8. **Concurrent Log Manager & VRAM Monitor ([src/tui/logs.rs](../src/tui/logs.rs))**: Asynchronously consumes stdout and stderr streams of the spawned `llama-server`. Parses ANSI SGR color sequences into Ratatui styles, maintains a 5000-line ring buffer (`MAX_LOGS = 5000`), and supports autoscroll toggling (`A` / `Space`), pausing (`P`), line wrapping (`W`), clipboard copying (`C`), and masked launch command copying (`Y`). Implements a universal multi-backend VRAM monitoring engine (`sysfs` Linux DRM with 0% CPU overhead, CUDA `nvidia-smi`, ROCm `rocm-smi`, and disabled) with cached driver probing and a 60-second backoff circuit breaker.
9. **Interactive Setup Wizard ([src/setup.rs](../src/setup.rs))**: Interactive TUI initialization flow that prompts users for missing environment paths (like `llama-server` executable or models directory) and persists them to the global configuration.

## Directory Structure

```text
llama-herd/
├── Cargo.toml            # Project dependencies & configurations
├── AGENTS.md             # Developer guidelines & AI agent mandates
├── GEMINI.md             # Architecture guidelines & project mandates
├── README.md             # Developer handbook & user manual
├── docs/                 # Documentation folder
│   ├── architecture.md   # System design & architecture breakdown
│   ├── configuration.md  # Configuration reference & performance guide
│   └── theming.md        # Hybrid theme system guide
└── src/                  # Rust source code
    ├── main.rs           # Entry point & CLI handler
    ├── config.rs         # Safe config parser & rules validator
    ├── config/           # Strongly-typed configuration models
    │   └── model.rs
    ├── control.rs        # Generation cancellation control dispatcher
    ├── discovery.rs      # Heuristics, topology scanner & preset generator
    ├── topology.rs       # Multi-GPU hardware topology & llama-server --list-devices scanner
    ├── health.rs         # REST health checking & state classifier
    ├── launcher.rs       # Subprocess orchestrator & supervisor config
    ├── setup.rs          # Interactive setup wizard
    └── tui/              # Terminal User Interface modules
        ├── mod.rs        # TUI entry point & event loop
        ├── app/          # State machine, models grouping & preset I/O
        │   ├── mod.rs
        │   ├── models.rs
        │   └── preset_io.rs
        ├── input/        # Modular keyboard input handlers
        │   ├── mod.rs
        │   ├── dashboard.rs
        │   ├── editing.rs
        │   ├── logs_view.rs
        │   ├── pickers.rs
        │   └── settings.rs
        ├── ui/           # Modular Ratatui rendering engine
        │   ├── mod.rs
        │   ├── chrome.rs
        │   ├── modals.rs
        │   ├── dashboard.rs
        │   ├── settings.rs
        │   └── logs_view.rs
        ├── logs.rs       # Stream logger, ANSI parser, VRAM monitor & supervisor
        ├── picker.rs     # Interactive file & directory picker
        └── theme.rs      # Hybrid theme system & palette parser
```
