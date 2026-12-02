# AGENTS.md - Instructions & Conventions for AI Coding Agents

This document defines architectural boundaries, coding standards, quality gates, and operational mandates for AI agents (and human contributors) working on the `llama-herd` codebase.

---

## 1. Project Identity & Architecture Boundaries

**LlamaHerd** is a native Rust TUI & CLI companion for orchestrating, pairing, and routing local LLM services driven by `llama.cpp`'s `llama-server`. It manages process lifecycles, health monitoring, auto-recovery, dynamic preset generation (`models-preset.ini`), and ANSI log streaming.

### Explicit Architectural Boundaries:
- **Direct Client Connection (No Proxy)**: Clients connect directly to `llama-server` (or its router gateway). LlamaHerd does NOT act as an in-line HTTP reverse proxy for inference tokens.
- **No Parameter Mutation on Auto-Recovery**: If `llama-server` crashes, the supervisor restarts it with **identical, immutable launch parameters** (`SupervisorConfig`). It must NEVER alter VRAM allocation flags, context size, or `--n-gpu-layers` during recovery.
- **Low-Frequency Polling**: Host RAM and GPU VRAM stats are polled at low frequency (every 2 seconds) to avoid CPU spikes and lock contention.
- **Local Metrics Only**: Status tracking is local (subprocess PID checks, stdout/stderr stream parsing, REST `/health` checks). Do not scrape or poll heavy telemetry or sparklines.
- **No LoRA Adapters**: Dynamic LoRA adapter discovery and runtime injection are out of scope.

---

## 2. Core System Components

| Module | Purpose |
| :--- | :--- |
| `src/main.rs` | CLI entry point, argument parsing (`--ini`, `--router`), global configuration loading, and TUI lifecycle (`run_tui_with_options`). |
| `src/launcher.rs` | Builds command-line arguments for single-model and router modes, tracks active PIDs with multi-instance owner tagging (`active_pids.txt`), and terminates process trees (`terminate_process_tree`). |
| `src/discovery.rs` | Scans `models_dir`, runs pairing heuristics (draft models, `mmproj` vision projectors with precision/quant token stripping), detects GPU hardware topology (CUDA, ROCm, WDDM), resolves custom preset names per variant (`[llama-herd.custom-name]`), applies per-variant overrides (`[llama-herd.variant-overrides.<variant>]`), and generates `models-preset.ini` with variant filtering. |
| `src/topology.rs` | Live compute-device scanner (`llama-server --list-devices` with 30s TTL cache and topology fallback), hardware GPU topology scanner (CUDA `nvidia-smi`, ROCm `rocm-smi` / sysfs, WDDM), and multi-GPU `--tensor-split` allocator. |
| `src/config.rs` | Enforces strict TOML rules, key/value injection guards, context size parsing, and restricted parameter lists. |
| `src/config/model.rs` | Strongly typed model configuration schema (`ModelTomlConfig`) and serde deserializers. |
| `src/health.rs` | Polling engine for `GET /health` with IPv4 priority and bounded reads, classifying `HealthState` (`Healthy`, `Loading`, `Unhealthy`, `Recovering`). |
| `src/control.rs` | REST control dispatcher sending cancellation signals to `/v1/chat/completions/control` (triggered via `F4`) with bounded response reads. |
| `src/setup.rs` | Interactive setup wizard for first-time path configuration. |
| `src/tui/logs.rs` | Concurrent stdout/stderr log consumer, ANSI SGR sequence parser, log ring buffer (`MAX_LOGS = 5000`), multi-backend VRAM monitor (`sysfs`, CUDA, ROCm), and anti-crash-loop supervisor thread. |
| `src/tui/app/` | Application state machine (`mod.rs`), model variants grouping (`models.rs`), preset TOML/INI persistence (`preset_io.rs`), strongly-typed `DashboardParam` enum, and adaptive models folder watcher (`ModelsDirWatcher`). |
| `src/tui/input/` | Modular keyboard navigation, tab switching, parameter/option edit handlers, and modal dispatchers (`dashboard.rs`, `editing.rs`, `logs_view.rs`, `pickers.rs`, `settings.rs`, `mod.rs`). |
| `src/tui/ui/` | Modular Ratatui rendering engine: root layout (`mod.rs`), header/footer/warning chrome (`chrome.rs`), modal overlays (`modals.rs`), models & parameters panel (`dashboard.rs`), global settings (`settings.rs`), and logs display (`logs_view.rs`). |
| `src/tui/theme.rs`| Hybrid Theme System (Functional Palette + Procedural UI + 8 Built-in Presets + Custom theme + Transparency Override, 9 entries total). |
| `src/tui/picker.rs`| Interactive file and directory picker modal. |

---

## 3. Mandatory Development Rules

### Rule 1: Mandatory Theme Adherence
- **NO HARDCODED COLORS**: Hardcoding colors like `Color::Cyan`, `Color::White`, or `Color::Red` in `src/tui/ui/` or any UI component is strictly forbidden.
- Always use `state.theme.<property>` or pass a reference to the `Theme` struct.
- Map all new visual elements to an appropriate semantic field in the `Theme` struct.

### Rule 2: Mandatory Server Launch Flags
- `llama-server` **must** always be launched with `--log-colors on`. This is hard-coded in `src/launcher.rs` so that the ANSI log parser receives styled color escape codes.

### Rule 3: Strict TOML Key/Value Rules & Restrictions
- **No Underscores or Leading Dashes**: Keys in model TOML configs must not contain underscores (`_`) or start with a dash (`-`). Violating keys must be rejected/ignored at load time.
- **Injection Guard**: Option values must not start with `--` or `-` followed by alphabetic characters, and must not contain shell metacharacters (`;`, `&`, `|`).
- **Context Size Parsing**: Suffixes for `ctx-size` are strictly restricted to `'k'`/`'K'` (multiplying by 1024). Other suffixes (`'M'`, `'G'`) or non-numeric/negative values must be rejected.
- **Restricted Keys**: Any parameter managed by LlamaHerd (including `custom-name`, `custom-names`, `variants`, `variant-overrides`, `hidden`, `is-hidden`, `alias`, `models-dir`, `theme`, `theme-transparent`, `device`, `mmproj-device`, orchestrator settings, and server options; `is-default` is no longer supported) is strictly restricted in `RESTRICTED_KEYS` from arbitrary passthrough to prevent duplicate/conflicting flags.

### Rule 4: Windows & Cross-Platform Compatibility
- When querying process status or health endpoints, always account for Windows socket behaviors:
  - Do NOT overwrite a verified `HEALTHY` status with `UNHEALTHY` due to a transient socket timeout or polling blip.
  - Sockets sort IPv4 addresses first to eliminate Windows localhost IPv6 resolution delays, and responses are read via bounded streams (`stream.take(8192)`).
  - Process termination uses `terminate_process_tree(pid)`: on Windows using `taskkill /F /PID <pid> /T` (`CREATE_NO_WINDOW`) for complete process tree cleanup, and on Unix recursively terminating all child subprocesses via `sysinfo`.
- Paths must be converted safely between platform formats (`Path` and `PathBuf`).

### Rule 5: Keyboard Shortcuts Standard
- **Tab switching**: `F1` (Dashboard), `F2` (Settings), `F3` (Logs). Never use plain numeric keys `1`, `2`, `3` as global shortcuts to avoid intercepting text input.
- **Model selection & variant cycling**:
  - `↑` / `↓` / `PgUp` / `PgDn` / `Home` / `End` (Left panel): Navigate between base models (mouse wheel supported).
  - `/` (Left panel): Live filter models (`Enter` keeps filter, `Esc` clears).
  - `←` / `→` (Left panel): Cycle between available variants for selected model (`[B]`, `[D]`, `[V]`, `[DV]`).
  - `H` (Left panel): Toggle showing/hiding hidden models in the base models list (displays `[H]` badge on hidden models).
  - `Tab` / `Enter`: Switch focus to Preset Details & Parameters editing (`Esc` to return to Models).
- **Server operations**:
  - `F4`: Cancel active inference generation via REST control signal.
  - `F5`: Start selected preset model (guarded against launching hidden models).
  - `F6`: Start router mode server (hidden models are excluded from router presets).
  - `F7`: Restart active server process (or hot-reload router presets in-place when `[F7 Reload Router]` badge appears).
  - `F8`: Stop running server.
  - `Ctrl+C` (Global): Immediate safe shutdown and exit from any tab or modal (stops active `llama-server` and exits without blocking on modals; unmodified `c`/`C` in Logs copies full log history).
- **Dashboard parameter editing & saving**:
  - `Enter` (Left panel): Switch focus to Preset Details & Parameters (Right panel).
  - `Enter` / `Space` (Right panel): Edit parameter value or toggle boolean parameter (e.g. `Hidden` at index 4).
  - `Ctrl+S` (Dashboard): Open Save Config confirmation dialog (inspect diff preview, toggle backup, save changes).
  - `Esc`: Return focus to Models list (from Right panel).
- **Log viewer controls**: `A` / `Space` (auto-scroll toggle), `P` (pause), `W` (wrap toggle), `C` (copy full logs), `Y` (copy masked launch command), `R` (restart server), `S` (stop server and return to Dashboard), `Esc` (dismiss error bar).
- **Settings navigation (Tab 2)**: `↑` / `↓` / `PgUp` / `PgDn` / `Home` / `End` (navigate rows), `/` (live filter), `Space` (toggle boolean parameters such as `Transparent Background`, `Auto-Fit VRAM`, `Prompt Caching`, `Web UI`), `R` (rescan compute devices via `llama-server --list-devices`), `Enter` (open option dropdown modal for `Theme Preset`, `Port`, `Host`, `Load Mode`, `GPU Devices`, `MMProj Device`, etc., or file picker for `llama-server` / `models-dir`).
- **Modal dialogues**:
  - `Warn Discard Changes`: `Y` / `Enter` (confirm discard), `N` / `Esc` (cancel and return).
  - `Confirm Save Config`: `Space` (toggle backup), `↑` / `↓` / `PgUp` / `PgDn` / `Home` / `End` (scroll diff), `Enter` (save), `Esc` (cancel).

### Rule 6: Dashboard Parameters & Grouping Hierarchy
- Parameters on the Dashboard (Tab 1, right panel) are strongly typed via the `DashboardParam` enum (`0..=33`, `DashboardParam::COUNT = 34`):
  - **llama herd**: `Preset Name` (read-only), `Custom Name` (`DashboardParam::CustomName`, index 0), `Model File` (read-only), `Target Config File` (`DashboardParam::TargetConfigFile`, index 1), `Total Layers` (`DashboardParam::TotalLayers`, index 2), `Variants` (`DashboardParam::Variants`, index 3), `Hidden` (`DashboardParam::Hidden`, index 4).
  - **Common params**: `Context Size` (`DashboardParam::CtxSize`, index 5), `N-GPU-Layers` (`DashboardParam::Ngl`, index 6), `MMProj (Vision)` (`DashboardParam::Mmproj`, index 7), `MMProj Device` (`DashboardParam::MmprojDevice`, index 8), `N-CPU-MoE Layers` (`DashboardParam::NCpuMoe`, index 9), `MoE Cache (MiB)` (`DashboardParam::MoeCacheMib`, index 10).
  - **Sampling params**: `Temperature` (index 11), `Top P` (index 12), `Top K` (index 13), `Min P` (index 14), `Repeat Penalty` (index 15), `Repeat Last N` (index 16), DRY parameters (indexes 17-21).
  - **Server-specific params**: Reasoning/Thinking configurations (indexes 22-26: format, mode, budget, effort, preserve).
  - **Draft params**: Speculative decoding configurations (indexes 27-33).
- Never use magic numerical indices (`% 34` or raw integer matches); always use `DashboardParam::from_index`, `to_index`, `next_index`, and `prev_index`. Whenever adding, removing, or reordering parameters, update `DashboardParam` in `src/tui/app/mod.rs` and its matching rows in `src/tui/ui/dashboard.rs` and `src/tui/input/`.

### Rule 7: Anti-Crash-Loop & Fast Failure Protection
- If `llama-server` emits fatal CLI configuration errors (e.g. unknown options, invalid flags, missing files, or corrupted tensors) or crashes rapidly 4 consecutive times, the supervisor supervisor loop must immediately abort auto-restart, transition server state to `ERROR`, and log the exact diagnostic failure rather than entering an infinite CPU-consuming restart loop.

---

## 4. Quality Gates & Verification

Before submitting any code changes, all of the following quality gates must pass:

1. **Formatting**: `cargo fmt --check`
2. **Linter**: `cargo clippy -- -D warnings` (must be completely clean with zero warnings)
3. **Tests**: `cargo test` (all unit and integration tests must pass)
4. **Documentation**: Whenever adding features, modifying CLI flags, or altering TUI behaviors, update `README.md`, `GEMINI.md`, and all relevant guides in `docs/`.

---

## 5. Mandatory Pre-Release & Crates.io Checklist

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

