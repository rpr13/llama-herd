/// Model variants and grouped model representations.
pub mod models;
/// Preset loading, saving, and configuration persistence.
pub mod preset_io;

pub use models::{GroupedModel, ModelVariant, ModelVariantItem};
pub use preset_io::ConfigChangeEntry;

/// Selector option label that triggers re-probing available compute devices.
pub const RESCAN_DEVICES_LABEL: &str = "(Rescan Devices...)";
/// Selector option label that switches to free-form manual text entry.
pub const CUSTOM_MANUAL_LABEL: &str = "(Custom / Manual...)";

use crate::tui::logs::ActiveServer;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The different screen views and input modal dialog states.
#[derive(PartialEq, Eq, Debug, Clone, Copy)]
pub enum AppScreen {
    /// Main dashboard view.
    Dashboard,
    /// Settings management view.
    Settings,
    /// Active server logs streaming view.
    Logs,
    /// Editing context size input mode.
    EditingCtx,
    /// Editing GPU layers (ngl) input mode.
    EditingNgl,
    /// Editing draft model GPU layers input mode.
    EditingDraftNgl,
    /// File picker for selecting the llama-server executable path.
    PickingServerPath,
    /// File picker for selecting the GGUF models directory.
    PickingModelsDir,
    /// Text editing modal for global configurations.
    EditingGlobalSetting,
    /// Selection option list modal for global configurations.
    SelectingGlobalSettingOption,
    /// Dropdown list for selecting a vision projector.
    SelectingMMProj,
    /// Dropdown list for selecting per-model `mmproj-device` override.
    SelectingMmprojDevice,
    /// Editing per-model `mmproj-device` override input mode.
    EditingMmprojDevice,
    /// Dropdown list for selecting a speculative draft model.
    SelectingDraftModel,
    /// Editing temperature parameter input mode.
    EditingTemp,
    /// Editing top-p parameter input mode.
    EditingTopP,
    /// Editing top-k parameter input mode.
    EditingTopK,
    /// Editing total model layers parameter input mode.
    EditingTotalLayers,
    /// Editing model variants parameter input mode.
    EditingVariants,
    /// Editing TOML configuration filename input mode.
    EditingConfigFileName,
    /// Editing custom preset display name input mode.
    EditingCustomName,
    /// Confirmation dialog before saving configuration changes.
    ConfirmSaveConfig,
    /// Warning dialog before discarding unsaved configuration changes.
    WarnDiscardChanges,
    /// Editing min-p parameter input mode.
    EditingMinP,
    /// Editing repeat penalty parameter input mode.
    EditingRepeatPenalty,
    /// Editing repeat last N parameter input mode.
    EditingRepeatLastN,
    /// Selecting reasoning format dropdown mode.
    SelectingReasoningFormat,
    /// Selecting reasoning setting dropdown mode.
    SelectingReasoning,
    /// Editing reasoning budget parameter input mode.
    EditingReasoningBudget,
    /// Selecting speculative type dropdown mode.
    SelectingSpecType,
    /// Editing DRY sampling multiplier.
    EditingDryMultiplier,
    /// Editing DRY sampling base.
    EditingDryBase,
    /// Editing DRY sampling allowed length.
    EditingDryAllowedLength,
    /// Editing DRY sampling penalty last N.
    EditingDryPenaltyLastN,
    /// Editing DRY sampling sequence breaker.
    EditingDrySequenceBreaker,
    /// Editing speculative draft max tokens (spec-draft-n-max).
    EditingSpecDraftNMax,
    /// Editing speculative draft min probability (spec-draft-p-min).
    EditingSpecDraftPMin,
    /// File picker for selecting a global setting file path (api-key-file, ssl-key-file, ssl-cert-file).
    PickingGlobalSettingFile,
    /// Selecting model variants filter from dropdown mode.
    SelectingVariants,
    /// Selecting context size from dropdown mode.
    SelectingCtx,
    /// Editing N-CPU-MoE layers parameter input mode.
    EditingNCpuMoe,
    /// Editing `MoE` Cache MiB parameter input mode.
    EditingMoeCacheMib,
    /// Editing speculative draft ubatch size (spec-draft-n-ubatch).
    EditingSpecDraftNUbatch,
    /// Selecting speculative draft sampling algorithm (spec-draft-sampling).
    SelectingSpecDraftSampling,
    /// Selecting reasoning effort level dropdown mode.
    SelectingReasoningEffort,
    /// Selecting reasoning preserve mode dropdown mode.
    SelectingReasoningPreserve,
}

impl AppScreen {
    /// Returns `true` if the screen is a top-level tab view (`Dashboard`, `Settings`, or `Logs`).
    #[must_use]
    pub const fn is_top_level_tab(self) -> bool {
        matches!(self, Self::Dashboard | Self::Settings | Self::Logs)
    }

    /// Returns `true` if the screen is a text/numeric editing modal popup.
    #[must_use]
    pub const fn is_editing(self) -> bool {
        matches!(
            self,
            Self::EditingCtx
                | Self::EditingNgl
                | Self::EditingDraftNgl
                | Self::EditingMmprojDevice
                | Self::EditingNCpuMoe
                | Self::EditingMoeCacheMib
                | Self::EditingTemp
                | Self::EditingTopP
                | Self::EditingTopK
                | Self::EditingTotalLayers
                | Self::EditingVariants
                | Self::EditingConfigFileName
                | Self::EditingCustomName
                | Self::EditingGlobalSetting
                | Self::EditingMinP
                | Self::EditingRepeatPenalty
                | Self::EditingRepeatLastN
                | Self::EditingReasoningBudget
                | Self::EditingDryMultiplier
                | Self::EditingDryBase
                | Self::EditingDryAllowedLength
                | Self::EditingDryPenaltyLastN
                | Self::EditingDrySequenceBreaker
                | Self::EditingSpecDraftNMax
                | Self::EditingSpecDraftPMin
                | Self::EditingSpecDraftNUbatch
        )
    }

    /// Returns `true` if the screen is an option list selection modal popup.
    #[must_use]
    pub const fn is_selecting(self) -> bool {
        matches!(
            self,
            Self::SelectingGlobalSettingOption
                | Self::SelectingMMProj
                | Self::SelectingMmprojDevice
                | Self::SelectingDraftModel
                | Self::SelectingReasoning
                | Self::SelectingReasoningFormat
                | Self::SelectingReasoningEffort
                | Self::SelectingReasoningPreserve
                | Self::SelectingSpecType
                | Self::SelectingSpecDraftSampling
                | Self::SelectingVariants
                | Self::SelectingCtx
        )
    }

    /// Returns `true` if the screen is a file or directory picker modal.
    #[must_use]
    pub const fn is_picker(self) -> bool {
        matches!(
            self,
            Self::PickingServerPath | Self::PickingModelsDir | Self::PickingGlobalSettingFile
        )
    }
}

/// The focus panels on the TUI dashboard tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DashboardFocus {
    /// Left preset list panel focus.
    Left,
    /// Right parameter overrides panel focus.
    Right,
}

/// Tracks whether the running router server matches the latest models-preset.ini.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RouterSyncState {
    /// Router is synchronized with generated presets or router is not running.
    #[default]
    Synced,
    /// Presets file was regenerated while router is running; reload recommended.
    NeedsRestart,
}

/// Deferred destructive action waiting for confirmation in [`AppScreen::WarnDiscardChanges`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingDiscardAction {
    /// Switch to a preset by index in `AppState::presets`.
    SwitchPreset(usize),
    /// Switch to a grouped model by index (used for hidden models without a preset index).
    SwitchModel(usize),
    /// Toggle hidden model visibility in the dashboard left panel.
    ToggleShowHidden,
    /// Open the models directory picker from settings.
    OpenModelsDirPicker,
    /// Quit the TUI application.
    QuitApp,
}

/// Typed representation of editable parameters on the Dashboard (Tab 1).
#[repr(usize)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DashboardParam {
    /// Index 0: Custom name / display name override for the model preset.
    CustomName = 0,
    /// Index 1: Target configuration TOML filename.
    TargetConfigFile = 1,
    /// Index 2: Total layers of the model architecture.
    TotalLayers = 2,
    /// Index 3: Model preset variants filter (`base`, `draft`, `vision`, `draft-vision`, `all`).
    Variants = 3,
    /// Index 4: Hidden model toggle flag (`hidden = true`).
    Hidden = 4,
    /// Index 5: Context size in tokens with multiplier support (`k`/`K`).
    CtxSize = 5,
    /// Index 6: GPU offload layers (`ngl`).
    Ngl = 6,
    /// Index 7: Multimodal vision projector model (`mmproj`).
    Mmproj = 7,
    /// Index 8: Multimodal vision projector compute device override (`mmproj-device`).
    MmprojDevice = 8,
    /// Index 9: CPU offload layers for `MoE` architectures (`n-cpu-moe`).
    NCpuMoe = 9,
    /// Index 10: `MoE` expert cache size in MiB (`moe-cache-mib`).
    MoeCacheMib = 10,
    /// Index 11: Sampling temperature.
    Temp = 11,
    /// Index 12: Top-P nucleus sampling probability.
    TopP = 12,
    /// Index 13: Top-K sampling token candidate count.
    TopK = 13,
    /// Index 14: Min-P sampling probability threshold.
    MinP = 14,
    /// Index 15: Repetition penalty multiplier.
    RepeatPenalty = 15,
    /// Index 16: Repetition penalty token window size (`repeat-last-n`).
    RepeatLastN = 16,
    /// Index 17: DRY sampling multiplier.
    DryMultiplier = 17,
    /// Index 18: DRY sampling base.
    DryBase = 18,
    /// Index 19: DRY sampling allowed length.
    DryAllowedLength = 19,
    /// Index 20: DRY sampling penalty last N.
    DryPenaltyLastN = 20,
    /// Index 21: DRY sampling sequence breaker regex/string.
    DrySequenceBreaker = 21,
    /// Index 22: Reasoning output format parser.
    ReasoningFormat = 22,
    /// Index 23: Reasoning generation mode (auto, on, off).
    Reasoning = 23,
    /// Index 24: Reasoning token budget.
    ReasoningBudget = 24,
    /// Index 25: Reasoning effort level.
    ReasoningEffort = 25,
    /// Index 26: Reasoning preserve mode.
    ReasoningPreserve = 26,
    /// Index 27: Speculative draft model filename.
    DraftModel = 27,
    /// Index 28: Speculative draft model GPU offload layers (`draft-ngl`).
    DraftNgl = 28,
    /// Index 29: Speculative decoding type (`draft-mtp`, `draft-dspark`, `draft-dflash`, `draft-eagle3`).
    SpecType = 29,
    /// Index 30: Maximum speculative draft predictions (`spec-draft-n-max`).
    SpecDraftNMax = 30,
    /// Index 31: Minimum speculative draft probability threshold (`spec-draft-p-min`).
    SpecDraftPMin = 31,
    /// Index 32: Micro-batch size for speculative draft model (`spec-draft-n-ubatch`).
    SpecDraftNUbatch = 32,
    /// Index 33: Speculative draft sampling algorithm (`spec-draft-sampling`).
    SpecDraftSampling = 33,
}

impl DashboardParam {
    /// Total count of editable parameters on the Dashboard.
    pub const COUNT: usize = 34;

    /// Converts a numeric index (0..=33) into a [`DashboardParam`].
    #[must_use]
    pub const fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Self::CustomName),
            1 => Some(Self::TargetConfigFile),
            2 => Some(Self::TotalLayers),
            3 => Some(Self::Variants),
            4 => Some(Self::Hidden),
            5 => Some(Self::CtxSize),
            6 => Some(Self::Ngl),
            7 => Some(Self::Mmproj),
            8 => Some(Self::MmprojDevice),
            9 => Some(Self::NCpuMoe),
            10 => Some(Self::MoeCacheMib),
            11 => Some(Self::Temp),
            12 => Some(Self::TopP),
            13 => Some(Self::TopK),
            14 => Some(Self::MinP),
            15 => Some(Self::RepeatPenalty),
            16 => Some(Self::RepeatLastN),
            17 => Some(Self::DryMultiplier),
            18 => Some(Self::DryBase),
            19 => Some(Self::DryAllowedLength),
            20 => Some(Self::DryPenaltyLastN),
            21 => Some(Self::DrySequenceBreaker),
            22 => Some(Self::ReasoningFormat),
            23 => Some(Self::Reasoning),
            24 => Some(Self::ReasoningBudget),
            25 => Some(Self::ReasoningEffort),
            26 => Some(Self::ReasoningPreserve),
            27 => Some(Self::DraftModel),
            28 => Some(Self::DraftNgl),
            29 => Some(Self::SpecType),
            30 => Some(Self::SpecDraftNMax),
            31 => Some(Self::SpecDraftPMin),
            32 => Some(Self::SpecDraftNUbatch),
            33 => Some(Self::SpecDraftSampling),
            _ => None,
        }
    }

    /// Converts this [`DashboardParam`] into its numeric index (0..=33).
    #[must_use]
    pub const fn to_index(self) -> usize {
        self as usize
    }

    /// Returns the next parameter index, wrapping around at [`DashboardParam::COUNT`].
    #[must_use]
    pub const fn next_index(current: usize) -> usize {
        (current + 1) % Self::COUNT
    }

    /// Returns the previous parameter index, wrapping around at 0.
    #[must_use]
    pub const fn prev_index(current: usize) -> usize {
        if current == 0 {
            Self::COUNT - 1
        } else {
            current - 1
        }
    }

    /// Maps the dashboard parameter to its corresponding table row index in the UI layout.
    #[must_use]
    pub const fn to_table_row_index(self) -> usize {
        match self {
            Self::CustomName => 2,
            Self::TargetConfigFile => 4,
            Self::TotalLayers => 5,
            Self::Variants => 6,
            Self::Hidden => 7,
            Self::CtxSize => 9,
            Self::Ngl => 10,
            Self::Mmproj => 11,
            Self::MmprojDevice => 12,
            Self::NCpuMoe => 13,
            Self::MoeCacheMib => 14,
            Self::Temp => 16,
            Self::TopP => 17,
            Self::TopK => 18,
            Self::MinP => 19,
            Self::RepeatPenalty => 20,
            Self::RepeatLastN => 21,
            Self::DryMultiplier => 22,
            Self::DryBase => 23,
            Self::DryAllowedLength => 24,
            Self::DryPenaltyLastN => 25,
            Self::DrySequenceBreaker => 26,
            Self::ReasoningFormat => 28,
            Self::Reasoning => 29,
            Self::ReasoningBudget => 30,
            Self::ReasoningEffort => 31,
            Self::ReasoningPreserve => 32,
            Self::DraftModel => 35,
            Self::DraftNgl => 36,
            Self::SpecType => 38,
            Self::SpecDraftNMax => 39,
            Self::SpecDraftPMin => 40,
            Self::SpecDraftNUbatch => 41,
            Self::SpecDraftSampling => 42,
        }
    }
}

/// Representation of the state/contents of the GGUF models directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelsDirState {
    /// List of paths, modification times, and file sizes.
    pub files: Vec<(PathBuf, std::time::SystemTime, u64)>,
}

/// Helper function to retrieve the current file state of the GGUF models directory.
#[must_use]
pub fn get_models_dir_state(models_dir: &Path) -> Option<ModelsDirState> {
    let entries = std::fs::read_dir(models_dir).ok()?;
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
            let ext_lower = ext.to_lowercase();
            if (ext_lower == "gguf" || ext_lower == "toml")
                && let Ok(meta) = entry.metadata()
            {
                let mtime = meta.modified().unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                let size = meta.len();
                files.push((path, mtime, size));
            }
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Some(ModelsDirState { files })
}

/// Result of polling a models directory for changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModelsDirPollResult {
    /// Directory is invalid or inaccessible.
    Invalid,
    /// Directory content has not changed since last stable state.
    Unchanged,
    /// Directory files are currently being written / changing (settling).
    Settling,
    /// Directory files have settled into a new stable state.
    Changed(ModelsDirState),
}

/// Watcher tracking directory file states and stability across polling ticks.
#[derive(Debug, Clone, Default)]
pub struct ModelsDirWatcher {
    /// Last recorded file state of the GGUF models directory.
    pub last_state: Option<ModelsDirState>,
    /// Last stable recorded file state of the GGUF models directory.
    pub last_stable_state: Option<ModelsDirState>,
}

impl ModelsDirWatcher {
    /// Creates a new empty `ModelsDirWatcher`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            last_state: None,
            last_stable_state: None,
        }
    }

    /// Creates a `ModelsDirWatcher` initialized with an existing initial state.
    #[must_use]
    pub fn with_initial_state(initial: Option<ModelsDirState>) -> Self {
        Self {
            last_state: initial.clone(),
            last_stable_state: initial,
        }
    }

    /// Polls the given models directory and returns the detected status.
    pub fn poll(&mut self, dir: &Path) -> ModelsDirPollResult {
        let Some(new_state) = get_models_dir_state(dir) else {
            return ModelsDirPollResult::Invalid;
        };

        let result = if let Some(ref prev_state) = self.last_state {
            let mut is_stable = true;
            for (path, mtime, size) in &new_state.files {
                if let Some((_, prev_mtime, prev_size)) =
                    prev_state.files.iter().find(|(p, _, _)| p == path)
                {
                    if prev_size != size || prev_mtime != mtime {
                        is_stable = false;
                        break;
                    }
                } else {
                    is_stable = false;
                    break;
                }
            }

            if is_stable {
                if let Some(ref stable_state) = self.last_stable_state {
                    if stable_state == &new_state {
                        ModelsDirPollResult::Unchanged
                    } else {
                        self.last_stable_state = Some(new_state.clone());
                        ModelsDirPollResult::Changed(new_state.clone())
                    }
                } else {
                    self.last_stable_state = Some(new_state.clone());
                    ModelsDirPollResult::Unchanged
                }
            } else {
                ModelsDirPollResult::Settling
            }
        } else {
            self.last_stable_state = Some(new_state.clone());
            ModelsDirPollResult::Unchanged
        };

        self.last_state = Some(new_state);
        result
    }
}

/// Main application state for the Ratatui dashboard.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)]
pub struct AppState {
    /// Current panel focus on the dashboard.
    pub dashboard_focus: DashboardFocus,
    /// Selected index in the parameter overrides list.
    pub dashboard_param_index: usize,
    /// Discovered list of model presets.
    pub presets: Vec<(String, PathBuf)>,
    /// Configured GGUF models directory path.
    pub models_dir: PathBuf,
    /// Path to the preset INI file.
    pub preset_path: PathBuf,
    /// Merged global configuration.
    pub global_config: HashMap<String, serde_json::Value>,
    /// Path to the llama-server executable.
    pub server_exe: PathBuf,
    /// Cached version string of the server executable.
    pub server_version: String,
    /// Cached compute devices reported by `llama-server --list-devices` or topology fallback.
    pub detected_devices: Vec<crate::topology::ServerDevice>,
    /// Tracks whether `detected_devices` requires a cache-invalidated refresh before reuse.
    pub detected_devices_dirty: bool,

    /// Active view/screen mode.
    pub screen: AppScreen,
    /// Currently selected tab index.
    pub active_tab: usize,
    /// Currently selected preset index.
    pub preset_index: usize,
    /// List of models grouped by base GGUF file with available variants.
    pub grouped_models: Vec<GroupedModel>,
    /// Flag indicating whether hidden models should be displayed in the models list.
    pub show_hidden: bool,
    /// Index of the currently selected grouped model in `grouped_models`.
    pub selected_model_index: usize,
    /// Stateful list selection and scroll state for the dashboard models panel.
    pub models_list_state: ratatui::widgets::ListState,
    /// Stateful table selection and scroll state for the dashboard parameters panel.
    pub dashboard_params_table_state: ratatui::widgets::TableState,
    /// Stateful table selection and scroll state for the global settings table.
    pub settings_table_state: ratatui::widgets::TableState,
    /// Cached `mmproj` GGUF paths discovered in `models_dir`.
    pub cached_mmproj_files: Vec<PathBuf>,
    /// Cached draft GGUF paths discovered in `models_dir`.
    pub cached_draft_files: Vec<PathBuf>,
    /// Flag indicating whether the `models_dir` asset cache requires a rescan.
    pub asset_cache_dirty: bool,
    /// Override hidden model configuration state.
    pub hidden: bool,
    /// Currently selected global settings index.
    pub settings_index: usize,
    /// Active file picker instance.
    pub picker: Option<crate::tui::picker::FilePicker>,
    /// Optional character cursor index within `input_buffer` (`None` means end of buffer).
    pub input_cursor: Option<usize>,
    /// Filter query for the dashboard models list.
    pub model_filter: String,
    /// Whether the dashboard models list filter input bar is active.
    pub model_filter_active: bool,
    /// Filter query for the global settings list.
    pub settings_filter: String,
    /// Whether the global settings filter input bar is active.
    pub settings_filter_active: bool,

    /// Override context size in tokens.
    pub ctx: usize,
    /// Override GPU offload layers.
    pub ngl: String,
    /// Total layers in the model (read from configuration).
    pub total_layers: Option<usize>,
    /// Configured model variants filter.
    pub variants: String,

    /// List of discovered vision projectors.
    pub mmproj_list: Vec<Option<PathBuf>>,
    /// Selected mmproj index.
    pub mmproj_index: usize,
    /// Backup of the selected mmproj index (for Esc/cancel actions).
    pub mmproj_index_backup: usize,
    /// Override multimodal vision projector compute device (`mmproj-device`).
    pub mmproj_device: String,
    /// Backup of `mmproj_device` (for Esc/cancel actions).
    pub mmproj_device_backup: String,
    /// List of discovered draft models.
    pub draft_list: Vec<Option<PathBuf>>,
    /// Selected draft model index.
    pub draft_index: usize,
    /// Backup of the selected draft model index (for Esc/cancel actions).
    pub draft_index_backup: usize,
    /// Override draft model GPU offload layers.
    pub draft_ngl: String,

    /// Temporary keyboard input text buffer.
    pub input_buffer: String,

    /// Active llama-server subprocess manager wrapper.
    pub active_server: Option<ActiveServer>,
    /// Flag indicating whether log streaming is paused.
    pub logs_paused: bool,
    /// Flag indicating whether logs should wrap to the next line.
    pub logs_wrap: bool,
    /// Ring buffer storing recent logs when streaming is paused.
    pub paused_logs_buffer: std::collections::VecDeque<crate::tui::logs::LogLine>,
    /// Vertical scroll offset in the logs panel.
    pub log_scroll_offset: usize,
    /// Horizontal scroll offset in the logs panel.
    pub log_scroll_x: usize,
    /// Flag indicating whether log panel autoscrolls to the bottom.
    pub auto_scroll: bool,
    /// Arguments used to launch the current active subprocess.
    pub last_launch_args: Vec<String>,
    /// Flag indicating whether the server is launched in Router Mode.
    pub is_router_mode: bool,
    /// Synchronization status of the active router with generated presets.
    pub router_sync_state: RouterSyncState,
    /// Styling theme.
    pub theme: crate::tui::theme::Theme,
    /// Active theme preset.
    pub theme_preset: crate::tui::theme::ThemePreset,
    /// Whether terminal background transparency is enabled.
    pub theme_transparent: bool,
    /// Path to user theme.toml.
    pub theme_path: PathBuf,
    /// Last modified time of theme.toml for live hot-reloading.
    pub theme_mtime: Option<std::time::SystemTime>,
    /// Selected option index in a dropdown menu.
    pub option_selector_index: usize,
    /// List of options in a dropdown menu.
    pub option_selector_list: Vec<String>,
    /// Parallel canonical values corresponding to `option_selector_list` entries when display labels differ.
    pub option_selector_values: Vec<String>,
    /// Path to the configuration TOML file of the selected model.
    pub config_path: PathBuf,
    /// List of similar configuration files suggested.
    pub similar_config_files: Vec<String>,
    /// Selected index in similar configuration files suggestions.
    pub similar_config_index: Option<usize>,

    /// Override temperature.
    pub temp: String,
    /// Override top-p.
    pub top_p: String,
    /// Override top-k.
    pub top_k: String,
    /// Configuration filename target.
    pub config_file_name: String,
    /// Map of variant keys to custom display names.
    pub custom_names: HashMap<String, String>,
    /// Raw context size input string.
    pub ctx_str: String,
    /// Flag indicating whether to create a backup file when saving.
    pub backup_config: bool,
    /// Pending destructive action awaiting discard confirmation.
    pub pending_discard_action: Option<PendingDiscardAction>,

    /// Override min-p.
    pub min_p: String,
    /// Override repeat penalty.
    pub repeat_penalty: String,
    /// Override repeat last N tokens.
    pub repeat_last_n: String,
    /// DRY sampling multiplier.
    pub dry_multiplier: String,
    /// DRY sampling base.
    pub dry_base: String,
    /// DRY sampling allowed length.
    pub dry_allowed_length: String,
    /// DRY sampling penalty last N.
    pub dry_penalty_last_n: String,
    /// DRY sampling sequence breaker.
    pub dry_sequence_breaker: String,
    /// Override reasoning setting.
    pub reasoning: String,
    /// Override reasoning format.
    pub reasoning_format: String,
    /// Override reasoning budget.
    pub reasoning_budget: String,
    /// Override reasoning effort level (reasoning-effort).
    pub reasoning_effort: String,
    /// Override reasoning preserve history flag (reasoning-preserve).
    pub reasoning_preserve: String,
    /// Override speculative type (spec-type).
    pub spec_type: String,
    /// Override speculative draft max tokens (spec-draft-n-max).
    pub spec_draft_n_max: String,
    /// Override speculative draft min probability (spec-draft-p-min).
    pub spec_draft_p_min: String,
    /// Override N-CPU-MoE layers (n-cpu-moe).
    pub n_cpu_moe: String,
    /// Override `MoE` Cache size in MiB (moe-cache-mib).
    pub moe_cache_mib: String,
    /// Override speculative draft ubatch size (spec-draft-n-ubatch).
    pub spec_draft_n_ubatch: String,
    /// Override speculative draft sampling algorithm (spec-draft-sampling).
    pub spec_draft_sampling: String,

    /// List of reasoning settings options.
    pub reasoning_list: Vec<String>,
    /// Selected reasoning index.
    pub reasoning_index: usize,
    /// Backup of the selected reasoning index.
    pub reasoning_index_backup: usize,

    /// List of reasoning formats options.
    pub reasoning_format_list: Vec<String>,
    /// Selected reasoning format index.
    pub reasoning_format_index: usize,
    /// Backup of the selected reasoning format index.
    pub reasoning_format_index_backup: usize,

    /// List of reasoning effort options.
    pub reasoning_effort_list: Vec<String>,
    /// Selected reasoning effort index.
    pub reasoning_effort_index: usize,
    /// Backup of the selected reasoning effort index.
    pub reasoning_effort_index_backup: usize,

    /// List of reasoning preserve options.
    pub reasoning_preserve_list: Vec<String>,
    /// Selected reasoning preserve index.
    pub reasoning_preserve_index: usize,
    /// Backup of the selected reasoning preserve index.
    pub reasoning_preserve_index_backup: usize,

    /// List of speculative type options.
    pub spec_type_list: Vec<String>,
    /// Selected speculative type index.
    pub spec_type_index: usize,
    /// Backup of the selected speculative type index.
    pub spec_type_backup: usize,

    /// List of speculative draft sampling options.
    pub spec_draft_sampling_list: Vec<String>,
    /// Selected speculative draft sampling index.
    pub spec_draft_sampling_index: usize,
    /// Backup of the selected speculative draft sampling index.
    pub spec_draft_sampling_backup: usize,

    /// Original context size input string (to check for edits).
    pub original_ctx_str: String,
    /// Original context size (to check for edits).
    pub original_ctx: usize,
    /// Original GPU layers (to check for edits).
    pub original_ngl: String,
    /// Original mmproj index (to check for edits).
    pub original_mmproj_index: usize,
    /// Original `mmproj-device` override (to check for edits).
    pub original_mmproj_device: String,
    /// Original draft model index (to check for edits).
    pub original_draft_index: usize,
    /// Original draft GPU layers (to check for edits).
    pub original_draft_ngl: String,
    /// Original temperature (to check for edits).
    pub original_temp: String,
    /// Original top-p (to check for edits).
    pub original_top_p: String,
    /// Original top-k (to check for edits).
    pub original_top_k: String,
    /// Original total layers (to check for edits).
    pub original_total_layers: Option<usize>,
    /// Original variants filter (to check for edits).
    pub original_variants: String,
    /// Original configuration filename target (to check for edits).
    pub original_config_file_name: String,
    /// Original map of variant keys to custom display names (to check for edits).
    pub original_custom_names: HashMap<String, String>,

    /// Original min-p (to check for edits).
    pub original_min_p: String,
    /// Original repeat penalty (to check for edits).
    pub original_repeat_penalty: String,
    /// Original repeat last N tokens (to check for edits).
    pub original_repeat_last_n: String,
    /// Original DRY sampling multiplier.
    pub original_dry_multiplier: String,
    /// Original DRY sampling base.
    pub original_dry_base: String,
    /// Original DRY sampling allowed length.
    pub original_dry_allowed_length: String,
    /// Original DRY sampling penalty last N.
    pub original_dry_penalty_last_n: String,
    /// Original DRY sampling sequence breaker.
    pub original_dry_sequence_breaker: String,
    /// Original reasoning setting (to check for edits).
    pub original_reasoning: String,
    /// Original reasoning format (to check for edits).
    pub original_reasoning_format: String,
    /// Original reasoning budget (to check for edits).
    pub original_reasoning_budget: String,
    /// Original reasoning effort level (to check for edits).
    pub original_reasoning_effort: String,
    /// Original reasoning preserve flag (to check for edits).
    pub original_reasoning_preserve: String,
    /// Original reasoning index (to check for edits).
    pub original_reasoning_index: usize,
    /// Original reasoning format index (to check for edits).
    pub original_reasoning_format_index: usize,
    /// Original reasoning effort index (to check for edits).
    pub original_reasoning_effort_index: usize,
    /// Original reasoning preserve index (to check for edits).
    pub original_reasoning_preserve_index: usize,
    /// Original speculative type setting (to check for edits).
    pub original_spec_type: String,
    /// Original speculative type index (to check for edits).
    pub original_spec_type_index: usize,
    /// Original speculative draft max tokens (to check for edits).
    pub original_spec_draft_n_max: String,
    /// Original speculative draft min probability (to check for edits).
    pub original_spec_draft_p_min: String,
    /// Original N-CPU-MoE layers (to check for edits).
    pub original_n_cpu_moe: String,
    /// Original `MoE` Cache size in MiB (to check for edits).
    pub original_moe_cache_mib: String,
    /// Original speculative draft ubatch size (to check for edits).
    pub original_spec_draft_n_ubatch: String,
    /// Original speculative draft sampling algorithm (to check for edits).
    pub original_spec_draft_sampling: String,
    /// Original speculative draft sampling index (to check for edits).
    pub original_spec_draft_sampling_index: usize,
    /// Original hidden model configuration state (to check for edits).
    pub original_hidden: bool,

    /// Number of clock ticks (useful for flash animations).
    pub tick_count: u64,
    /// Last recorded file state of the GGUF models directory.
    pub last_models_dir_state: Option<ModelsDirState>,
    /// Last stable recorded file state of the GGUF models directory.
    pub last_stable_models_dir_state: Option<ModelsDirState>,
    /// Flag indicating if background models directory scan has pending changes.
    pub models_dir_changed_dirty: bool,
    /// Flag indicating if GGUF models directory is inaccessible or deleted.
    pub models_dir_invalid: bool,
    /// Thread-safe shared models directory path for the background scanner.
    pub shared_models_dir: std::sync::Arc<std::sync::Mutex<PathBuf>>,
    /// Current inline input validation error.
    pub validation_error: Option<String>,
    /// Optional startup or router auto-start error displayed in the global warning bar.
    pub startup_error: Option<String>,
    /// Scroll offset for long diff lists in [`AppScreen::ConfirmSaveConfig`].
    pub confirm_save_scroll: usize,
    /// Total layers of the currently loaded draft model.
    pub draft_total_layers: Option<usize>,
}

impl AppState {
    /// Creates a new `AppState` instance with the provided presets, paths, configurations, and theme.
    #[must_use]
    pub fn new(
        presets: Vec<(String, PathBuf)>,
        models_dir: PathBuf,
        preset_path: PathBuf,
        global_config: HashMap<String, serde_json::Value>,
        server_exe: PathBuf,
        theme: crate::tui::theme::Theme,
    ) -> Self {
        let server_version = crate::launcher::get_server_version(&server_exe);
        let detected_devices = crate::topology::scan_server_devices(&server_exe);
        let last_models_dir_state = get_models_dir_state(&models_dir);
        let models_dir_invalid = std::fs::read_dir(&models_dir).is_err();
        let shared_models_dir = std::sync::Arc::new(std::sync::Mutex::new(models_dir.clone()));

        let theme_path = crate::config::get_llama_herd_dir().join("theme.toml");
        let theme_str = crate::config::get_global_config_string(&global_config, "theme", "default");
        let theme_preset = crate::tui::theme::ThemePreset::from_id(&theme_str);
        let theme_transparent = global_config
            .get("llama-herd")
            .and_then(|lh| lh.get("theme-transparent"))
            .or_else(|| global_config.get("theme-transparent"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(theme_preset == crate::tui::theme::ThemePreset::Default);
        let theme_mtime = theme_path.metadata().and_then(|m| m.modified()).ok();
        let resolved_theme = if theme == crate::tui::theme::Theme::default() {
            theme_preset.build_theme(Some(&theme_path), theme_transparent)
        } else {
            theme
        };

        let mut state = Self {
            dashboard_focus: DashboardFocus::Left,
            dashboard_param_index: 0,
            presets,
            models_dir,
            preset_path,
            global_config,
            server_exe,
            server_version,
            detected_devices,
            detected_devices_dirty: false,
            screen: AppScreen::Dashboard,
            active_tab: 0,
            preset_index: 0,
            grouped_models: Vec::new(),
            show_hidden: false,
            selected_model_index: 0,
            models_list_state: ratatui::widgets::ListState::default(),
            dashboard_params_table_state: ratatui::widgets::TableState::default(),
            settings_table_state: ratatui::widgets::TableState::default(),
            cached_mmproj_files: Vec::new(),
            cached_draft_files: Vec::new(),
            asset_cache_dirty: true,
            hidden: false,
            settings_index: 0,
            picker: None,
            input_cursor: None,
            model_filter: String::new(),
            model_filter_active: false,
            settings_filter: String::new(),
            settings_filter_active: false,
            ctx: 131_072,
            ngl: "auto".to_owned(),
            total_layers: None,
            variants: "all".to_owned(),
            mmproj_list: vec![None],
            mmproj_index: 0,
            mmproj_index_backup: 0,
            mmproj_device: String::new(),
            mmproj_device_backup: String::new(),
            draft_list: vec![None],
            draft_index: 0,
            draft_index_backup: 0,
            draft_ngl: String::new(),
            input_buffer: String::new(),
            active_server: None,
            logs_paused: false,
            logs_wrap: false,
            paused_logs_buffer: std::collections::VecDeque::new(),
            log_scroll_offset: 0,
            log_scroll_x: 0,
            auto_scroll: true,
            last_launch_args: Vec::new(),
            is_router_mode: false,
            router_sync_state: RouterSyncState::Synced,
            theme: resolved_theme,
            theme_preset,
            theme_transparent,
            theme_path,
            theme_mtime,
            option_selector_index: 0,
            option_selector_list: Vec::new(),
            option_selector_values: Vec::new(),
            config_path: crate::config::get_llama_herd_dir().join("config.toml"),
            similar_config_files: Vec::new(),
            similar_config_index: None,
            temp: String::new(),
            top_p: String::new(),
            top_k: String::new(),
            config_file_name: String::new(),
            custom_names: HashMap::new(),
            ctx_str: String::new(),
            backup_config: true,
            pending_discard_action: None,
            min_p: String::new(),
            repeat_penalty: String::new(),
            repeat_last_n: String::new(),
            dry_multiplier: String::new(),
            dry_base: String::new(),
            dry_allowed_length: String::new(),
            dry_penalty_last_n: String::new(),
            dry_sequence_breaker: String::new(),
            reasoning: String::new(),
            reasoning_format: String::new(),
            reasoning_budget: String::new(),
            reasoning_effort: String::new(),
            reasoning_preserve: String::new(),
            spec_type: String::new(),
            spec_draft_n_max: String::new(),
            spec_draft_p_min: String::new(),
            n_cpu_moe: String::new(),
            moe_cache_mib: String::new(),
            spec_draft_n_ubatch: String::new(),
            spec_draft_sampling: String::new(),
            reasoning_list: vec![
                String::new(),
                "auto".to_owned(),
                "on".to_owned(),
                "off".to_owned(),
            ],
            reasoning_index: 0,
            reasoning_index_backup: 0,
            reasoning_format_list: vec![
                String::new(),
                "auto".to_owned(),
                "none".to_owned(),
                "deepseek".to_owned(),
                "deepseek-legacy".to_owned(),
            ],
            reasoning_format_index: 0,
            reasoning_format_index_backup: 0,
            reasoning_effort_list: vec![
                String::new(),
                "default".to_owned(),
                "minimal".to_owned(),
                "low".to_owned(),
                "medium".to_owned(),
                "high".to_owned(),
                "xhigh".to_owned(),
                "max".to_owned(),
            ],
            reasoning_effort_index: 0,
            reasoning_effort_index_backup: 0,
            reasoning_preserve_list: vec![String::new(), "true".to_owned(), "false".to_owned()],
            reasoning_preserve_index: 0,
            reasoning_preserve_index_backup: 0,
            spec_type_list: vec![
                String::new(),
                "none".to_owned(),
                "draft-mtp".to_owned(),
                "draft-eagle3".to_owned(),
                "draft-simple".to_owned(),
                "draft-dflash".to_owned(),
                "draft-dflash2".to_owned(),
                "draft-lilicorr".to_owned(),
                "draft-dspark".to_owned(),
                "ngram-simple".to_owned(),
                "ngram-map-k".to_owned(),
                "ngram-map-k4v".to_owned(),
                "ngram-mod".to_owned(),
                "ngram-cache".to_owned(),
            ],
            spec_type_index: 0,
            spec_type_backup: 0,
            spec_draft_sampling_list: vec![
                String::new(),
                "greedy".to_owned(),
                "probabilistic".to_owned(),
            ],
            spec_draft_sampling_index: 0,
            spec_draft_sampling_backup: 0,
            original_ctx_str: String::new(),
            original_ctx: 131_072,
            original_ngl: "auto".to_owned(),
            original_mmproj_index: 0,
            original_mmproj_device: String::new(),
            original_draft_index: 0,
            original_draft_ngl: String::new(),
            original_temp: String::new(),
            original_top_p: String::new(),
            original_top_k: String::new(),
            original_total_layers: None,
            original_variants: "all".to_owned(),
            original_config_file_name: String::new(),
            original_custom_names: HashMap::new(),
            original_min_p: String::new(),
            original_repeat_penalty: String::new(),
            original_repeat_last_n: String::new(),
            original_dry_multiplier: String::new(),
            original_dry_base: String::new(),
            original_dry_allowed_length: String::new(),
            original_dry_penalty_last_n: String::new(),
            original_dry_sequence_breaker: String::new(),
            original_reasoning: String::new(),
            original_reasoning_format: String::new(),
            original_reasoning_budget: String::new(),
            original_reasoning_effort: String::new(),
            original_reasoning_preserve: String::new(),
            original_reasoning_index: 0,
            original_reasoning_format_index: 0,
            original_reasoning_effort_index: 0,
            original_reasoning_preserve_index: 0,
            original_spec_type: String::new(),
            original_spec_type_index: 0,
            original_spec_draft_n_max: String::new(),
            original_spec_draft_p_min: String::new(),
            original_n_cpu_moe: String::new(),
            original_moe_cache_mib: String::new(),
            original_spec_draft_n_ubatch: String::new(),
            original_spec_draft_sampling: String::new(),
            original_spec_draft_sampling_index: 0,
            original_hidden: false,
            tick_count: 0,
            last_models_dir_state: last_models_dir_state.clone(),
            last_stable_models_dir_state: last_models_dir_state,
            models_dir_changed_dirty: false,
            models_dir_invalid,
            shared_models_dir,
            validation_error: None,
            startup_error: None,
            confirm_save_scroll: 0,
            draft_total_layers: None,
        };

        state.rebuild_grouped_models();
        state.sync_models_list_state();
        state.load_current_preset_settings(None);
        state
    }

    /// Reloads the application theme according to current `theme_preset` and `theme_transparent` settings.
    pub fn reload_theme(&mut self) {
        self.theme = self
            .theme_preset
            .build_theme(Some(&self.theme_path), self.theme_transparent);
        self.theme_mtime = self.theme_path.metadata().and_then(|m| m.modified()).ok();
    }

    /// Refreshes cached compute device entries from `llama-server --list-devices` (with topology fallback).
    pub fn refresh_detected_devices(&mut self, force_rescan: bool) {
        if force_rescan || self.detected_devices_dirty || self.detected_devices.is_empty() {
            if force_rescan || self.detected_devices_dirty {
                crate::topology::invalidate_server_devices_cache();
            }
            self.detected_devices = crate::topology::scan_server_devices(&self.server_exe);
        }
        self.detected_devices_dirty = false;
    }

    /// Builds `option_selector_list`, parallel `option_selector_values`, and pre-selected
    /// `option_selector_index` for global `"device"` or `"mmproj-device"` settings.
    pub fn populate_global_device_selector(&mut self, setting_key: &str) {
        let is_mmproj = setting_key == "mmproj-device";
        let mut labels = Vec::new();
        let mut values = Vec::new();

        labels.push(if is_mmproj {
            "auto (Follow --device)".to_owned()
        } else {
            "auto (All GPUs / Default)".to_owned()
        });
        values.push("auto".to_owned());

        for dev in &self.detected_devices {
            labels.push(dev.display_label());
            values.push(dev.id.clone());
        }

        if !is_mmproj && self.detected_devices.len() >= 2 {
            let all_ids: String = self
                .detected_devices
                .iter()
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>()
                .join(",");
            labels.push(format!("All detected ({all_ids})"));
            values.push(all_ids);
        }

        labels.push(if is_mmproj {
            "none (CPU / No Offload)".to_owned()
        } else {
            "none (CPU only — no GPU offload)".to_owned()
        });
        values.push("none".to_owned());

        let selectable_count = labels.len();
        labels.push(RESCAN_DEVICES_LABEL.to_owned());
        values.push(RESCAN_DEVICES_LABEL.to_owned());
        labels.push(CUSTOM_MANUAL_LABEL.to_owned());
        values.push(CUSTOM_MANUAL_LABEL.to_owned());

        let current_raw =
            crate::config::get_global_config_string(&self.global_config, setting_key, "auto");
        let current_trimmed = current_raw.trim();
        let current_effective = if current_trimmed.is_empty() {
            "auto"
        } else {
            current_trimmed
        };

        let selected_idx = values[..selectable_count]
            .iter()
            .position(|canonical| {
                canonical == current_effective
                    || ((canonical == "auto" || canonical == "none")
                        && canonical.eq_ignore_ascii_case(current_effective))
            })
            .unwrap_or_else(|| labels.len().saturating_sub(1));

        self.option_selector_list = labels;
        self.option_selector_values = values;
        self.option_selector_index = selected_idx;
    }

    /// Returns the effective global `mmproj-device` string, falling back to `"auto"` when unset or blank.
    #[must_use]
    pub fn effective_global_mmproj_device(&self) -> String {
        let raw =
            crate::config::get_global_config_string(&self.global_config, "mmproj-device", "auto");
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            "auto".to_owned()
        } else {
            trimmed.to_owned()
        }
    }

    /// Builds `option_selector_list`, parallel `option_selector_values`, and pre-selected
    /// `option_selector_index` for the per-model Dashboard `MMProj Device` selector.
    pub fn populate_dashboard_mmproj_device_selector(&mut self) {
        let global_val = self.effective_global_mmproj_device();
        let mut labels = Vec::new();
        let mut values = Vec::new();

        labels.push(format!("Inherit (Global: {global_val})"));
        values.push(String::new());

        for dev in &self.detected_devices {
            labels.push(dev.display_label());
            values.push(dev.id.clone());
        }

        labels.push("none (CPU / No Offload)".to_owned());
        values.push("none".to_owned());

        let selectable_count = labels.len();
        labels.push(RESCAN_DEVICES_LABEL.to_owned());
        values.push(RESCAN_DEVICES_LABEL.to_owned());
        labels.push(CUSTOM_MANUAL_LABEL.to_owned());
        values.push(CUSTOM_MANUAL_LABEL.to_owned());

        let current_trimmed = self.mmproj_device.trim();
        let selected_idx = values[..selectable_count]
            .iter()
            .position(|canonical| {
                canonical == current_trimmed
                    || (canonical == "none" && canonical.eq_ignore_ascii_case(current_trimmed))
            })
            .unwrap_or_else(|| labels.len().saturating_sub(1));

        self.option_selector_list = labels;
        self.option_selector_values = values;
        self.option_selector_index = selected_idx;
    }

    /// Stops the active managed server process (if any) and resets router tracking flags.
    pub fn stop_active_server(&mut self) {
        if let Some(mut server) = self.active_server.take() {
            server.kill();
        }
        self.is_router_mode = false;
        self.router_sync_state = RouterSyncState::Synced;
    }

    /// Marks `router_sync_state` as [`RouterSyncState::NeedsRestart`] if a router server is active.
    pub const fn finalize_post_save_router_sync(&mut self) {
        if self.is_router_mode && self.active_server.is_some() {
            self.router_sync_state = RouterSyncState::NeedsRestart;
        }
    }

    /// Test helper that sets `router_sync_state` to `NeedsRestart` when router mode and `active` are true.
    pub const fn mark_router_dirty_if_active_for_test(&mut self, active: bool) {
        if self.is_router_mode && active {
            self.router_sync_state = RouterSyncState::NeedsRestart;
        }
    }

    /// Opens the interactive directory picker for selecting the GGUF models directory.
    pub fn open_models_dir_picker(&mut self) {
        self.screen = AppScreen::PickingModelsDir;
        let initial_path = if self.models_dir.as_os_str().is_empty() {
            crate::config::get_home_dir().unwrap_or_else(|| PathBuf::from("."))
        } else {
            self.models_dir.clone()
        };
        self.picker = Some(crate::tui::picker::FilePicker::new(
            initial_path,
            crate::tui::picker::PickerMode::Directory,
        ));
    }

    /// Stops any active or orphaned server processes and launches a new managed server.
    ///
    /// # Errors
    ///
    /// Returns an error string if the server process fails to spawn.
    pub fn launch_managed_server(
        &mut self,
        launch_args: Vec<String>,
        model_name: Option<String>,
        is_router_mode: bool,
        event_tx: &std::sync::mpsc::Sender<crate::tui::TuiEvent>,
    ) -> Result<(), String> {
        self.stop_active_server();
        crate::launcher::kill_existing_servers();

        let effective_model_name = if is_router_mode { None } else { model_name };
        let config = crate::tui::logs::SupervisorConfig::from_launch(
            launch_args.clone(),
            self.models_dir.clone(),
            effective_model_name,
            &self.global_config,
        );

        let server = ActiveServer::spawn_supervised(config, Some(event_tx.clone()))
            .map_err(|e| format!("Failed to spawn server: {e}"))?;

        self.last_launch_args = launch_args;
        self.is_router_mode = is_router_mode;
        self.router_sync_state = RouterSyncState::Synced;
        self.active_server = Some(server);
        self.screen = AppScreen::Logs;
        self.active_tab = 2;
        self.logs_paused = false;
        self.paused_logs_buffer.clear();
        self.auto_scroll = true;
        self.log_scroll_offset = 0;
        self.log_scroll_x = 0;

        Ok(())
    }

    /// Sets `input_buffer` and resets `input_cursor` to the end of the text.
    pub fn set_input_buffer(&mut self, value: impl Into<String>) {
        self.input_buffer = value.into();
        self.input_cursor = None;
    }

    /// Returns the effective character cursor index within `input_buffer`.
    #[must_use]
    pub fn effective_input_cursor(&self) -> usize {
        let len = self.input_buffer.chars().count();
        self.input_cursor.map_or(len, |c| c.min(len))
    }

    /// Returns the indices of `grouped_models` matching `model_filter` (or all indices if empty).
    #[must_use]
    pub fn filtered_model_indices(&self) -> Vec<usize> {
        let query = self.model_filter.trim().to_ascii_lowercase();
        if query.is_empty() {
            return (0..self.grouped_models.len()).collect();
        }
        self.grouped_models
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                m.base_name.to_ascii_lowercase().contains(&query)
                    || m.variants
                        .iter()
                        .any(|v| v.preset_name.to_ascii_lowercase().contains(&query))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Returns the indices of `SETTINGS` matching `settings_filter` (or all indices if empty).
    #[must_use]
    pub fn filtered_setting_indices(&self) -> Vec<usize> {
        let query = self.settings_filter.trim().to_ascii_lowercase();
        if query.is_empty() {
            return (0..crate::tui::ui::SETTINGS.len()).collect();
        }
        crate::tui::ui::SETTINGS
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item.label.to_ascii_lowercase().contains(&query)
                    || item.key.to_ascii_lowercase().contains(&query)
                    || item.group.to_ascii_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect()
    }
}
