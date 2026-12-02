# Configuration, Reference, & Performance Guide

This guide details all available configuration variables, parameters, API endpoints, advanced usage examples, and performance optimization techniques for `Llama-Herd`.

---

## Environment Variables

- `TERM`: Defines the terminal capabilities. Needs to be set to a 256-color profile (e.g., `xterm-256color` or `screen-256color`) to properly display TUI borders and styled ANSI logs.

---

## Global Configuration (`config.toml`)

Placed inside the platform-specific global configuration directory to define global settings shared across all presets:

- **Linux/Unix**: `~/.config/llama-herd/config.toml`
- **Windows**: `%APPDATA%\llama-herd\config.toml`
- **macOS**: `~/Library/Application Support/llama-herd/config.toml`

| Parameter      | Default       | Type       | Description                                                                                                                                                                                                                                                                                            |
| :------------- | :------------ | :--------- | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `host`         | `"127.0.0.1"` | String     | Host binding IP for `llama-server`.                                                                                                                                                                                                                                                                    |
| `port`         | `"9931"`      | String/Int | Listen port for incoming inference requests. Managed globally in the Settings tab; llama-herd dynamically finds the next available TCP port sequentially (up to 10 consecutive ports starting at 9931 or the requested port) if set to `"auto"` or occupied, returning an error if none are available. |
| `flash-attn`   | `"auto"`      | String     | Enables flash attention processing (`"auto"`, `"on"` / `"1"`, or `"off"` / `"0"`).                                                                                                                                                                                   |
| `cache-type-k` | `"f16"`       | String     | Quantization format for KV cache keys (e.g. `"f16"`, `"q8_0"`, `"q4_0"`).                                                                                                                                                                                              |
| `cache-type-v` | `"f16"`       | String     | Quantization format for KV cache values (e.g. `"f16"`, `"q8_0"`, `"q4_0"`).                                                                                                                                                                                            |
| `kv-unified`   | `true`        | Boolean    | Enables unified KV cache for keys and values.                                                                                                                                                                                                                          |
| `ctx-checkpoints` | `32`          | Integer    | Max number of context checkpoints to create per slot.                                                                                                                                                                                                                  |
| `checkpoint-min-step` | `8192`     | Integer    | Minimum spacing between context checkpoints in tokens (defaults to 8192, 0 = no minimum).                                                                                                                                                                              |
| `no-mmap`         | `false`       | Boolean    | Disable memory-mapping for model files, loading everything directly into physical RAM.                                                                                                                                                                                |
| `models-max`   | `1`           | Integer    | Max loaded models concurrently hosted in Router Mode.                                                                                                                                                                                                                   |
| `sleep-idle-seconds` | `-1`    | Integer    | Number of seconds of idle time before `llama-server` unloads models to sleep (`-1` = disabled).                                                                                                                                                                        |
| `models-memory-margin` | `0`   | Integer    | Device memory margin in MiB required before loading a new model in Router Mode, triggering LRU eviction (`0` = disabled).                                                                                                                                              |
| `batch-size`   | `2048`        | Integer    | Processing batch size (`-b`).                                                                                                                                                                                                                                                                          |
| `ubatch-size`  | `512`         | Integer    | Processing micro-batch size (`-ub`).                                                                                                                                                                                                                                                                   |
| `threads`      | `"-1"`        | String/Int | Thread count allocation (`-t`). Defaults to `-1` (auto-detect threads).                                                                                                                                                                                                                                |
| `api-key`      | `"disabled"`  | String     | API key for server authorization. Use `"disabled"` to turn off.                                                                                                                                                                                                                                        |
| `metrics`      | `false`       | Boolean    | Enable the `/metrics` Prometheus endpoint on `llama-server`.                                                                                                                                                                                                                                           |
| `ui`           | `true`        | Boolean    | Enable/Disable standard Web UI host wrapper. Managed globally in the Settings tab.                                                                                                                                                                                                                     |
| `log-verbosity` | `3`          | Integer    | Log verbosity threshold (0: generic, 1: error, 2: warning, 3: info, 4: trace, 5: debug).                                                                                                                                                                                                                |
| `cache-ram`    | `8192`        | Integer    | Maximum cache size in MiB for context swapping/checkpoints (-1 = no limit, 0 = disable).                                                                                                                                                                                                               |
| `cache-prompt` | `true`        | Boolean    | Enable prompt caching to avoid re-evaluating common prompt prefixes. Maps to `--no-cache-prompt` when disabled.                                                                                                                                                                                        |
| `context-shift`| `false`       | Boolean    | Use context shift to automatically slide context window on infinite text generation.                                                                                                                                                                                                                   |
| `mlock`        | `false`       | Boolean    | Force system to lock model weights in physical RAM to prevent swapping/paging memory to disk.                                                                                                                                                                                                          |
| `numa`         | `"none"`      | String     | Attempt NUMA system memory optimizations (distribute, isolate, numactl, or none).                                                                                                                                                                                                                      |
| `split-mode`   | `"layer"`     | String     | How to split model across multiple GPUs (layer, row, tensor, none).                                                                                                                                                                                                                                    |
| `device`       | `"auto"`      | String     | Compute devices to use for LLM offloading (`llama-server --device`). `"auto"` uses all available GPUs (omits `--device`), explicit backend IDs (e.g., `"CUDA0"` or `"CUDA0,CUDA1"`) target specific devices, and `"none"` passes `--device none` for explicit CPU-only execution. |
| `mmproj-device` | `"auto"`     | String     | Compute device for multimodal vision projector offloading (`llama-server --mmproj-device`). `"auto"` follows `--device`, an explicit backend ID (e.g., `"CUDA1"`) pins `mmproj` to that device, and `"none"` forces CPU-only `mmproj` without GPU offload. |
| `api-key-file` | `"none"`      | String     | The path to a file containing authorized API keys, one per line.                                                                                                                                                                                                                                       |
| `ssl-key-file` | `"none"`      | String     | Path to a PEM-encoded private key file to enable secure HTTPS communication.                                                                                                                                                                                                                          |
| `ssl-cert-file`| `"none"`      | String     | Path to a PEM-encoded SSL certificate file to enable secure HTTPS communication.                                                                                                                                                                                                                       |
| `theme`        | `"default"`   | String     | Active theme preset (`default`, `gruvbox-dark`, `vscode-dark`, `intellij-dark`, `catppuccin-mocha`, `tokyo-night`, `nord`, `one-dark`, `custom`).                                                                                                                      |
| `theme-transparent` | `false`  | Boolean    | Enable terminal background transparency (`Color::Reset` for `bg`, `header-bg`, `footer-bg`). Defaults to `true` for `default` theme and `false` for authentic solid preset backgrounds.                                                                                 |

### Visual Settings Grouping (Settings Tab)

Global settings are visually categorized in the Settings Tab (Tab 2) using styled headers:
- **llama herd**: Unique orchestrator settings (`llama-server` path, `models-dir` path, `Theme Preset`, `Transparent Background`, and `models-max` active models).
- **Common params**: Standard connection and performance parameters (`host`, `port`, `threads`, cache sizes, offload options, `device` & `mmproj-device` with live `--list-devices` selector and `[R]` rescan, memory locking, and SSL certificates).
- **Server-specific params**: Metrics endpoints, prompt caching toggles, and Web UI enablement.

---

## Model-Specific Configuration (`<model-name>.toml`)

Configured next to a `.gguf` file (e.g. `Qwen2.5-7B-Instruct.toml` for `Qwen2.5-7B-Instruct.gguf`).

### TOML Resolution & Prefix Matching Hierarchy

LlamaHerd resolves model configurations using a hierarchy that supports shorthand, shared configurations across multiple quantization variants:

1. **Exact Match**: Checks for a TOML file matching the exact model filename (e.g., `model-name-q5_0.toml` for `model-name-q5_0.gguf`).
2. **Prefix Match**: If no exact match is found, LlamaHerd searches for a shortened TOML file whose name matches the model's filename prefix (e.g., `model-name.toml` matching `model-name-q4_0.gguf` and `model-name-q5_0.gguf`).
3. **Default Fallback**: If neither matches, it defaults to creating/checking the exact match path.

Inside the TUI, you can edit and save the target TOML filename. Selecting the target configuration field opens a modal popup where you can cycle through similar prefix-matching TOML templates in the models directory using the `Up` and `Down` arrow keys.

### TOML Key & Value Validation Rules

1. **Keys Rules**: Keys must not contain underscores (`_`) (use hyphens instead) and must not start with a dash (`-`). Violating keys are ignored at parse-time to guarantee command line safety.
2. **Values Injection Guard**: All option values are checked to prevent option/command injection. Values starting with a double dash (`--`), starting with a single dash followed by alphabetic characters (e.g., `-v`), containing shell metacharacters (e.g., `;`, `&`, `|`), or using objects are rejected. Single negative numeric values or decimals (e.g. `-1`, `-0.5`) are allowed, and `--<digits>` layer delta strings (e.g. `--10`) are allowed specifically for GPU layer options (`ngl`, `n-gpu-layers`, `gpu-layers-draft`, `draft-ngl`, `ngld`).
3. **Context Size Suffix Restriction**: The `ctx-size` parser strictly accepts numeric values or strings with a `'k'` or `'K'` suffix (multiplying by 1024), rejecting other suffixes (like `'M'` or `'G'`) or non-numeric/negative values to prevent massive VRAM over-allocation.

### Configuration Tables

- **`[llama-herd]`**: Custom parameters processed internally by `llama-herd` (like `custom-name`, `is-draft`, `total-layers`, etc.) and excluded from direct `llama-server` CLI arguments.
- **`[llama-server-long]`**: Mapped to long options for `llama-server`. For example, `ctx-size = "32k"` becomes `--ctx-size 32768`.
- **`[llama-server-short]`**: Mapped to short options for `llama-server`. For example, `sps = 0.6` becomes `-sps 0.6`.
- **Root level**: Any parameters written directly at the root level (no table) are treated as long options, maintaining full backward compatibility.

### List of Configuration Keys

#### Llama-Herd Orchestration Settings (`[llama-herd]`)

| Key                          | Default | Type         | Description                                                                          |
| :--------------------------- | :------ | :----------- | :----------------------------------------------------------------------------------- |
| `is-draft` / `is-draft-only` | `false` | Boolean      | Designates the GGUF file as a speculative draft (hides it from the primary lists).   |
| `custom-name` / `custom-names` | `none` | String/Table | Custom preset section header alias or per-variant mapping table (`[llama-herd.custom-name]`). |
| `draft` / `draft-model`      | `none`  | String       | Specific draft model file to pair with (use `"none"` or `"false"` to block pairing). |
| `mmproj`                     | `none`  | String       | Explicit vision projector filename to couple with this model.                        |
| `total-layers`               | `none`  | Integer      | Total structural layers of the neural network (used to compute double-minus delta offloading such as `ngl = "--4"`). |
| `variants`                   | `"all"` | String/Array | Controls which preset variants are generated (`"base"`, `"draft"`, `"vision"`, `"draft-vision"`, or `"all"`). Accepts a single string or array of strings. |
| `variant-overrides`          | `none`  | Table        | Granular per-variant parameter overrides (`[llama-herd.variant-overrides.<variant>]`) for `ctx-size`, `n-gpu-layers`/`ngl`, `mmproj-device`, `temp`, `top-p`, and `top-k`. |
| `hidden` / `is-hidden`       | `false` | Boolean      | Excludes model from `models-preset.ini` generation, Router Mode serving, and the primary dashboard list unless toggled with `H`. |

##### Custom Preset Naming (`custom-name`)

The `custom-name` option allows overriding the generated preset section headers in `models-preset.ini` and the display labels in the TUI:

- **Per-Variant Table (`[llama-herd.custom-name]`)**: Specify distinct custom names for each variant:
  ```toml
  [llama-herd.custom-name]
  base = "my-model"
  draft = "my-model-fast"
  vision = "my-model-vl"
  draft-vision = "my-model-vl-fast"
  ```
- **Shorthand String (`custom-name = "..."`)**: Providing a string directly under `[llama-herd]` (or at the root level) assigns that name to the `"base"` variant.
- **TUI Dashboard Editing**: In the TUI Dashboard (`F1`), the `Custom Name` parameter appears under the `llama herd` parameter group (index 0). Editing and applying this parameter assigns the custom name to whichever model variant is currently selected.

##### Preset Variant Filtering (`variants`)

The `variants` option (under `[llama-herd]` or at the root level) controls which preset variants are generated during model discovery when speculative draft models or multimodal vision projectors are found:

- `"base"`: Generates the standalone base model preset (without draft or vision pairing).
- `"draft"`: Generates the speculative draft paired preset.
- `"vision"`: Generates the multimodal vision projector paired preset (`mmproj`).
- `"draft-vision"`: Generates the combined speculative draft and vision projector preset.
- `"all"` (default when omitted): Automatically generates all applicable paired variants based on discovered files.

Example configuration:

```toml
[llama-herd]
variants = "draft-vision"
# or: variants = ["base", "draft-vision"]
```

If a configured variant is unavailable (for example, `"draft-vision"` is requested but no draft model or vision projector exists), LlamaHerd automatically falls back to generating the `"base"` model preset.

##### Per-Variant Parameter Overrides (`variant-overrides`)

The `variant-overrides` table (configured under `[llama-herd.variant-overrides.<variant>]` or `[variant-overrides.<variant>]`) allows configuring specific launch parameters tailored to each variant (`base`, `draft`, `vision`, `draft-vision`).

This is particularly useful when draft or vision variants require smaller context windows or adjusted GPU layer offloads to fit comfortably within VRAM alongside draft models or vision projectors:

```toml
[llama-herd]
variants = ["base", "draft-vision"]

# Standard parameters applied to base model
[llama-server-long]
ctx-size = "32k"
ngl = "auto"
temp = 0.8

# Granular overrides specifically for the combined draft + vision variant
[llama-herd.variant-overrides.draft-vision]
ctx-size = "16k"
ngl = 28
mmproj-device = "none"
temp = 0.6
```

Supported per-variant override parameters:
- `ctx-size`: Model context window (e.g. `"16k"`, `16384`)
- `ngl` / `n-gpu-layers`: Number of layers offloaded to GPU
- `mmproj-device`: Multimodal vision projector compute device (`"auto"`, backend ID like `"CUDA1"`, or `"none"` for CPU-only)
- `temp`: Sampling temperature
- `top-p`: Top-P nucleus sampling
- `top-k`: Top-K sampling

##### Model Hiding (`hidden` / `is-hidden`)

The `hidden` (or `is-hidden`) option allows excluding auxiliary, test, or inactive models from dynamic preset generation and the main dashboard view:

- **Preset & Router Exclusion**: Hidden models are completely omitted from `models-preset.ini`. Consequently, Router Mode (`F6`) will never load or route requests to a hidden model.
- **Dashboard Visibility Toggle**: In the Dashboard (`F1`) left panel, hidden models are filtered out by default to keep the list clean. Pressing `H` toggles visibility of hidden models, rendering them with a `[H]` badge.
- **Parameter Override Toggle**: On the right panel, parameter index 4 (`Hidden`) displays the model's current hiding state. Pressing `Enter` or `Space` toggles the value between `true` and `false`. Changes can then be persisted to the model's TOML config via `Ctrl+S`.
- **F5 Launch Guard**: LlamaHerd enforces a launch guard preventing accidental execution of hidden models. Pressing `F5` on a hidden model is ignored until the model is unhidden.
- **Fallback Discovery**: If all models in the models directory are hidden, LlamaHerd automatically falls back to discovering hidden presets (`discover_hidden_presets`) so you can inspect and configure models without being blocked by an empty list error.

> [!NOTE]
> **Draft & Multimodal Projector Discovery Heuristics**:
> When scanning for matching vision projectors (`mmproj`) or draft models, LlamaHerd cleans filenames by ignoring size tokens (`12b`, `26b`), quantization tags (`q8_0`, `q4_k_m`), and precision markers (`f32`, `fp32`, `bf16`, `f16`). This ensures projectors like `gemma-4-12b-it-mmproj-F32.gguf` cleanly match complex model names like `gemma-4-12B-it-heretic.Q8_0.gguf`. Furthermore, when saving variants configuration or switching models, your selected variant (`[B]`, `[D]`, `[V]`, `[DV]`) is preserved.

#### Llama-Server Option Overrides (`[llama-server-long]` or `[llama-server-short]`)

| Key                | Default      | Type       | Description                                                                                                  |
| :----------------- | :----------- | :--------- | :----------------------------------------------------------------------------------------------------------- |
| `ctx-size`         | `none`       | String/Int | Overrides context size (supports standard human shorthand with `'k'`/`'K'` suffixes: e.g., `"8k"`, `"32k"`). |
| `ngl`              | `none`       | String/Int | GPU offloaded layers count (supports `"auto"` and `--N` deltas when `total-layers` is set).               |
| `temp`             | `0.8`        | Float      | Fallback model temperature parameter.                                                                        |
| `top-p`            | `0.95`       | Float      | Top-p sampling probability limit.                                                                            |
| `top-k`            | `40`         | Integer    | Top-k sampling candidate count.                                                                              |
| `reasoning`        | `"auto"`     | String     | Controls formatting for reasoning outputs (`"on"` maps to deepseek formats, `"off"`, or `"auto"`).           |
| `cache-type-k`     | `"f16"`      | String     | Quantization format for KV cache keys (`"f16"`, `"q8_0"`, `"q4_0"`, etc.).                                   |
| `cache-type-v`     | `"f16"`      | String     | Quantization format for KV cache values (`"f16"`, `"q8_0"`, `"q4_0"`, etc.).                                 |
| `kv-unified`       | `true`       | Boolean    | Unified KV cache override.                                                                                   |
| `ctx-checkpoints`  | `32`         | Integer    | Overrides the max number of context checkpoints to create per slot.                                          |
| `checkpoint-min-step` | `256`    | Integer    | Overrides the minimum spacing between context checkpoints in tokens.                                         |
| `no-mmap`          | `false`      | Boolean    | Overrides memory-mapping for model loading.                                                                  |
| `api-key`          | `"disabled"` | String     | API key server authorization.                                                                                |
| `metrics`          | `false`      | Boolean    | Metrics Prometheus endpoint enablement.                                                                      |
| `log-verbosity`   | `3`          | Integer    | Overrides the log verbosity threshold (0: generic, 1: error, 2: warning, 3: info, 4: trace, 5: debug).         |
| `min-p`            | `none`       | Float      | Minimum-p sampling threshold.                                                                                |
| `repeat-penalty`   | `none`       | Float      | Penalty for repeating tokens during generation.                                                               |
| `repeat-last-n`    | `none`       | Integer    | Number of previous tokens to penalize for repeating.                                                         |
| `reasoning-format` | `"auto"`     | String     | Format for reasoning extraction (auto, none, deepseek, deepseek-legacy).                                      |
| `reasoning-budget` | `none`       | Integer    | Reasoning budget in tokens for reasoning/thinking models.                                                     |
| `reasoning-effort` | `none`       | String     | Default reasoning effort level (`"default"`, `"minimal"`, `"low"`, `"medium"`, `"high"`, `"xhigh"`, `"max"`). |
| `reasoning-preserve` | `none`     | Boolean    | Preserve reasoning content across conversation turns (`--reasoning-preserve` / `--no-reasoning-preserve`).    |
| `load-mode`        | `"auto"`     | String     | Memory loading mode (`-lm`, `--load-mode`): `auto`, `none`, `mmap`, `mlock`, `mmap+mlock`, or `dio`.         |
| `spec-type`        | `none`       | String     | Speculative decoding mode (`"draft-mtp"`, `"draft-simple"`, `"draft-eagle3"`, `"draft-dflash"`, `"draft-dspark"`). |
| `spec-draft-n-max` | `4`          | Integer    | Max speculative draft token predictions per slots.                                                           |
| `spec-draft-p-min` | `0.0`        | Float      | Minimum probability threshold for speculative tokens.                                                        |
| `spec-draft-n-ubatch` | `none`    | Integer    | Physical micro-batch size for the draft model context to spare VRAM (e.g., `8` or `16`).                     |
| `spec-draft-sampling` | `"greedy"`| String     | Speculative draft sampling strategy: `"greedy"` or `"probabilistic"` (with target rejection sampling).     |
| `moe-cache-mib`    | `none`       | Integer    | GPU cache size in MiB for MoE experts offloaded to CPU memory (`--moe-cache-mib`).                          |
| `tensor-split`     | `none`       | String     | Proportion of model to offload to each GPU (e.g., `"3,1"` or `"1,1"`). Auto-calculated when multi-GPU is detected. |
| `fit` / `fit-on`   | `on`         | String     | Fit model layers into available VRAM automatically across detected GPUs.                                     |
| `fitt`             | `1024`       | Integer    | Target context tokens reserved when fitting layers into available VRAM.                                      |
| `mmproj-device`    | `"auto"`     | String     | Compute device override for multimodal vision projector offloading (`--mmproj-device`): omit (or leave blank in Dashboard) to inherit global `mmproj-device`, `"auto"` to follow `--device` (overrides non-`"auto"` global in both Single Mode and Router INI), explicit backend ID (e.g., `"CUDA1"`), or `"none"` (CPU-only). |

### Visual Parameters Grouping (Dashboard Tab)

Model preset parameters are visually grouped in the Preset Details & Parameters panel on Tab 1 (Dashboard) using styled headers (total 34 parameters: indices 0..=33):
- **llama herd**: Unique orchestrator parameters: Preset Name (read-only), Custom Name (index 0), Model File (read-only), Target Config File (index 1), Total Layers (index 2), Variants (index 3), and Hidden (index 4).
- **Common params**: Main options: Context Size with human-readable k-approximation (index 5), GPU Layers (index 6), MMProj vision projector (index 7), MMProj Device (index 8), N-CPU-MoE Layers (index 9), and MoE Cache in MiB (index 10).
- **Sampling params**: Sampling hyper-parameters: Temperature (index 11), Top P (index 12), Top K (index 13), Min P (index 14), Repeat Penalty (index 15), Repeat Last N (index 16), and DRY sampler parameters (indices 17-21).
- **Server-specific params**: Reasoning Format (index 22), Reasoning Mode (index 23), Reasoning Budget (index 24), Reasoning Effort (index 25), and Reasoning Preserve (index 26).
- **Draft params**: Speculative decoding parameters: Draft Model (index 27), Draft NGL Layers (index 28), Speculative Type (index 29), Max Speculative Predictions (index 30), Min Probability Threshold (index 31), Spec Draft N Ubatch (index 32), and Spec Draft Sampling (index 33).

### Model Grouping & Variant Badges (Dashboard Left Panel)

In the Dashboard (Tab 1) left panel, models are grouped by their base model name. Each model entry displays badges indicating its available paired variants:

- `[B]`: Base model (standalone).
- `[D]`: Speculative draft paired variant.
- `[V]`: Multimodal vision projector paired variant.
- `[DV]`: Combined speculative draft and vision projector variant.
- `[H]`: Hidden model (omitted from `models-preset.ini` and router serving; revealed by pressing `H`).

Use `↑` / `↓` to navigate between base models in the list, `←` / `→` to cycle between available variants for the selected model, and `H` to toggle showing or hiding models flagged as hidden. The right panel dynamically updates to show the selected variant's parameters and configuration.

---

## API Endpoint Overview (Router Mode)

When started in **Router Mode** (through the TUI with `F6`, or directly at launch via `llama-herd --router`), `llama-server` functions as a dynamic gateway. It coordinates the lifecycle of multiple model presets based on client calls:

```
[Client App] ---> (POST /v1/chat/completions { "model": "qwen2-5-7b-instruct-draft" })
                       |
                       v
         [llama-server preset router]
         (Loads model and/or draft if not active, unloads oldest model if models-max exceeded)
                       |
                       v
         [Returns completion stream]
```

### Key Routing Endpoints

- `POST /v1/chat/completions`: Standard OpenAI Chat Completion endpoint. Dynamically loads the model specified in the `model` request payload, unloading other presets if `models-max` is exceeded.
- `GET /v1/models`: Returns a JSON listing of all available presets loaded from the generated `models-preset.ini` file.
- `POST /slots`: Returns diagnostic status information on available server slots and current active allocations.

---

## Advanced Configuration Examples

### 1. Model Configuration File (`Qwen2.5-7B-Instruct.toml`)

This configuration enables speculative decoding with a matching draft model, overrides the context size to `32k`, maps GPU layer settings, and forwards custom sampler options.

```toml
# Qwen2.5-7B-Instruct.toml
# Placed next to Qwen2.5-7B-Instruct.gguf

# Llama-Herd Orchestration Settings
[llama-herd]
total-layers = 28
draft = "Qwen2.5-1.5B-Instruct.gguf"
variants = ["base", "draft"]

# Optional custom preset naming per variant
[llama-herd.custom-name]
base = "qwen-7b"
draft = "qwen-7b-draft"

# llama-server Long Options Override
[llama-server-long]
ctx-size = "32k"
ngl = "auto"
reasoning = "on"
spec-type = "draft-mtp"
spec-draft-n-max = 4
spec-draft-p-min = 0.85
slot-prompt-similarity = 0.5   # Translates to long-arg --slot-prompt-similarity 0.5

# llama-server Short Options Override
[llama-server-short]
sps = 0.6                       # Translates to short-arg -sps 0.6
```

On execution and dynamically during runtime, Llama-Herd parses models and local configurations to output `models-preset.ini` directly inside the configured `models_dir` directory.

### Runtime Preset Invalidation & Background Checking

During TUI operation, Llama-Herd scans the models directory every 1 second:

- **Automatic Regeneration**: If files are added, modified, or removed, the `models-preset.ini` is recreated and presets are hot-reloaded automatically.
- **Settle Check (Active Downloads/Writes)**: To prevent file thrashing, Llama-Herd delays preset regeneration during active file writes (e.g. models downloading or being copied directly into the folder). Regeneration triggers once all file sizes have stabilized.
- **Unsaved Edits Safety**: If the directory changes while you have unsaved parameter overrides in the TUI, Llama-Herd reloads the presets in the background but preserves your active inputs, displaying a `⚠️ NOTICE: Models folder changed` status bar. Reverting or saving changes clears the warning.
- **Invalid Path Warning**: If the models directory becomes inaccessible or deleted, a `⚠️ WARNING: Models directory is invalid` bar is shown.

Below is an example of what is generated:

```ini
version = 1
; Global settings shared across all presets
[*]
flash-attn = auto
jinja = true
cache-type-k = q8_0
cache-type-v = q8_0
kv-unified = true
ctx-checkpoints = 32
checkpoint-min-step = 8192
no-mmap = false

; --- qwen-7b ---
[qwen-7b]
model = /llama/models/Qwen2.5-7B-Instruct.gguf
ctx-size = 32768
n-gpu-layers = auto
temp = 0.8
top-p = 0.95
top-k = 40
reasoning = on
reasoning-format = deepseek
sps = 0.6
slot-prompt-similarity = 0.5

; --- qwen-7b-draft ---
[qwen-7b-draft]
model = /llama/models/Qwen2.5-7B-Instruct.gguf
ctx-size = 32768
n-gpu-layers = auto
temp = 0.8
top-p = 0.95
top-k = 40
reasoning = on
reasoning-format = deepseek
sps = 0.6
slot-prompt-similarity = 0.5
model-draft = /llama/models/Qwen2.5-1.5B-Instruct.gguf
spec-type = draft-mtp
spec-draft-n-max = 4
spec-draft-p-min = 0.85
gpu-layers-draft = auto
```

> [!NOTE]
> **No Default Preset Section**: Earlier versions generated a duplicate `[default]` section pointing to the default model. In modern LlamaHerd, `models-preset.ini` generates clean, distinct preset sections without a redundant `[default]` section.

---

## Performance & Optimization

### GPU Offloading (VRAM)

GPU offloading is controlled via the `ngl` option under `[llama-server-long]`. When omitted or set to `ngl = "auto"`, `"auto"` is passed directly to `llama-server` (allowing features like `--fit on` to size layer offloading automatically), even when `total-layers` is configured under `[llama-herd]`. `total-layers` is used to calculate concrete GPU layer counts when you specify double-minus deltas to leave tail layers off the GPU.

- _Example_: `ngl = "--4"` on a 32-layer model will assign `28` layers to the GPU and offload `4` layers to the system RAM.

### KV Cache Quantization

By default, standard FP16 KV caches utilize substantial memory as context grows. Enforcing `cache-type-k = "q8_0"` and `cache-type-v = "q8_0"` (or `"q4_0"`) inside the global config or the `[llama-server-long]` configuration table optimizes memory consumption:

- **`q8_0`**: 50% memory reduction in KV Cache allocation with minimal perplexity degradation.
- **`q4_0`**: ~75% memory reduction, enabling context lengths of up to `128k` on smaller consumer GPUs.

### Speculative Decoding Throughput

Pairing a smaller draft model with a larger primary model (using `draft` under `[llama-herd]` and `spec-type = "draft-mtp"` under `[llama-server-long]`) increases inference token generation throughput by running predictions on the draft model and validating them in parallel on the primary model. Speculative parameters can be optimized using:

- **`spec-draft-n-max`** (under `[llama-server-long]`): Standard value of `4` to `8`. Higher values check more tokens but can cause performance penalties if acceptance rates are low.
- **`spec-draft-p-min`** (under `[llama-server-long]`): Set to `0.80 - 0.90` to restrict predictions only to highly probable tokens, increasing acceptance rates.

### Multi-GPU Allocation & Hardware Topology Scanner

Llama-Herd probes live backend compute devices via `llama-server --list-devices` (cached for 30 seconds and manually refreshable with `[R]` in Settings `F2`) and falls back to scanning host GPU hardware across NVIDIA CUDA (`nvidia-smi`), AMD ROCm (`rocm-smi` / Linux sysfs), and Windows WDDM:

- **Device Selection (`device` & `mmproj-device`)**: Global `device` defaults to `"auto"` (uses all available GPUs without emitting `--device`), accepts explicit backend IDs (e.g., `"CUDA0"` or `"CUDA0,CUDA1"`), or `"none"` to force CPU-only execution (`--device none`). Both global Settings (`F2`) and per-model/per-variant Dashboard (`F1`) configs support `mmproj-device` (`"auto"` to follow `--device`, explicit backend ID like `"CUDA1"`, or `"none"` for CPU-only `mmproj`).
- **Ratio Calculation**: When 2 or more GPUs are detected and global `device` allows multi-GPU (`"auto"`, `"all"`, or a comma-separated list like `"CUDA0,CUDA1"`), Llama-Herd computes an optimal `--tensor-split` ratio (e.g. `"3,1"` for 24GB + 8GB, `"1,1"` for identical cards, or `"3,2,1"` for 3 GPUs). Selecting a single device (e.g. `"CUDA0"`) or `"none"` suppresses automatic `--tensor-split` injection.
- **Safety Headroom Buffer**: Deducts a dynamic 10–15% (default 12%) safety headroom buffer from each GPU's VRAM to account for OS desktop composition, driver allocations, and CUDA context overhead.
- **Safety Flags**: Injects `--fit-on` (or `-fit on`) and `--fit-target-token 1024` (or `-fitt 1024`) into presets and launch parameters to automatically fit layers into available VRAM safely.

---

## Subprocess Supervisor & Auto-Recovery Engine

Llama-Herd acts as a fault-tolerant process supervisor for `llama-server`:

- **Immutable Configuration Holding**: Launch parameters are captured in `SupervisorConfig` upon launch.
- **Autonomous Crash Recovery**: If `llama-server` terminates unexpectedly (such as a CUDA out-of-memory error or unexpected OS termination) and the user did NOT manually issue a stop/kill request:
  1. The server status transitions to `RECOVERING`.
  2. The supervisor logs an alert: `[SUPERVISOR] Process crash detected. Initiating auto-recovery with original launch parameters...`.
  3. The crashed instance's PID is pruned from `active_pids.txt`.
  4. `llama-server` is respawned using the exact original launch arguments without parameter drift.
  5. Log readers and `/health` REST polling resume automatically.
- **Health State Machine**: Polls `GET /health` every 1 second, maintaining real-time states: `HEALTHY`, `LOADING`, `UNHEALTHY`, and `RECOVERING`.
- **Generation Cancellation (`F4`)**: Sends a REST cancellation signal to `POST /v1/chat/completions/control` to immediately halt running generations without terminating or restarting the server.

---

## Keyboard Shortcuts Reference

| Shortcut | Context | Action |
| :--- | :--- | :--- |
| `F1` | Global | Switch to Tab 1 (Dashboard: Preset Details & Parameters) |
| `F2` | Global | Switch to Tab 2 (Global Settings) |
| `F3` | Global | Switch to Tab 3 (Logs Viewer) |
| `F4` | Global | Cancel active generation via REST control signal |
| `F5` | Global | Start selected preset model (guarded: cannot start hidden models) |
| `F6` | Global | Start Router Mode server (hidden models are excluded from router presets) |
| `F7` | Global | Restart currently running server |
| `F8` | Global | Stop / terminate running server |
| `R` | Settings (`F2`) | Rescan compute devices via `llama-server --list-devices` |
| `/` | Dashboard (Left panel) / Settings (`F2`) | Filter models or global settings live (`Enter` keeps filter, `Esc` clears) |
| `A` / `Space` | Logs Tab | Toggle log autoscroll (scrolls to bottom when enabled) |
| `P` | Logs Tab | Pause / resume real-time log ingestion |
| `W` | Logs Tab | Toggle line wrapping |
| `C` | Logs Tab | Copy full raw log buffer to system clipboard |
| `Y` | Logs Tab | Copy masked launch command to system clipboard |
| `R` | Logs Tab | Restart active server process |
| `S` | Logs Tab | Stop active server process and return to Dashboard |
| `Up` / `Down` | Dashboard / All Screens | Navigate between base models (Left panel), list items, fields, or scroll logs (mouse wheel supported) |
| `Left` / `Right` | Dashboard (Left panel) | Cycle between available variants for selected model (`[B]`, `[D]`, `[V]`, `[DV]`) |
| `H` | Dashboard (Left panel) | Toggle showing/hiding hidden models in the base models list (`[H]` badge) |
| `Tab` | Dashboard | Toggle focus between Models (Left) and Preset Details & Parameters (Right) |
| `PageUp` / `PageDown` | Dashboard / Settings / Logs / Modals | Fast scroll lists, option selectors, file picker, diff preview, or logs up / down |
| `Home` / `End` | Dashboard / Settings / Logs / Inputs | Jump to top / bottom of lists and logs, or start / end of text input |
| `Left` / `Right` / `Del` / `Ctrl+W` / `Ctrl+U` | Text Input Modals | Move cursor, delete at cursor, delete previous word, or clear input |
| `Esc` | Dashboard / Settings / Logs / Modals | Return to Models list (Right panel), clear filter, close modal dialog, or dismiss warning bar |
| `Enter` | Dashboard / Modals / Inputs | Focus parameters (Left panel) / edit selected parameter (Right panel) / confirm selection |
| `Space` | Dashboard (Right panel) / Settings (`F2`) | Toggle boolean parameter (`Hidden`) or global toggles (`Transparent Background`, `fit`, `Web UI`, `Prompt Caching`) |
| `Ctrl+C` | Global | Clean shutdown and exit Llama-Herd |
