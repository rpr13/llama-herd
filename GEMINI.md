# GEMINI.md - LlamaHerd (`llama-herd`)

This file serves as the design description, architecture guidelines, configuration manual, and project mandates for developers and AI agents working on the Rust version of `llama-herd`.

## Project Overview

LlamaHerd is a high-performance, native Rust TUI designed as a self-contained multi-model server launcher, preset router, and TUI control center for `llama.cpp`'s `llama-server`. It simplifies the deployment of LLMs by automating model pairing (speculative draft models, vision projectors) and providing a rich, interactive dashboard for real-time monitoring and control.

### Key Architecture Components

- **Entry Point (`src/main.rs`)**: Handles command-line argument parsing via `parse_cli_args` (`-h`/`--help`, `--ini`, `--router`), global configuration loading from platform-specific directories, and switches between early-exit (`--ini`), standard TUI, and immediate Router Mode auto-start (`--router`, surfacing startup or empty-preset errors in the global TUI warning bar via `AppState::startup_error`).
- **Launcher Core & Supervisor (`src/launcher.rs`, `src/tui/logs.rs`)**: Orchestrates the `llama-server` subprocess for both Single Model and Router modes. Implements symmetric process tree termination (`terminate_process_tree`) using `taskkill /F /PID <pid> /T` on Windows and recursive `sysinfo` killing on Unix. Implements the Subprocess Supervisor & Auto-Recovery Engine with Anti-Crash-Loop protection: detects process crashes or OOM exits, maintains immutable launch parameters (`SupervisorConfig`), automatically restarts `llama-server` without parameter drift, and fast-fails immediately if fatal CLI or corrupted model loading errors are detected or if 4 rapid consecutive crashes occur.
- **Configuration & Discovery (`src/config.rs`, `src/config/model.rs`, `src/discovery.rs`, `src/topology.rs`)**:
  - Automatically scans the configured `models_dir` for GGUF files and corresponding TOML configurations using strongly typed schemas (`ModelTomlConfig`).
  - Generates a `models-preset.ini` dynamically if it does not exist, with router synchronization detection (`RouterSyncState::NeedsRestart`) when models change while router mode is active.
  - Implements heuristics for auto-pairing main models with compatible draft models or `mmproj` vision projectors (robustly token-cleaning size, quantization, and precision tags like `F32`, `FP32`, `BF16`, `F16`).
  - Supports model variant filtering (`variants = "base"` / `"draft"` / `"vision"` / `"draft-vision"` / `"all"`) with graceful fallback and preserves active variant selection across hot-reloads and config saves.
  - Supports per-variant overrides (`[llama-herd.variant-overrides.<variant>]`) for granular tailoring of `ctx-size`, `n-gpu-layers`/`ngl`, `mmproj-device`, `temp`, `top-p`, and `top-k`.
  - Supports model hiding (`hidden` / `is-hidden` TOML flags), excluding hidden models from `models-preset.ini` and Router Mode while discovering them for direct inspection via `discover_hidden_presets`.
  - **Hardware Topology Scanner & Multi-GPU Allocator (`src/topology.rs`)**: Live compute-device discovery via `llama-server --list-devices` (30s TTL cache + `[R]` rescan in Settings `F2`) with fallback to hardware GPU topology scanning across CUDA (`nvidia-smi`), ROCm (`rocm-smi` / sysfs), and WDDM. Calculates ratio-based `--tensor-split` with a 10-15% (default 12%) safety headroom buffer (automatically suppressed when global `device` selects a single GPU or `"none"`) and injects `--fit-on` / `-fitt 1024` flags.
- **Health Monitoring Engine (`src/health.rs`)**:
  - Polls `GET /health` on `llama-server` every 1s, tracking `HealthState` (`Healthy`, `Loading`, `Unhealthy`, `Recovering`).
  - Prioritizes IPv4 addresses to avoid Windows localhost IPv6 resolution timeouts, reads responses via bounded streams (`stream.take(8192)`), and guards against false `UNHEALTHY` downgrades when server startup has already been confirmed via stdout log streams.
- **Direct Control Dispatcher (`src/control.rs`)**:
  - Dispatches `POST /v1/chat/completions/control` REST requests to cancel active reasoning/generation blocks upon pressing `F4`, guarded by an atomic concurrency lock and bounded read limits.
- **Setup Wizard (`src/setup.rs`)**:
  - Provides an interactive TUI-based setup flow for first-time initialization or missing path resolution.
- **Log Management & VRAM Monitoring (`src/tui/logs.rs`)**: Streams `stdout` and `stderr` concurrently into background threads. Features a native ANSI parser to convert escape sequences (like SGR color/style codes) into `ratatui::style::Style` spans, preserving native colored logs. Implements a multi-backend VRAM monitoring engine (`sysfs` Linux DRM with 0% CPU overhead, CUDA `nvidia-smi`, and ROCm `rocm-smi`) with cached driver probe and a 60-second backoff circuit breaker.
- **TUI Dashboard (`src/tui/`)**: Implemented with `ratatui` (0.30) and `crossterm` (0.29). Structured cleanly into decoupled submodules: state machine (`app/mod.rs`, `app/models.rs`, `app/preset_io.rs`), modular input handling (`input/mod.rs`, `input/dashboard.rs`, `input/editing.rs`, `input/settings.rs`, `input/logs_view.rs`, `input/pickers.rs`), modular rendering engine (`ui/mod.rs`, `ui/chrome.rs`, `ui/modals.rs`, `ui/dashboard.rs`, `ui/settings.rs`, `ui/logs_view.rs`), and log ring buffer (`logs.rs`). Uses a strongly typed `DashboardParam` enum (`COUNT = 34`, `0..=33`) for type-safe parameter navigation and adaptive background models watcher (`ModelsDirWatcher`). Renders panels, lists, parameter override inputs, operational status indicators (PID, port, model, RAM/VRAM, health status badge), interactive modals (`picker.rs`), and a custom log viewer with auto-scroll toggling (`A` / `Space`).

---

## Configuration System

### 1. Global Config (`config.toml`)

Stored in a platform-specific configuration directory:

- **Linux/Unix**: `~/.config/llama-herd/config.toml`
- **Windows**: `%APPDATA%\llama-herd\config.toml`
- **macOS**: `~/Library/Application Support/llama-herd/config.toml`

The `llama-server` executable path and the `models-dir` (where your models are located) MUST be defined here for the TUI dashboard to launch. If they are missing or invalid, LlamaHerd will launch an interactive **Setup Wizard** to help you configure them. Note: Running the CLI presets generation command (`llama-herd --ini`) does not require configuring `llama-server`; only `models-dir` must be defined.

#### Supported Global Options:

- `llama-server` (Path to the `llama-server` executable)
- `models-dir` (Path to the directory containing your GGUF models)
- `host` (default: `"0.0.0.0"`)
- `port` (default: `"auto"`) - Binds to 9931 or the first free port sequentially (retrying up to +10 ports) if auto or occupied.
- `flash-attn` (default: `"auto"`)
- `kv-quant` (default: `"q8_0"`)
- `models-max` (default: `1`) - Maximum active models loaded concurrently in Router Mode
- `batch-size` (default: `256`)
- `ubatch-size` (default: `256`)
- `threads` (default: auto-detected physical cores)
- `ui` (default: `true`) - Global Web UI enablement toggle
- `log-verbosity` (default: `3`) - Verbosity threshold (0-5)
- `cache-ram` (default: `8192`) - Maximum cache size in MiB for context swapping/checkpoints
- `cache-prompt` (default: `true`) - Enable prompt caching (maps to --no-cache-prompt when disabled)
- `context-shift` (default: `false`) - Use context shift on infinite text generation
- `mlock` (default: `false`) - Lock model weights in physical RAM
- `numa` (default: `"none"`) - NUMA optimizations (distribute, isolate, numactl, none)
- `split-mode` (default: `"layer"`) - How to split model across multiple GPUs (layer, none, row, tensor)
- `device` (default: `"auto"`) - Compute devices for LLM offloading (`"auto"` = all GPUs/default, explicit backend IDs like `"CUDA0"` or `"CUDA0,CUDA1"`, or `"none"` = explicit CPU-only `--device none`)
- `mmproj-device` (default: `"auto"`) - Compute device for multimodal vision projector offloading (`"auto"` = follow `--device`, explicit backend ID like `"CUDA1"`, or `"none"` = CPU-only `mmproj`)
- `api-key-file` (default: `"none"`) - Path to file containing API keys
- `ssl-key-file` (default: `"none"`) - Path to SSL private key PEM file
- `ssl-cert-file` (default: `"none"`) - Path to SSL certificate PEM file
- `theme` (default: `"default"`) - Active theme preset (`default`, `gruvbox-dark`, `vscode-dark`, `intellij-dark`, `catppuccin-mocha`, `tokyo-night`, `nord`, `one-dark`, `custom`)
- `theme-transparent` (default: `true` for `default`, `false` for presets) - Independent terminal background transparency toggle

### 2. Model-Specific Configurations (`<model-name>.toml`)

Configured next to a `.gguf` file (e.g. `Qwen2.5-7B.toml` for `Qwen2.5-7B.gguf`).

- **Prefix-Based Matching Hierarchy**: LlamaHerd resolves configuration paths by searching first for an exact GGUF stem match, then falling back to prefix matching (e.g. `model-name.toml` matching `model-name-q4_0.gguf` and `model-name-q5_0.gguf`), enabling shared config files across different model quantizations.

> [!IMPORTANT]
> **Strict TOML Key/Value Rules & Categories**:
>
> - **Strict Keys**: Keys in TOML configurations must not contain underscores (`_`) or start with a dash (`-`). Violating keys are rejected at parse/load time, with warning logs emitted in `load_toml_safe`.
> - **Strict Values / Injection Guard**: Option values must not start with a double dash (`--`), single dash followed by non-digits, or contain control/shell metacharacters to prevent option/command injection.
> - **Context Size Parsing**: Suffixes for context size (`ctx-size`) are strictly restricted to `'k'`/`'K'` (multiplying by 1024), rejecting other suffixes (like `'M'`/`'G'`) or non-numeric/negative values to prevent massive VRAM over-allocations.
> - **Table `[llama-herd]`**: Reserved for `llama-herd` custom settings (e.g. `custom-name`, `is-draft`, `variants`). These are handled internally and not passed to `llama-server`.
> - **Table `[llama-server-long]`**: Mapped directly to double-dash long options for `llama-server`. For example, `ctx-size = "32k"` maps to `--ctx-size 32768`.
> - **Table `[llama-server-short]`**: Mapped directly to single-dash short options for `llama-server`. For example, `sps = 0.5` maps to `-sps 0.5`.
> - **Root level**: Treated as long options, maintaining backward compatibility.

#### Supported `[llama-herd]` Custom Configuration Keys:

- **Heuristic & Discovery Controls**:
  - `is-draft` / `is-draft-only`: Flag this model as a draft (hides it from the main select list).
  - `draft` / `draft-model`: Specify a draft model filename (or `"none"` / `"false"` to disable draft pairing).
  - `mmproj`: Explicitly define the vision projector model filename to pair with this model.
  - `total-layers`: Total number of layers for double-minus (`--N`) layer delta computations.
  - `variants`: Filter preset variants to generate (`"base"`, `"draft"`, `"vision"`, `"draft-vision"`, or `"all"`, accepting a single string or array of strings).
  - `variant-overrides`: Override specific launch parameters per variant (under `[llama-herd.variant-overrides.<variant>]` or `[variant-overrides.<variant>]` where variant is `base`, `draft`, `vision`, or `draft-vision`) for `ctx-size`, `n-gpu-layers`/`ngl`, `mmproj-device`, `temp`, `top-p`, and `top-k`.
  - `custom-name` / `custom-names`: Override generated preset section header names either as a shorthand string or a mapping table (`[llama-herd.custom-name]`) specifying per-variant names (`base`, `draft`, `vision`, `draft-vision`).
  - `hidden` / `is-hidden`: Flag this model as hidden (excludes from `models-preset.ini` and Router Mode, hidden from the main list unless toggled with `H`).

### 3. Dynamic Configuration Scanning & Active Writes Settling

- **Background Scanner**: The TUI runs a background check on event ticks to scan the `models-dir` files every 1 second.
- **Settle Logic**: When a GGUF or TOML file size or mtime is actively changing (e.g. during model copy/download), preset regeneration is deferred to prevent partial preset loading and lock contention. Presets are only regenerated when the directory state stabilizes.
- **Dirty State Indicator**: If a background change is detected while the user has unsaved dashboard parameter overrides, settings reloading is skipped to protect active edits, and a TUI warning notification bar is rendered.
- **Invalid Directory Status**: If the directory is removed or becomes inaccessible, the TUI displays a warning bar and suspends scanning until resolved.

### 4. Visual Parameter Grouping & Ordering

To enhance visual organization, parameters on both TUI screens are categorized and separated using styled headers:

- **Dashboard Tab (Tab 1) - Preset Details & Parameters** (total 34 parameters: indices 0..=33):
  - **llama herd**: Contains orchestrator settings like Preset Name (read-only), Custom Name (editable text at parameter index 0), Model File (read-only), Target Config File (index 1), Total Layers (index 2), Variants (index 3), and Hidden (boolean toggle at index 4). Placed at the top of the dashboard.
  - **Common params**: Contains context size (displaying token count and k-approximation, e.g. `131072 (128k)` at index 5, saved with `k` suffix when divisible by 1024), GPU offload layers (index 6), vision projector (index 7), MMProj Device override (index 8), N-CPU-MoE layers (index 9), and MoE Cache in MiB (index 10).
  - **Sampling params**: Contains temperature (index 11), Top P (index 12), Top K (index 13), Min P (index 14), repetition penalties (indices 15-16), and DRY sampler parameters (indices 17-21).
  - **Server-specific params**: Contains reasoning/thinking configurations (indices 22-26: format, mode, budget, effort, preserve).
  - **Draft params**: Contains speculative draft models (index 27), draft GPU offload layers (index 28), speculative decoding type (index 29), max speculative predictions (index 30), min probability threshold (index 31), micro-batch size for draft (index 32), and draft sampling algorithm (index 33).
- **Settings Tab (Tab 2) - Global Settings**:
  - **llama herd**: Orchestration parameters (`llama-server`, `models-dir`), theme customization (`Theme Preset`, `Transparent Background`), concurrency limits (`models-max`), idle unload timeout (`sleep-idle-seconds`), and router memory margin (`models-memory-margin`).
  - **Common params**: Global host, port, threads, cache sizes, load mode (`load-mode`: `auto`, `mmap`, `mlock`, `no-mmap`), memory fitting (`fit`, `fitt`), multi-GPU tensor split (`tensor-split`), MoE cache (`moe-cache-mib`), GPU devices (`device`) & MMProj device (`mmproj-device`) with live `--list-devices` selector and `[R]` rescan, and security certificates.
  - **Server-specific params**: Prometheus metrics, Web UI toggle, and prompt caching.

---

## Theme System & Presets (`theme.toml`)

The TUI utilizes a Hybrid Theme System (Functional Palette + Procedural UI) with 8 built-in, permissively-licensed (MIT / Apache 2.0) programmer presets plus a fully customizable theme (9 theme options total in `ThemePreset::all()`), an independent transparent background toggle, and dynamic live hot-reloading:

- **Built-in Presets**:
  - `Default` (Borderless Simple, MIT)
  - `Gruvbox Dark` (Community Retro Groove, MIT)
  - `VS Code Dark+` (Microsoft Visual Studio Code Dark+, MIT)
  - `IntelliJ Dark` (JetBrains Darcula / IntelliJ Dark, Apache 2.0)
  - `Catppuccin Mocha` (Soothing Pastel Dark, MIT)
  - `Tokyo Night` (Clean Dark Aesthetic, MIT)
  - `Nord` (Arctic North-bluish, MIT)
  - `One Dark` (Atom One Dark, MIT)
  - `Custom` (Loads from local `theme.toml`)
- **Transparent Background (`theme-transparent`)**: Preserves theme palette while resetting `bg`, `header-bg`, and `footer-bg` to `Color::Reset` for native terminal transparency.
- **Live Hot-Reloading**: Switching presets in Settings immediately updates memory and saves to `config.toml`. When `Custom` is active, modifications to `theme.toml` are monitored and reloaded every second without restarting.
- **Functional Palette**: Uses semantic keys (`primary`, `selection`, `accent`, `success`, `error`, etc.) to map colors across the entire UI.
- **Procedural UI**: Controls aesthetic behaviors like `show-emojis` and `border-type`.

If `theme.toml` is missing and no preset is selected, LlamaHerd defaults to the internal **"Borderless Simple"** skin.

See `docs/theming.md` for the full schema, design principles, and examples.

---

## Project Mandates & Conventions

### 1. Mandatory Theme Adherence

Every UI component in LlamaHerd **must** use the theme system.

- **NO HARDCODED COLORS**: Hardcoding colors like `Color::Cyan` or `Color::White` in `src/tui/ui/` or any other UI module is strictly prohibited.
- Always use `state.theme.<property>` or pass a reference to the `Theme` struct to rendering functions.
- All new visual elements must be mapped to an appropriate semantic field in the `Theme` struct.

### 2. Mandatory Server Parameters

`llama-server` **must** always be launched with `--log-colors on`. This is hard-coded in the launcher (`src/launcher.rs`) to ensure the TUI receives color escape sequences to render.

### 2. Parameter Passthrough & Restrictions

To prevent conflicts with managed options, any key (long, short, prefixed with `s-`, or unprefixed) matching a managed parameter is **restricted** and ignored during the passthrough stage.

- **Restricted Long Option Keys**: `ctx-size`, `total-layers`, `n-gpu-layers`, `n-cpu-moe`, `kv-quant`, `kv-unified`, `cache-type-k`, `cache-type-v`, `ngl`, `threads`, `ngld`, `gpu-layers-draft`, `spec-draft-ngl`, `model-draft`, `spec-draft-model`, `spec-type`, `spec-draft-n-max`, `spec-draft-p-min`, `spec-draft-n-ubatch`, `spec-draft-sampling`, `moe-cache-mib`, `is-draft`, `is-draft-only`, `custom-name`, `custom-names`, `ui`, `webui`, `model`, `chat-template-file`, `mmproj`, `mmproj-device`, `jinja`, `flash-attn`, `version`, `tools`, `batch-size`, `ubatch-size`, `log-colors`, `host`, `port`, `np`, `parallel`, `models-preset`, `models-max`, `models-memory-margin`, `models-autoload`, `props`, `temp`, `top-p`, `top-k`, `reasoning`, `reasoning-format`, `reasoning-effort`, `reasoning-preserve`, `no-reasoning-preserve`, `ctx-checkpoints`, `checkpoint-min-step`, `load-mode`, `no-mmap`, `log-verbosity`, `verbosity`, `lv`, `min-p`, `repeat-penalty`, `repeat-last-n`, `dry-multiplier`, `dry-base`, `dry-allowed-length`, `dry-penalty-last-n`, `dry-sequence-breaker`, `reasoning-budget`, `cache-prompt`, `no-cache-prompt`, `context-shift`, `no-context-shift`, `mlock`, `numa`, `split-mode`, `device`, `api-key-file`, `ssl-key-file`, `ssl-cert-file`, `tensor-split`, `fit`, `fitt`, `variants`, `hidden`, `is-hidden`, `alias`, `models-dir`, `theme`, `theme-transparent`, `connect`, `connect-code`.
- **Restricted Short Option Keys**: `c`, `ngl`, `ngld`, `ncmoe`, `t`, `md`, `m`, `mm`, `np`, `b`, `ub`, `fa`, `kvu`, `h`, `lv`, `fit`, `fitt`, `a`, `lm`, `rea`.

### 3. Automated Quality Gates

The project enforces code quality via Git pre-commit hooks managed by `cargo-husky`.

- **Pre-commit Checks**: Runs `cargo fmt --check`, `cargo clippy -- -D warnings`, and `cargo test`.
- Avoid bypassing these hooks unless absolutely necessary.

### 4. Code Quality & Formatting

- **ANSI Support**: The log parser in `src/tui/logs.rs` must correctly parse SGR (Select Graphic Rendition) color codes and ignore other escape sequences.
- **Prettier & ESLint**: Ensure that configuration files, formatting configs, and markdown are well-formatted.
- **Type Safety**: Leverage Rust's type system to ensure parameter building and configurations are safe, cleanly mapping option keys between hyphens (`-`) and underscores (`_`) correctly.

### 5. Documentation Maintenance

- **AI Agents**: When implementing code changes, the AI agent must always check `README.md`, `AGENTS.md`, and all files in the `docs/` directory to identify and perform any necessary updates, ensuring that documentation never goes out of sync with code modifications.
- **Upstream Synchronization**: Periodically check the official `llama-server` README.md on GitHub (https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md or the raw version https://raw.githubusercontent.com/ggml-org/llama.cpp/refs/heads/master/tools/server/README.md) to detect any new upstream parameters, renames, or deprecations, and keep LlamaHerd synchronized.

### 6. Local Process Metrics & Orchestrator Status

The TUI must not use network-scraping or HTTP requests to poll performance metrics/slots from `llama-server`. Instead, status tracking is handled locally:

- Subprocess `stdout`/`stderr` output streams are parsed dynamically to extract runtime info (e.g. startup completion, sub-instance routing details, port mapping).
- Subprocess state and PID are monitored directly via local OS child processes check (e.g. `try_wait`).
- Lingering or zombie instances are cleaned up by tracking subprocess PIDs with multi-instance owner tagging (`<owner_pid>:<server_pid>`) in `active_pids.txt` within the global configuration directory and terminating orphaned processes using the `sysinfo` library upon startup or exit while preserving servers managed by concurrent live instances.
- Health status is monitored via non-blocking `/health` REST polling with `HealthState` transitions (`Healthy`, `Loading`, `Unhealthy`, `Recovering`). Windows socket handling preserves `HEALTHY` state once process startup is confirmed by stdout log streams.

### 7. TUI Keyboard Navigation & Launch Shortcuts

To ensure wide terminal compatibility and eliminate modifier capture conflicts:

- **Tab switching** must be mapped to **`F1`** (Dashboard), **`F2`** (Settings), and **`F3`** (Logs). Plain numbers `1`, `2`, `3` must not trigger tab switching when the user is editing a field or picking a file.
- **Model selection & variant cycling (Dashboard Left Panel)**:
  - **`↑` / `↓` / `PgUp` / `PgDn` / `Home` / `End`**: Navigate between base models (mouse wheel supported).
  - **`/`**: Live filter models (`Enter` keeps filter, `Esc` clears).
  - **`←` / `→`**: Cycle between available variants for selected model (`[B]`, `[D]`, `[V]`, `[DV]`).
  - **`H`**: Toggle showing/hiding hidden models in the base models list (displays `[H]` badge on hidden models).
  - **`Tab` / `Enter`**: Switch focus to Preset Details & Parameters editing (`Esc` to return to Models).
- **Server operations**:
  - **`F4`**: Cancel active generation signal (`POST /v1/chat/completions/control`).
  - **`F5`**: Start selected preset model (guarded against launching hidden models).
  - **`F6`**: Start router mode server (hidden models are excluded from router presets).
  - **`F7`**: Restart active server process (or hot-reload router presets in-place when `[F7 Reload Router]` badge appears).
  - **`F8`**: Stop active server.
  - **`Ctrl+C` (Global)**: Immediate safe shutdown and exit regardless of active tab or modal (stops active server and exits cleanly; unmodified `c`/`C` in Logs copies log history).
- **Parameter editing & saving (Dashboard Right Panel)**:
  - **`Enter`**: Enter edit mode for text/numeric fields (with `←`/`→`/`Home`/`End`/`Del`/`Ctrl+W`/`Ctrl+U` cursor editing), or toggle boolean parameters.
  - **`Space`**: Toggle boolean parameters (e.g., `Hidden` toggle at index 4).
  - **`Ctrl+S`**: Open Save Config confirmation dialog (inspect diff preview, toggle backup, commit changes).
- **Log viewer controls**: `A` / `Space` (auto-scroll toggle), `P` (pause/resume), `W` (line wrapping), `C` (copy logs), `Y` (copy masked launch command), `R` (restart server), `S` (stop server and return to Dashboard), `Esc` (dismiss error bar).
- **Settings navigation (Tab 2)**: `↑` / `↓` / `PgUp` / `PgDn` / `Home` / `End` (navigate rows), `/` (live filter), `Space` (toggle boolean parameters such as `Transparent Background`, `Auto-Fit VRAM`, `Prompt Caching`, `Web UI`), `R` (rescan compute devices via `llama-server --list-devices`), `Enter` (open option selector modal for `Theme Preset`, `Port`, `Host`, `Load Mode`, `GPU Devices`, `MMProj Device`, etc., or file picker for `llama-server` / `models-dir`).
- **Modal dialogues**:
  - **Warn Discard Changes**: `Y` / `Enter` (confirm discard), `N` / `Esc` (cancel and return).
  - **Confirm Save Config**: `Space` (toggle backup), `↑` / `↓` / `PgUp` / `PgDn` / `Home` / `End` (scroll diff), `Enter` (save), `Esc` (cancel).

### 8. CLI Presets Generation & Tagging Conventions

- **Optional Server Path**: When running `llama-herd --ini`, a configured `llama-server` executable path is NOT required. Only the models directory (`models-dir`) must be resolved/available.
- **GitHub Release Naming**: GitHub Release names generated by actions should always match the tag name directly (e.g., `v1.0.x`) without prefixing them with `"Release "`.
- **Git Version Bump Commit**: Git version bump commits should format the version in the commit message using a `v` prefix (e.g., `chore: bump version to v1.0.20`).
- **Release Tags**: Release tags should be lightweight tags (e.g., `git tag v1.0.20`) instead of annotated tags to prevent tag/release formatting issues on GitHub.

### 9. Mandatory Pre-Release & Crates.io Checklist

> [!CAUTION]
> **Crates.io is strictly immutable.** Once a crate version is published to crates.io, its tarball, files, metadata, and README are frozen permanently and cannot be amended or overwritten.

Before creating any release git tag or running `cargo publish`, you MUST ALWAYS execute and verify this checklist:

1. **README Synchronization**:
   - Verify `cargo install llama-herd` is documented as the primary installation method at the top of Quick Start.
   - Verify prerequisites: MSRV (`rust-version` in `Cargo.toml`) matches the Rust toolchain version listed in `README.md` (e.g. `1.99+`).
   - Verify crates.io badge (`[![Crates.io](https://img.shields.io/crates/v/llama-herd.svg)](https://crates.io/crates/llama-herd)`) is present.
   - Verify all newly added CLI flags, hotkeys, TUI parameters, and theme presets are reflected in `README.md`.
2. **Documentation & Release Notes**:
   - Ensure `docs/` (`architecture.md`, `configuration.md`, `theming.md`) reflect all behavioral or schema changes.
   - Prepare clear, concise release notes for the GitHub Release matching git commit history.
3. **Packaging & Verification**:
   - Run `cargo publish --dry-run` and inspect the packaged file list and compressed archive size.
   - Verify `cargo test --all` and `cargo clippy --all-targets -- -D warnings` pass cleanly inside the packaged crate verification.
4. **Landing Page (`gh-pages`)**:
   - Verify landing page features and documentation reflect the new release.

