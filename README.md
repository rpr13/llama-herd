# 🦙 Llama-Herd (`llama-herd`)

> [!IMPORTANT]
> 🤖✨ **AI-First Software**: This project was designed and built with **very heavy use of agentic AI coding assistants** (including Antigravity, Gemini, and Claude) working in partnership with human developers to coordinate and route local Large Language Models (including many models sourced from Hugging Face). 🦾💻

<p align="center">
  <a href="https://crates.io/crates/llama-herd"><img src="https://img.shields.io/crates/v/llama-herd.svg" alt="Crates.io"></a>
  <a href="https://github.com/rpr13/llama-herd/actions"><img src="https://github.com/rpr13/llama-herd/actions/workflows/rust.yml/badge.svg" alt="Build Status"></a>
  <img src="https://img.shields.io/badge/Platform-Linux%20%7C%20macOS%20%7C%20Windows-blue?logo=linux&logoColor=white" alt="Platforms">
  <img src="https://img.shields.io/badge/License-MIT%20%2F%20Apache--2.0-blue" alt="License">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Built_with-Agentic_AI-blueviolet?logo=googlegemini&logoColor=white" alt="AI Assisted">
  <img src="https://img.shields.io/badge/Powered_by-llama.cpp-yellow?logo=openllama&logoColor=black" alt="llama.cpp">
  <img src="https://img.shields.io/badge/API-OpenAI%20Compatible-darkgreen?logo=openai&logoColor=white" alt="OpenAI Compatible">
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Rust-2024-orange?logo=rust&logoColor=white" alt="Rust 2024">
  <img src="https://img.shields.io/badge/UI-Ratatui-red?logo=terminal&logoColor=white" alt="Ratatui">
  <img src="https://img.shields.io/badge/Linter-Clippy-yellow?logo=rust&logoColor=white" alt="Clippy Enforced">
  <img src="https://img.shields.io/badge/Code%20Style-Prettier-ff69b4?logo=prettier&logoColor=white" alt="Prettier">
</p>

**Llama-Herd** is a high-performance, native Rust Terminal User Interface (TUI) and Command Line Interface (CLI) companion for orchestrating, pairing, and routing local Large Language Model (LLM) services driven by `llama.cpp`'s `llama-server`.

---

## Why Llama-Herd?

Running local LLMs via raw `llama-server` command lines is often brittle and manually tedious. `Llama-Herd` orchestrates the lifecycle of your models automatically: it auto-discovers GGUFs, applies naming heuristics to pair draft and vision sub-models, enforces strict TOML parameter safety, parses and displays ANSI log streams live in Ratatui, and routes request traffic dynamically in Multi-Model Router modes.

### Key Capabilities

- 🛠️ **Auto-Discovery & Pairing**: Instantly pairs base models with compatible speculative drafts or vision projectors using filename heuristics, with variant filtering (`variants = ["base", "draft-vision"]`), custom preset naming (`[llama-herd.custom-name]`), and interactive variant badge cycling (`[B]`, `[D]`, `[V]`, `[DV]`) directly on the Dashboard.
- 👁️ **Model Hiding & Visibility Toggle**: Flag models with `hidden = true` (or `is-hidden = true`) in model TOML configs to exclude them from `models-preset.ini` generation, Router Mode serving, and the primary dashboard list. Toggle visibility in the Left Panel with `H` (showing `[H]` badges) and toggle hidden status directly at parameter index 4.
- 🖲️ **Live Compute-Device Discovery & Multi-GPU Allocator**: Probes `llama-server --list-devices` (with topology fallback across NVIDIA CUDA, AMD ROCm, and Windows WDDM, plus `[R]` rescan in Settings `F2`) for interactive `device` (`"auto"` default for all GPUs, explicit IDs like `CUDA0`/`CUDA0,CUDA1`, or `"none"` for CPU-only) and global/per-model `mmproj-device` routing. Auto-calculates ratio-based `--tensor-split` with a 12% safety headroom buffer (suppressed for single-GPU or `"none"`) and injects `--fit-on` / `-fitt 1024` parameters.
- 🛡️ **Subprocess Supervisor & Auto-Recovery**: Supervises `llama-server` lifecycle, captures immutable launch configurations (`SupervisorConfig`), and automatically respawns crashed instances upon failure or OOM without parameter drift.
- 🩺 **Health Monitoring & Generation Cancellation**: Non-blocking REST polling against `/health` tracking `HealthState` badges (`HEALTHY`, `LOADING`, `UNHEALTHY`, `RECOVERING`). Allows immediate inference generation cancellation with `F4` via `POST /v1/chat/completions/control`.
- 🔒 **Configuration & Option Safety**: Enforces strict TOML key/value validation, filtering out option/command injection flags, restricting context size suffixes strictly to `'k'`/`'K'`, and performing safe sequential port searches (retrying up to +10).
- ⚙️ **Robust Process Orchestration**: Spawns and monitors `llama-server` subprocesses, tracking active PIDs in `active_pids.txt` and terminating orphaned or zombie instances cleanly across Windows (`taskkill`) and Unix (`process.kill()`).
- 🖥️ **Interactive Control Center**: Provides a rich Ratatui TUI dashboard showing real-time PID, active port, model name, low-frequency RAM/VRAM utilization bars, health status badges, and editable preset parameters (including Custom Name, Context Size, GPU Offload, Samplers, and Speculative Decoding).
- 🎨 **ANSI Log Parser**: Streams subprocess logs directly into terminal frames, parsing graphic coloring codes into styled spans with autoscroll (`A` / `Space`), pause (`P`), line wrapping (`W`), and clipboard export (`C`).
- 🎨 **Customizable TUI Theme System & Live Presets**: Features 8 built-in programmer themes (Gruvbox Dark, VS Code Dark+, IntelliJ Dark, Catppuccin Mocha, Tokyo Night, Nord, One Dark, and Default) plus a fully customizable `theme.toml` (9 theme options total), independent background transparency toggle, instant in-memory theme switching, and automatic live hot-reloading for custom `theme.toml`.
- 🔀 **Dynamic Preset Routing**: Coordinates on-demand model loading and routing configurations (governed by generated `models-preset.ini` files).
- 🔄 **Dynamic Hot Reloading**: Automatically scans the models directory at runtime with active-writes stability checks (deferring updates during downloads) and alerts users with TUI warning bars when edits are unsaved.

---

## Quick Start

### Prerequisites

1. **Rust Toolchain**: Install stable Rust using [rustup](https://rustup.rs/) (v1.99+ required).
2. **llama-server**: Install `llama.cpp` and build or download the `llama-server` binary.

### Installation

#### From Crates.io (Recommended)

```bash
cargo install llama-herd
```

#### From Git (Latest `main`)

```bash
cargo install --git https://github.com/rpr13/llama-herd.git
```

#### From Source

```bash
# Clone the repository
git clone https://github.com/rpr13/llama-herd.git
cd llama-herd

# Install the binary globally in your Cargo path
cargo install --path .
```

### Execution Commands

```bash
# Start LlamaHerd. An interactive wizard will guide you on first launch.
llama-herd

# Start LlamaHerd and immediately launch Router Mode
llama-herd --router

# Generate models-preset.ini dynamically inside your models directory and exit immediately
llama-herd --ini
```

---

## Configuration Snippet

Llama-Herd reads custom parameters from `.toml` files matching your `.gguf` models (e.g. `Qwen2.5-7B-Instruct.toml` for `Qwen2.5-7B-Instruct.gguf`).

```toml
# Llama-Herd Orchestration Settings
[llama-herd]
draft = "Qwen2.5-1.5B-Instruct.gguf"
total-layers = 28 # optional, used only for --N deltas like ngl = "--4"
variants = "draft-vision" # or: ["base", "draft-vision"]
hidden = false # or: is-hidden = true (excludes from presets & router, hidden in list)

# Optional per-variant launch overrides (ctx-size, ngl, mmproj-device, temp, top-p, top-k):
[llama-herd.variant-overrides.draft-vision]
ctx-size = "16k"
ngl = 28
mmproj-device = "none" # optional: "auto", backend ID (e.g. "CUDA1"), or "none" for CPU-only
temp = 0.7

# Optional custom preset naming per variant (or shorthand `custom-name = "my-preset"` under [llama-herd]):
[llama-herd.custom-name]
base = "qwen-base"
draft = "qwen-fast"
vision = "qwen-vl"
draft-vision = "qwen-vl-fast"

# llama-server long option parameters
[llama-server-long]
ctx-size = "32k"
ngl = "auto" # stays "auto" for --fit on; or integer / "--4" delta
mmproj-device = "auto" # "auto" (follow --device), backend ID (e.g. "CUDA1"), or "none"
spec-type = "draft-mtp"
slot-prompt-similarity = 0.5
min-p = 0.05
repeat-penalty = 1.05
repeat-last-n = 64
reasoning = "on"
reasoning-format = "deepseek"
reasoning-budget = 1024
reasoning-effort = "high"
reasoning-preserve = true

# llama-server short option parameters (e.g. -sps 0.6)
[llama-server-short]
sps = 0.6
```

---

## Keyboard Shortcuts

| Key | Tab / Context | Function |
| :--- | :--- | :--- |
| `F1` | Global | Dashboard: Preset Details & Parameters |
| `F2` | Global | Global Settings & Hardware Allocation |
| `F3` | Global | Real-Time Log Viewer & Stream Monitor |
| `F4` | Global | **Cancel active inference generation** via REST control signal |
| `F5` | Global | **Start selected preset model** (guarded: cannot start hidden models) |
| `F6` | Global | **Start Router Mode** server (hidden models excluded from presets) |
| `F7` | Global | **Restart running server** (or hot-reload router with regenerated presets when `[F7 Reload Router]` badge appears) |
| `F8` | Global | **Stop / kill running server** |
| `↑` / `↓` / `PgUp` / `PgDn` / `Home` / `End` | Dashboard (Left Panel) | Navigate between base models in list (mouse wheel supported) |
| `/` | Dashboard (Left Panel) / Settings (`F2`) | Filter models or global settings live (`Enter` keeps filter, `Esc` clears) |
| `←` / `→` | Dashboard (Left Panel) | Cycle between available variants for selected model (`[B]`, `[D]`, `[V]`, `[DV]`) |
| `H` | Dashboard (Left Panel) | Toggle showing/hiding hidden models in list (`[H]` badge) |
| `Tab` | Dashboard | Toggle focus between Models (Left) and Preset Details & Parameters (Right) |
| `Enter` | Dashboard | Focus parameter editing (Left panel) or edit parameter / toggle boolean (Right panel) |
| `Space` | Dashboard (Right Panel) | Toggle boolean parameter value (e.g., `Hidden` toggle at index 4) |
| `Ctrl+S` | Dashboard | Open **Save Config confirmation dialog** (inspect diff preview, toggle backup, save) |
| `Esc` | Dashboard / Settings / Logs | Return focus to Models list (from Right panel), clear filter, or dismiss warning bar |
| `←` / `→` / `Home` / `End` / `Del` / `Ctrl+W` / `Ctrl+U` | Text Input Modals | Move cursor, delete at cursor, delete previous word, or clear input |
| `↑` / `↓` / `PgUp` / `PgDn` / `Home` / `End` | Settings (`F2`) | Navigate global settings rows |
| `Space` | Settings (`F2`) | Toggle boolean setting (e.g., `Transparent Background`, `Auto-Fit VRAM`, `Web UI`, `Prompt Caching`) |
| `Enter` | Settings (`F2`) | Open option selector modal (`Theme Preset`, `Port`, `Host`, `Load Mode`, `GPU Devices`, `MMProj Device`) or file picker |
| `R` | Settings (`F2`) | Rescan compute devices via `llama-server --list-devices` |
| `A` / `Space` | Logs (`F3`) | Toggle autoscroll (jump to bottom when active) |
| `P` | Logs (`F3`) | Pause / resume real-time log ingestion |
| `W` | Logs (`F3`) | Toggle line wrapping |
| `C` | Logs (`F3`) | Copy full log buffer to system clipboard |
| `Y` | Logs (`F3`) | Copy masked launch command to system clipboard (secrets and keys redacted) |
| `R` | Logs (`F3`) | Restart active server process |
| `S` | Logs (`F3`) | Stop active server process and return to Dashboard (Tab 1) |
| `Ctrl+C` | Global | Safe shutdown and exit |
| `Y` / `Enter` | Discard Changes Modal | Confirm discarding unsaved changes |
| `N` / `Esc` | Discard Changes Modal | Cancel and return to editor |
| `Space` | Save Config Modal | Toggle backup creation before saving |
| `↑` / `↓` / `PgUp` / `PgDn` | Save Config Modal | Scroll diff preview |

---

## Deep Dives & Reference

For comprehensive details on how to design, configure, or optimize Llama-Herd, refer to:

- 🏛️ **[Architecture & System Design](docs/architecture.md)**: Visual flowchart, directory structures, and module architecture breakdown.
- ⚙️ **[Configuration & Performance Optimization](docs/configuration.md)**: Global settings, model config keys list, API routing endpoints, and tuning tips.
- 🎨 **[TUI Theming & Customization](docs/theming.md)**: Design principles, functional palette schema, and procedural UI behaviors.
- 🤖 **[AI Agents & Contributor Guidelines](AGENTS.md)**: Architectural boundaries, quality gates, and rules for coding assistants.

---

## Credits & Acknowledgments

- **llama.cpp**: The core execution engine for high-performance GGUF quantization inference.
- **Ratatui**: The excellent Terminal UI framework enabling the interactive dashboard interface.
- **Crossterm**: Safe, cross-platform terminal control backend.
- **serde & toml**: Type-safe configuration loading, serialization, and validation.
- **regex**: Powering log parsing, ANSI graphic sequence stripping, and tokenizer heuristic matching.
- **arboard**: Cross-platform system clipboard access for log copying.
- **sysinfo**: Local system checks and subprocess health metrics.
- **AI Assistants**: Deepmind's Antigravity agent, Google's Gemini, and Anthropic's Claude, which were heavily involved in the codebase design, refactoring, and testing.
