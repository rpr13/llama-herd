use super::{AppState, ModelVariant, ModelsDirPollResult, ModelsDirState, ModelsDirWatcher};
use crate::config::UserSettings;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Represents a single unsaved configuration property change for diff display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigChangeEntry {
    /// Human-readable parameter label.
    pub label: String,
    /// Original value loaded from configuration.
    pub old_val: String,
    /// Current edited value in the dashboard.
    pub new_val: String,
}

/// Validates and normalizes a model configuration filename, appending `.toml` once if absent.
///
/// Rejects empty strings (when `fallback` is also empty), path separators (`/` or `\`),
/// parent directory traversal (`..`), leading `.` filenames, `:`, and NUL characters.
///
/// # Errors
///
/// Returns an error message if the filename is empty or contains unsafe path components.
pub fn resolve_sanitized_config_filename(input: &str, fallback: &str) -> Result<String, String> {
    let trimmed = input.trim();
    let candidate = if trimmed.is_empty() {
        fallback.trim()
    } else {
        trimmed
    };
    if candidate.is_empty() {
        return Err("Config file name cannot be empty".to_owned());
    }
    if candidate.contains('/') || candidate.contains('\\') {
        return Err("Config file name must not contain path separators".to_owned());
    }
    if candidate.contains("..") || candidate.starts_with('.') {
        return Err("Config file name must not contain '..' or start with '.'".to_owned());
    }
    if candidate.contains(':') || candidate.contains('\0') {
        return Err("Config file name contains invalid characters".to_owned());
    }
    let bytes = candidate.as_bytes();
    let normalized = if bytes.len() >= 5 && bytes[bytes.len() - 5..].eq_ignore_ascii_case(b".toml")
    {
        format!("{}.toml", &candidate[..bytes.len() - 5])
    } else {
        format!("{candidate}.toml")
    };
    Ok(normalized)
}

/// Validates and normalizes a non-empty model configuration filename, appending `.toml` once if absent.
///
/// # Errors
///
/// Returns an error message if the filename is empty or contains unsafe path components.
pub fn sanitize_config_filename(input: &str) -> Result<String, String> {
    resolve_sanitized_config_filename(input, "")
}

impl AppState {
    /// Scans `models_dir` in a single pass and refreshes the cached `mmproj` and `draft` GGUF lists.
    pub fn refresh_models_dir_asset_cache(&mut self) {
        let mut gguf_files = Vec::new();
        let mut toml_draft_flags: Vec<(String, bool)> = Vec::new();

        if let Ok(entries) = std::fs::read_dir(&self.models_dir) {
            let mut toml_paths = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                    if ext.eq_ignore_ascii_case("gguf") {
                        gguf_files.push(path);
                    } else if ext.eq_ignore_ascii_case("toml") {
                        toml_paths.push(path);
                    }
                }
            }
            toml_paths.sort();
            for sp in toml_paths {
                let js_stem = sp
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let cfg = crate::config::load_toml_silent(&sp);
                let is_d = cfg
                    .get("llama-herd")
                    .and_then(|lh| lh.get("is-draft").or_else(|| lh.get("is-draft-only")))
                    .and_then(serde_json::Value::as_bool)
                    == Some(true);
                toml_draft_flags.push((js_stem, is_d));
            }
        }
        gguf_files.sort();

        let mut mmproj_files = Vec::new();
        let mut draft_files = Vec::new();
        for path in gguf_files {
            let file_lower = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if file_lower.contains("mmproj") {
                mmproj_files.push(path);
            } else {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                let is_draft = crate::discovery::is_draft_sidecar_filename(&stem)
                    || toml_draft_flags
                        .iter()
                        .find(|(js_stem, _)| stem.starts_with(js_stem.as_str()))
                        .is_some_and(|(_, is_d)| *is_d);
                if is_draft {
                    draft_files.push(path);
                }
            }
        }

        self.cached_mmproj_files = mmproj_files;
        self.cached_draft_files = draft_files;
        self.asset_cache_dirty = false;
    }

    /// Loads the configuration settings for the currently selected preset, with an optional path override.
    #[allow(
        clippy::similar_names,
        clippy::too_many_lines,
        clippy::cast_possible_truncation
    )]
    pub fn load_current_preset_settings(&mut self, toml_path_override: Option<PathBuf>) {
        self.models_dir_changed_dirty = false;
        let (preset_name, model_path): (String, PathBuf) =
            if let Some(grouped_model) = self.grouped_models.get(self.selected_model_index) {
                let p_name = grouped_model
                    .variants
                    .get(grouped_model.selected_variant_index)
                    .map_or_else(
                        || grouped_model.base_name.clone(),
                        |v| v.preset_name.clone(),
                    );
                (p_name, grouped_model.model_path.clone())
            } else if !self.presets.is_empty() {
                if self.preset_index >= self.presets.len() {
                    self.preset_index = 0;
                }
                let (ref p_name, ref m_path) = self.presets[self.preset_index];
                (p_name.clone(), m_path.clone())
            } else if let Some(ref override_path) = toml_path_override {
                let m_path = override_path.with_extension("gguf");
                let p_name = crate::discovery::clean_model_id(&m_path);
                (p_name, m_path)
            } else {
                return;
            };

        let mut ini_settings =
            crate::config::load_settings_from_ini(&preset_name, &self.preset_path)
                .unwrap_or_default();

        let mut assets = crate::discovery::discover_assets(&model_path, &self.models_dir);
        if let Some(ref path) = toml_path_override {
            assets.config = crate::config::load_toml_silent(path);
        }

        let model_toml =
            crate::config::ModelTomlConfig::from_json_map(&assets.config).unwrap_or_default();

        let is_hidden = model_toml.is_hidden() || crate::discovery::is_model_hidden(&assets.config);
        self.hidden = is_hidden;
        self.original_hidden = is_hidden;
        let get_lh_val = |key: &str| -> Option<&serde_json::Value> {
            assets.config.get("llama-herd").and_then(|lh| lh.get(key))
        };
        let get_long_val = |key: &str| -> Option<&serde_json::Value> {
            assets
                .config
                .get("llama-server-long")
                .and_then(|l| l.get(key))
                .or_else(|| assets.config.get(key))
        };

        let mut custom_names = HashMap::new();
        if let Some(ref c_names) = model_toml.llama_herd.custom_names {
            for (k, v) in c_names {
                if !v.trim().is_empty() {
                    custom_names.insert(k.clone(), v.trim().to_owned());
                }
            }
        }
        let custom_val = model_toml
            .llama_herd
            .custom_name
            .as_ref()
            .or_else(|| get_lh_val("custom-names"))
            .or_else(|| get_long_val("custom-name"))
            .or_else(|| get_long_val("custom-names"));
        if let Some(val) = custom_val {
            if let Some(obj) = val.as_object() {
                for (k, v) in obj {
                    if let Some(s) = v.as_str()
                        && !s.trim().is_empty()
                    {
                        custom_names.insert(k.clone(), s.trim().to_owned());
                    }
                }
            } else if let Some(s) = val.as_str()
                && !s.trim().is_empty()
            {
                custom_names.insert("base".to_owned(), s.trim().to_owned());
            }
        }
        self.custom_names = custom_names.clone();
        self.original_custom_names = custom_names;

        let total_layers = model_toml
            .llama_herd
            .total_layers
            .or_else(|| get_long_val("total-layers").and_then(|v| v.as_u64().map(|i| i as usize)));
        self.total_layers = total_layers;

        let variants_str = model_toml
            .llama_herd
            .variants
            .as_ref()
            .or_else(|| get_long_val("variants"))
            .map_or_else(
                || "all".to_owned(),
                |v| match v {
                    serde_json::Value::String(s) => s.clone(),
                    serde_json::Value::Array(arr) => arr
                        .iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    _ => "all".to_owned(),
                },
            );
        self.variants = variants_str;

        // Context Size
        let ctx_val = ini_settings.remove("ctx-size").map_or_else(
            || {
                get_lh_val("ctx-size")
                    .or_else(|| get_long_val("ctx-size"))
                    .cloned()
                    .unwrap_or_else(|| serde_json::Value::String("131072".to_owned()))
            },
            serde_json::Value::String,
        );
        self.ctx = crate::config::parse_ctx(&ctx_val).unwrap_or(131_072);

        // NGL
        self.ngl = ini_settings.remove("n-gpu-layers").unwrap_or_else(|| {
            get_lh_val("ngl")
                .or_else(|| get_lh_val("n-gpu-layers"))
                .or_else(|| get_long_val("ngl"))
                .or_else(|| get_long_val("n-gpu-layers"))
                .and_then(|v| {
                    v.as_str()
                        .map(ToOwned::to_owned)
                        .or_else(|| v.as_i64().map(|i| i.to_string()))
                })
                .unwrap_or_else(|| "auto".to_owned())
        });

        if self.asset_cache_dirty {
            self.refresh_models_dir_asset_cache();
        }

        // Populate mmproj list from cache
        self.mmproj_list = vec![None];
        for f in &self.cached_mmproj_files {
            self.mmproj_list.push(Some(f.clone()));
        }

        // Find active mmproj
        self.mmproj_index = 0;
        let variant_uses_vision = matches!(self.current_variant_key(), "vision" | "draft-vision");
        if let Some(active_mmproj) = ini_settings.remove("mmproj") {
            let active_name = Path::new(&active_mmproj).file_name().unwrap_or_default();
            for (idx, opt) in self.mmproj_list.iter().enumerate() {
                if let Some(path) = opt
                    && path.file_name().unwrap_or_default() == active_name
                {
                    self.mmproj_index = idx;
                    break;
                }
            }
        } else if variant_uses_vision {
            let heuristic_mmproj = get_lh_val("mmproj")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
                .or_else(|| {
                    crate::discovery::find_matching_mmproj(
                        &model_path,
                        &self
                            .mmproj_list
                            .iter()
                            .filter_map(Clone::clone)
                            .collect::<Vec<_>>(),
                    )
                });
            if let Some(ref hm) = heuristic_mmproj {
                let hm_name = hm.file_name().unwrap_or_default();
                for (idx, opt) in self.mmproj_list.iter().enumerate() {
                    if let Some(path) = opt
                        && path.file_name().unwrap_or_default() == hm_name
                    {
                        self.mmproj_index = idx;
                        break;
                    }
                }
            }
        }

        // Populate draft list from cache
        self.draft_list = vec![None];
        for f in &self.cached_draft_files {
            if f != &model_path {
                self.draft_list.push(Some(f.clone()));
            }
        }

        self.draft_index = 0;
        self.draft_ngl = String::new();

        let model_is_draft = {
            let stem = model_path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();
            self.draft_list.iter().filter_map(|o| o.as_ref()).any(|p| {
                p.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase()
                    == stem
            })
        };
        let variant_uses_draft = matches!(self.current_variant_key(), "draft" | "draft-vision");
        if !model_is_draft {
            if let Some(active_draft) = ini_settings.remove("model-draft") {
                let active_name = Path::new(&active_draft).file_name().unwrap_or_default();
                for (idx, opt) in self.draft_list.iter().enumerate() {
                    if let Some(path) = opt
                        && path.file_name().unwrap_or_default() == active_name
                    {
                        self.draft_index = idx;
                        break;
                    }
                }
            } else if variant_uses_draft {
                // Automatically select draft if discovered by heuristic or defined in TOML
                let heuristic_draft = get_lh_val("draft")
                    .and_then(|v| v.as_str())
                    .map(PathBuf::from)
                    .or_else(|| {
                        crate::discovery::find_matching_draft(
                            &model_path,
                            &self
                                .draft_list
                                .iter()
                                .filter_map(Clone::clone)
                                .collect::<Vec<_>>(),
                        )
                    });
                if let Some(ref hd) = heuristic_draft {
                    let hd_name = hd.file_name().unwrap_or_default();
                    for (idx, opt) in self.draft_list.iter().enumerate() {
                        if let Some(path) = opt
                            && path.file_name().unwrap_or_default() == hd_name
                        {
                            self.draft_index = idx;
                            break;
                        }
                    }
                }
            }
        }

        let get_string_val = |v: Option<&serde_json::Value>| -> String {
            match v {
                Some(serde_json::Value::String(s)) => s.clone(),
                Some(serde_json::Value::Number(n)) => n.to_string(),
                Some(serde_json::Value::Bool(b)) => b.to_string(),
                _ => String::new(),
            }
        };

        let draft_model_opt = self.draft_list.get(self.draft_index).cloned().flatten();
        let draft_config = draft_model_opt.map(|df| {
            let df_path = self.models_dir.join(df);
            let df_toml_path = crate::config::resolve_toml_path(&df_path, &self.models_dir);
            crate::config::load_toml_silent(&df_toml_path)
        });
        let draft_total_layers = draft_config.as_ref().and_then(|dc| {
            dc.get("llama-herd")
                .and_then(|lh| lh.get("total-layers"))
                .or_else(|| {
                    dc.get("llama-server-long")
                        .and_then(|l| l.get("total-layers"))
                })
                .or_else(|| dc.get("total-layers"))
                .and_then(|v| v.as_u64().and_then(|i| usize::try_from(i).ok()))
        });
        self.draft_total_layers = draft_total_layers;
        let get_draft_long = |key: &str| -> Option<&serde_json::Value> {
            draft_config.as_ref().and_then(|dc| {
                dc.get("llama-server-long")
                    .and_then(|l| l.get(key))
                    .or_else(|| dc.get(key))
            })
        };

        if !model_is_draft && self.draft_index > 0 {
            let draft_ngl_val = ini_settings
                .remove("gpu-layers-draft")
                .unwrap_or_else(|| get_string_val(get_draft_long("ngl")));
            self.draft_ngl = if draft_ngl_val.is_empty() {
                "auto".to_owned()
            } else {
                draft_ngl_val
            };
        } else {
            self.draft_ngl = String::new();
        }

        let toml_path = toml_path_override
            .unwrap_or_else(|| crate::config::resolve_toml_path(&model_path, &self.models_dir));
        let config_file_name = toml_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("model.toml")
            .to_owned();

        let config = crate::config::load_toml_silent(&toml_path);
        let get_long_val = |key: &str| -> Option<&serde_json::Value> {
            config
                .get("llama-server-long")
                .and_then(|l| l.get(key))
                .or_else(|| config.get(key))
        };

        // Context representation
        let ctx_str_val = match &ctx_val {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Number(n) => n.to_string(),
            _ => "131072".to_owned(),
        };

        let temp_val = get_string_val(get_long_val("temp"));
        let top_p_val = get_string_val(get_long_val("top-p"));
        let top_k_val = get_string_val(get_long_val("top-k"));
        let min_p_val = get_string_val(get_long_val("min-p"));
        let repeat_penalty_val = get_string_val(get_long_val("repeat-penalty"));
        let repeat_last_n_val = get_string_val(get_long_val("repeat-last-n"));
        let dry_multiplier_val = get_string_val(get_long_val("dry-multiplier"));
        let dry_base_val = get_string_val(get_long_val("dry-base"));
        let dry_allowed_length_val = get_string_val(get_long_val("dry-allowed-length"));
        let dry_penalty_last_n_val = get_string_val(get_long_val("dry-penalty-last-n"));
        let dry_sequence_breaker_val = get_string_val(get_long_val("dry-sequence-breaker"));
        let reasoning_val = get_string_val(get_long_val("reasoning"));
        let reasoning_format_val = get_string_val(get_long_val("reasoning-format"));
        let reasoning_budget_val = get_string_val(get_long_val("reasoning-budget"));
        let reasoning_effort_val = get_string_val(get_long_val("reasoning-effort"));
        let reasoning_preserve_val = get_string_val(get_long_val("reasoning-preserve"));
        let spec_draft_n_max_val = get_string_val(
            get_long_val("spec-draft-n-max").or_else(|| get_draft_long("spec-draft-n-max")),
        );
        let spec_draft_p_min_val = get_string_val(
            get_long_val("spec-draft-p-min").or_else(|| get_draft_long("spec-draft-p-min")),
        );
        let n_cpu_moe_val = get_string_val(
            get_long_val("n-cpu-moe")
                .or_else(|| config.get("llama-herd").and_then(|lh| lh.get("n-cpu-moe"))),
        );
        let moe_cache_mib_val = get_string_val(get_long_val("moe-cache-mib").or_else(|| {
            config
                .get("llama-herd")
                .and_then(|lh| lh.get("moe-cache-mib"))
        }));
        let spec_draft_n_ubatch_val = get_string_val(
            get_long_val("spec-draft-n-ubatch").or_else(|| get_draft_long("spec-draft-n-ubatch")),
        );
        let spec_draft_sampling_val = get_string_val(
            get_long_val("spec-draft-sampling").or_else(|| get_draft_long("spec-draft-sampling")),
        );
        let mmproj_device_val = get_string_val(get_long_val("mmproj-device"));

        self.config_file_name = config_file_name.clone();
        self.original_config_file_name = config_file_name;

        self.ctx_str = ctx_str_val.clone();
        self.original_ctx_str = ctx_str_val;
        self.original_ctx = self.ctx;

        self.original_ngl = self.ngl.clone();

        self.original_mmproj_index = self.mmproj_index;
        self.mmproj_device.clone_from(&mmproj_device_val);
        self.original_mmproj_device = mmproj_device_val;
        self.original_draft_index = self.draft_index;
        self.original_draft_ngl = self.draft_ngl.clone();

        self.temp = temp_val.clone();
        self.original_temp = temp_val;

        self.top_p = top_p_val.clone();
        self.original_top_p = top_p_val;

        self.top_k = top_k_val.clone();
        self.original_top_k = top_k_val;

        self.min_p = min_p_val.clone();
        self.original_min_p = min_p_val;

        self.repeat_penalty = repeat_penalty_val.clone();
        self.original_repeat_penalty = repeat_penalty_val;

        self.repeat_last_n = repeat_last_n_val.clone();
        self.original_repeat_last_n = repeat_last_n_val;
        self.dry_multiplier = dry_multiplier_val.clone();
        self.original_dry_multiplier = dry_multiplier_val;
        self.dry_base = dry_base_val.clone();
        self.original_dry_base = dry_base_val;
        self.dry_allowed_length = dry_allowed_length_val.clone();
        self.original_dry_allowed_length = dry_allowed_length_val;
        self.dry_penalty_last_n = dry_penalty_last_n_val.clone();
        self.original_dry_penalty_last_n = dry_penalty_last_n_val;
        self.dry_sequence_breaker = dry_sequence_breaker_val.clone();
        self.original_dry_sequence_breaker = dry_sequence_breaker_val;
        self.reasoning.clone_from(&reasoning_val);
        self.original_reasoning.clone_from(&reasoning_val);
        self.reasoning_index = self
            .reasoning_list
            .iter()
            .position(|r| r == &reasoning_val)
            .unwrap_or(0);
        self.original_reasoning_index = self.reasoning_index;

        let spec_type_val =
            get_string_val(get_long_val("spec-type").or_else(|| get_draft_long("spec-type")));

        self.reasoning_format.clone_from(&reasoning_format_val);
        self.original_reasoning_format
            .clone_from(&reasoning_format_val);
        self.reasoning_format_index = self
            .reasoning_format_list
            .iter()
            .position(|r| r == &reasoning_format_val)
            .unwrap_or(0);
        self.original_reasoning_format_index = self.reasoning_format_index;

        self.reasoning_budget = reasoning_budget_val.clone();
        self.original_reasoning_budget = reasoning_budget_val;

        self.reasoning_effort.clone_from(&reasoning_effort_val);
        self.original_reasoning_effort
            .clone_from(&reasoning_effort_val);
        self.reasoning_effort_index = self
            .reasoning_effort_list
            .iter()
            .position(|r| r == &reasoning_effort_val)
            .unwrap_or(0);
        self.original_reasoning_effort_index = self.reasoning_effort_index;

        self.reasoning_preserve.clone_from(&reasoning_preserve_val);
        self.original_reasoning_preserve
            .clone_from(&reasoning_preserve_val);
        self.reasoning_preserve_index = self
            .reasoning_preserve_list
            .iter()
            .position(|r| r == &reasoning_preserve_val)
            .unwrap_or(0);
        self.original_reasoning_preserve_index = self.reasoning_preserve_index;

        self.spec_type.clone_from(&spec_type_val);
        self.original_spec_type.clone_from(&spec_type_val);
        self.spec_type_index = self
            .spec_type_list
            .iter()
            .position(|s| s == &spec_type_val)
            .unwrap_or(0);
        self.original_spec_type_index = self.spec_type_index;

        self.spec_draft_n_max = spec_draft_n_max_val.clone();
        self.original_spec_draft_n_max = spec_draft_n_max_val;

        self.spec_draft_p_min = spec_draft_p_min_val.clone();
        self.original_spec_draft_p_min = spec_draft_p_min_val;

        self.n_cpu_moe = n_cpu_moe_val.clone();
        self.original_n_cpu_moe = n_cpu_moe_val;

        self.moe_cache_mib = moe_cache_mib_val.clone();
        self.original_moe_cache_mib = moe_cache_mib_val;

        self.spec_draft_n_ubatch = spec_draft_n_ubatch_val.clone();
        self.original_spec_draft_n_ubatch = spec_draft_n_ubatch_val;

        self.spec_draft_sampling
            .clone_from(&spec_draft_sampling_val);
        self.original_spec_draft_sampling
            .clone_from(&spec_draft_sampling_val);
        self.spec_draft_sampling_index = self
            .spec_draft_sampling_list
            .iter()
            .position(|s| s == &spec_draft_sampling_val)
            .unwrap_or(0);
        self.original_spec_draft_sampling_index = self.spec_draft_sampling_index;

        self.original_total_layers = self.total_layers;
        self.original_variants = self.variants.clone();
    }

    /// Saves the current configuration of the selected preset, optionally generating a backup file first.
    ///
    /// # Errors
    ///
    /// Returns an `std::io::Error` if the configuration cannot be saved or if the backup file cannot be created.
    #[allow(clippy::too_many_lines, clippy::cast_possible_wrap)]
    pub fn save_current_preset_config(
        &mut self,
        create_backup: bool,
    ) -> Result<(), std::io::Error> {
        self.models_dir_changed_dirty = false;
        let filename =
            sanitize_config_filename(&self.config_file_name).map_err(std::io::Error::other)?;

        let target_path = self.models_dir.join(&filename);

        if create_backup && target_path.exists() {
            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            let backup_path = self.models_dir.join(format!("{filename}.bak.{timestamp}"));
            let _ = std::fs::copy(&target_path, &backup_path);
        }

        let mut current_config = crate::config::load_toml_silent(&target_path);

        let mut herd_obj = current_config
            .remove("llama-herd")
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();

        let mut long_obj = current_config
            .remove("llama-server-long")
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default();

        // 1. ctx-size (save as "<N>k" when evenly divisible by 1024)
        if self.ctx_str.is_empty() {
            long_obj.remove("ctx-size");
        } else if let Ok(tokens) = crate::config::parse_ctx_str(&self.ctx_str) {
            if tokens > 0 && tokens % 1024 == 0 {
                long_obj.insert(
                    "ctx-size".to_owned(),
                    serde_json::Value::String(format!("{}k", tokens / 1024)),
                );
            } else {
                long_obj.insert(
                    "ctx-size".to_owned(),
                    serde_json::Value::Number((tokens as i64).into()),
                );
            }
        } else if let Ok(num) = self.ctx_str.parse::<i64>() {
            long_obj.insert("ctx-size".to_owned(), serde_json::Value::Number(num.into()));
        } else {
            long_obj.insert(
                "ctx-size".to_owned(),
                serde_json::Value::String(self.ctx_str.clone()),
            );
        }

        // 2. ngl
        if self.ngl.is_empty() {
            long_obj.remove("ngl");
        } else if let Ok(num) = self.ngl.parse::<i64>() {
            long_obj.insert("ngl".to_owned(), serde_json::Value::Number(num.into()));
        } else {
            long_obj.insert(
                "ngl".to_owned(),
                serde_json::Value::String(self.ngl.clone()),
            );
        }

        // mmproj-device
        let mmproj_device_trimmed = self.mmproj_device.trim();
        if mmproj_device_trimmed.is_empty() {
            long_obj.remove("mmproj-device");
        } else {
            long_obj.insert(
                "mmproj-device".to_owned(),
                serde_json::Value::String(mmproj_device_trimmed.to_owned()),
            );
        }
        self.original_mmproj_device.clone_from(&self.mmproj_device);

        // n-cpu-moe & moe-cache-mib
        update_int_setting(&mut long_obj, "n-cpu-moe", &self.n_cpu_moe);
        herd_obj.remove("n-cpu-moe");
        update_int_setting(&mut long_obj, "moe-cache-mib", &self.moe_cache_mib);
        herd_obj.remove("moe-cache-mib");

        // 3. temp
        update_float_setting(&mut long_obj, "temp", &self.temp);

        // 4. top-p
        update_float_setting(&mut long_obj, "top-p", &self.top_p);

        // 5. top-k
        update_int_setting(&mut long_obj, "top-k", &self.top_k);

        // min-p
        update_float_setting(&mut long_obj, "min-p", &self.min_p);

        // repeat-penalty
        update_float_setting(&mut long_obj, "repeat-penalty", &self.repeat_penalty);

        // repeat-last-n
        update_int_setting(&mut long_obj, "repeat-last-n", &self.repeat_last_n);
        update_float_setting(&mut long_obj, "dry-multiplier", &self.dry_multiplier);
        update_float_setting(&mut long_obj, "dry-base", &self.dry_base);
        update_int_setting(
            &mut long_obj,
            "dry-allowed-length",
            &self.dry_allowed_length,
        );
        update_int_setting(
            &mut long_obj,
            "dry-penalty-last-n",
            &self.dry_penalty_last_n,
        );
        if self.dry_sequence_breaker.is_empty() {
            long_obj.remove("dry-sequence-breaker");
        } else {
            long_obj.insert(
                "dry-sequence-breaker".to_owned(),
                serde_json::Value::String(self.dry_sequence_breaker.clone()),
            );
        }
        // reasoning
        if self.reasoning.is_empty() {
            long_obj.remove("reasoning");
        } else {
            long_obj.insert(
                "reasoning".to_owned(),
                serde_json::Value::String(self.reasoning.clone()),
            );
        }

        // reasoning-format
        if self.reasoning_format.is_empty() {
            long_obj.remove("reasoning-format");
        } else {
            long_obj.insert(
                "reasoning-format".to_owned(),
                serde_json::Value::String(self.reasoning_format.clone()),
            );
        }

        // reasoning-budget
        update_int_setting(&mut long_obj, "reasoning-budget", &self.reasoning_budget);

        // reasoning-effort
        if self.reasoning_effort.is_empty() {
            long_obj.remove("reasoning-effort");
        } else {
            long_obj.insert(
                "reasoning-effort".to_owned(),
                serde_json::Value::String(self.reasoning_effort.clone()),
            );
        }

        // reasoning-preserve
        if self.reasoning_preserve.is_empty() {
            long_obj.remove("reasoning-preserve");
        } else if self.reasoning_preserve.eq_ignore_ascii_case("true") {
            long_obj.insert(
                "reasoning-preserve".to_owned(),
                serde_json::Value::Bool(true),
            );
        } else if self.reasoning_preserve.eq_ignore_ascii_case("false") {
            long_obj.insert(
                "reasoning-preserve".to_owned(),
                serde_json::Value::Bool(false),
            );
        } else {
            long_obj.insert(
                "reasoning-preserve".to_owned(),
                serde_json::Value::String(self.reasoning_preserve.clone()),
            );
        }

        // When no draft model is selected (e.g. [B]/[V] or draftless ngram-*), only update edited
        // spec-* keys on the main model config and preserve any unrelated spec-* keys intact.
        if self.draft_index == 0 {
            if self.spec_type != self.original_spec_type {
                if self.spec_type.is_empty() {
                    long_obj.remove("spec-type");
                } else {
                    long_obj.insert(
                        "spec-type".to_owned(),
                        serde_json::Value::String(self.spec_type.clone()),
                    );
                }
            }
            if self.spec_draft_n_max != self.original_spec_draft_n_max {
                update_int_setting(&mut long_obj, "spec-draft-n-max", &self.spec_draft_n_max);
            }
            if self.spec_draft_p_min != self.original_spec_draft_p_min {
                update_float_setting(&mut long_obj, "spec-draft-p-min", &self.spec_draft_p_min);
            }
            if self.spec_draft_n_ubatch != self.original_spec_draft_n_ubatch {
                update_int_setting(
                    &mut long_obj,
                    "spec-draft-n-ubatch",
                    &self.spec_draft_n_ubatch,
                );
            }
            if self.spec_draft_sampling != self.original_spec_draft_sampling {
                if self.spec_draft_sampling.is_empty() {
                    long_obj.remove("spec-draft-sampling");
                } else {
                    long_obj.insert(
                        "spec-draft-sampling".to_owned(),
                        serde_json::Value::String(self.spec_draft_sampling.clone()),
                    );
                }
            }
        }

        // 6. total-layers
        if let Some(num) = self.total_layers {
            herd_obj.insert(
                "total-layers".to_owned(),
                serde_json::Value::Number(
                    #[allow(clippy::cast_possible_wrap)]
                    {
                        (num as i64).into()
                    },
                ),
            );
        } else {
            herd_obj.remove("total-layers");
        }

        // variants
        let trimmed_variants = self.variants.trim();
        if trimmed_variants.is_empty() || trimmed_variants.eq_ignore_ascii_case("all") {
            herd_obj.remove("variants");
        } else {
            let variant_list: Vec<&str> = trimmed_variants
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            if variant_list.is_empty()
                || (variant_list.len() == 1 && variant_list[0].eq_ignore_ascii_case("all"))
            {
                herd_obj.remove("variants");
            } else if variant_list.len() == 1 {
                herd_obj.insert(
                    "variants".to_owned(),
                    serde_json::Value::String(variant_list[0].to_owned()),
                );
            } else {
                let arr = variant_list
                    .into_iter()
                    .map(|v| serde_json::Value::String(v.to_owned()))
                    .collect();
                herd_obj.insert("variants".to_owned(), serde_json::Value::Array(arr));
            }
        }

        // 7. draft
        let draft_changed = self.draft_index != self.original_draft_index;
        let variant_uses_draft = matches!(self.current_variant_key(), "draft" | "draft-vision");

        let draft_val = match self.draft_list.get(self.draft_index) {
            Some(Some(path)) => path
                .file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned()),
            _ => String::new(),
        };

        let update_draft_config = |df_name: &str| {
            let df_path = self.models_dir.join(df_name);
            let df_toml_path = crate::config::resolve_toml_path(&df_path, &self.models_dir);
            let mut draft_config = crate::config::load_toml_silent(&df_toml_path);
            let mut draft_long_obj = draft_config
                .remove("llama-server-long")
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();

            // 1. ngl (for draft)
            if self.draft_ngl.is_empty() {
                draft_long_obj.remove("ngl");
            } else if let Ok(num) = self.draft_ngl.parse::<i64>() {
                draft_long_obj.insert("ngl".to_owned(), serde_json::Value::Number(num.into()));
            } else {
                draft_long_obj.insert(
                    "ngl".to_owned(),
                    serde_json::Value::String(self.draft_ngl.clone()),
                );
            }

            // 2. spec-draft-n-max
            update_int_setting(
                &mut draft_long_obj,
                "spec-draft-n-max",
                &self.spec_draft_n_max,
            );

            // 3. spec-draft-p-min
            update_float_setting(
                &mut draft_long_obj,
                "spec-draft-p-min",
                &self.spec_draft_p_min,
            );

            // 4. spec-type
            if self.spec_type.is_empty() {
                draft_long_obj.remove("spec-type");
            } else {
                draft_long_obj.insert(
                    "spec-type".to_owned(),
                    serde_json::Value::String(self.spec_type.clone()),
                );
            }

            // 5. spec-draft-n-ubatch
            update_int_setting(
                &mut draft_long_obj,
                "spec-draft-n-ubatch",
                &self.spec_draft_n_ubatch,
            );

            // 6. spec-draft-sampling
            if self.spec_draft_sampling.is_empty() {
                draft_long_obj.remove("spec-draft-sampling");
            } else {
                draft_long_obj.insert(
                    "spec-draft-sampling".to_owned(),
                    serde_json::Value::String(self.spec_draft_sampling.clone()),
                );
            }

            if !draft_long_obj.is_empty() {
                draft_config.insert(
                    "llama-server-long".to_owned(),
                    serde_json::Value::Object(draft_long_obj),
                );
            }

            let _ = crate::config::save_config(&df_toml_path, &draft_config);
        };

        if draft_changed {
            if !draft_val.is_empty() && draft_val != "None (Disabled)" {
                herd_obj.insert(
                    "draft".to_owned(),
                    serde_json::Value::String(draft_val.clone()),
                );
                update_draft_config(&draft_val);
            } else {
                herd_obj.insert(
                    "draft".to_owned(),
                    serde_json::Value::String("none".to_owned()),
                );
            }
        } else if variant_uses_draft && !draft_val.is_empty() && draft_val != "None (Disabled)" {
            herd_obj.insert(
                "draft".to_owned(),
                serde_json::Value::String(draft_val.clone()),
            );
            update_draft_config(&draft_val);
        }

        // 8. mmproj
        let mmproj_changed = self.mmproj_index != self.original_mmproj_index;
        let variant_uses_vision = matches!(self.current_variant_key(), "vision" | "draft-vision");

        let mmproj_val = match self.mmproj_list.get(self.mmproj_index) {
            Some(Some(path)) => path
                .file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned()),
            _ => String::new(),
        };
        if mmproj_changed {
            if !mmproj_val.is_empty() && mmproj_val != "None (Disabled)" {
                herd_obj.insert("mmproj".to_owned(), serde_json::Value::String(mmproj_val));
            } else {
                herd_obj.insert(
                    "mmproj".to_owned(),
                    serde_json::Value::String("none".to_owned()),
                );
            }
        } else if variant_uses_vision && !mmproj_val.is_empty() && mmproj_val != "None (Disabled)" {
            herd_obj.insert("mmproj".to_owned(), serde_json::Value::String(mmproj_val));
        }

        // 9. custom-name
        if self.custom_names.is_empty() {
            herd_obj.remove("custom-name");
            herd_obj.remove("custom-names");
        } else {
            let mut map = serde_json::Map::new();
            let mut sorted_keys: Vec<&String> = self.custom_names.keys().collect();
            sorted_keys.sort();
            for k in sorted_keys {
                let val = &self.custom_names[k];
                if !val.trim().is_empty() {
                    map.insert(k.clone(), serde_json::Value::String(val.clone()));
                }
            }
            herd_obj.remove("custom-names");
            herd_obj.insert("custom-name".to_owned(), serde_json::Value::Object(map));
        }
        herd_obj.remove("is-default");
        long_obj.remove("custom-name");
        long_obj.remove("custom-names");
        long_obj.remove("is-default");

        herd_obj.insert("hidden".to_owned(), serde_json::Value::Bool(self.hidden));
        herd_obj.remove("is-hidden");
        long_obj.remove("hidden");
        long_obj.remove("is-hidden");
        current_config.remove("hidden");
        current_config.remove("is-hidden");

        if !herd_obj.is_empty() {
            current_config.insert("llama-herd".to_owned(), serde_json::Value::Object(herd_obj));
        }
        if !long_obj.is_empty() {
            current_config.insert(
                "llama-server-long".to_owned(),
                serde_json::Value::Object(long_obj),
            );
        }

        let (current_preset_name, current_model_path) =
            if let Some(grouped_model) = self.grouped_models.get(self.selected_model_index) {
                let p_name = grouped_model
                    .variants
                    .get(grouped_model.selected_variant_index)
                    .map_or_else(
                        || grouped_model.base_name.clone(),
                        |v| v.preset_name.clone(),
                    );
                (Some(p_name), Some(grouped_model.model_path.clone()))
            } else if let Some((p_name, m_path)) = self.presets.get(self.preset_index) {
                (Some(p_name.clone()), Some(m_path.clone()))
            } else {
                (None, None)
            };
        let saved_variant = self.current_variant_key();

        crate::config::save_config(&target_path, &current_config)?;

        // Regenerate presets and reload list
        crate::discovery::generate_presets_ini(
            &self.models_dir,
            &self.preset_path,
            &self.global_config,
        )?;
        self.presets = crate::discovery::discover_presets_from_ini(&self.preset_path);

        if let Some(ref preset_name) = current_preset_name {
            if let Some(idx) = self
                .presets
                .iter()
                .position(|(name, _)| name == preset_name)
            {
                self.preset_index = idx;
            } else if let Some(ref model_path) = current_model_path {
                self.preset_index = self
                    .presets
                    .iter()
                    .position(|(_, path)| path == model_path)
                    .unwrap_or(0);
            } else {
                self.preset_index = 0;
            }
        } else if let Some(ref model_path) = current_model_path {
            self.preset_index = self
                .presets
                .iter()
                .position(|(_, path)| path == model_path)
                .unwrap_or(0);
        } else {
            self.preset_index = 0;
        }

        self.rebuild_grouped_models();

        if let Some(ref model_path) = current_model_path
            && let Some(m_idx) = self
                .grouped_models
                .iter()
                .position(|m| m.model_path == *model_path)
        {
            self.selected_model_index = m_idx;
            let model = &mut self.grouped_models[m_idx];
            let v_pos = model
                .variants
                .iter()
                .position(|v| match v.variant {
                    ModelVariant::Base => saved_variant == "base",
                    ModelVariant::Draft => saved_variant == "draft",
                    ModelVariant::Vision => saved_variant == "vision",
                    ModelVariant::DraftVision => saved_variant == "draft-vision",
                })
                .unwrap_or(0);
            model.selected_variant_index = v_pos;
            if let Some(variant) = model.variants.get(v_pos)
                && let Some(p_idx) = variant.preset_index
            {
                self.preset_index = p_idx;
            }
            self.sync_models_list_state();
        }

        self.asset_cache_dirty = true;
        self.load_current_preset_settings(Some(target_path));
        self.finalize_post_save_router_sync();
        Ok(())
    }

    /// Resolves and returns the customized user settings for model deployment.
    #[must_use]
    pub fn get_user_settings(&self) -> UserSettings {
        let parse_float_opt = |s: &str| -> Option<f64> {
            let trimmed = s.trim();
            (!trimmed.is_empty())
                .then(|| trimmed.parse::<f64>().ok().filter(|v| v.is_finite()))
                .flatten()
        };
        let parse_int_opt = |s: &str| -> Option<i64> {
            let trimmed = s.trim();
            (!trimmed.is_empty())
                .then(|| trimmed.parse::<i64>().ok())
                .flatten()
        };
        let parse_usize_opt = |s: &str| -> Option<usize> {
            let trimmed = s.trim();
            (!trimmed.is_empty())
                .then(|| trimmed.parse::<usize>().ok())
                .flatten()
        };
        let non_empty = |s: &str| -> Option<String> {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        };

        let mmproj = self.mmproj_list.get(self.mmproj_index).cloned().flatten();
        let draft_model = self.draft_list.get(self.draft_index).cloned().flatten();
        let variant_key = Some(self.current_variant_key().to_owned());
        let use_draft =
            draft_model.is_some() || matches!(self.current_variant_key(), "draft" | "draft-vision");

        let override_params = crate::config::LlamaServerLongConfig {
            ctx_size: non_empty(&self.ctx_str).map(serde_json::Value::String),
            ngl: non_empty(&self.ngl).map(serde_json::Value::String),
            temp: parse_float_opt(&self.temp),
            top_p: parse_float_opt(&self.top_p),
            top_k: parse_int_opt(&self.top_k),
            min_p: parse_float_opt(&self.min_p),
            repeat_penalty: parse_float_opt(&self.repeat_penalty),
            repeat_last_n: parse_int_opt(&self.repeat_last_n),
            dry_multiplier: parse_float_opt(&self.dry_multiplier),
            dry_base: parse_float_opt(&self.dry_base),
            dry_allowed_length: parse_int_opt(&self.dry_allowed_length),
            dry_penalty_last_n: parse_int_opt(&self.dry_penalty_last_n),
            dry_sequence_breaker: non_empty(&self.dry_sequence_breaker),
            reasoning: non_empty(&self.reasoning),
            reasoning_format: non_empty(&self.reasoning_format),
            reasoning_budget: parse_int_opt(&self.reasoning_budget),
            reasoning_effort: non_empty(&self.reasoning_effort),
            reasoning_preserve: non_empty(&self.reasoning_preserve),
            spec_type: non_empty(&self.spec_type),
            spec_draft_n_max: parse_int_opt(&self.spec_draft_n_max),
            spec_draft_p_min: parse_float_opt(&self.spec_draft_p_min),
            spec_draft_n_ubatch: parse_usize_opt(&self.spec_draft_n_ubatch),
            spec_draft_sampling: non_empty(&self.spec_draft_sampling),
            n_cpu_moe: parse_usize_opt(&self.n_cpu_moe),
            moe_cache_mib: parse_usize_opt(&self.moe_cache_mib),
            mmproj_device: non_empty(&self.mmproj_device),
            ..Default::default()
        };

        UserSettings {
            ctx: self.ctx,
            ngl: self.ngl.clone(),
            mmproj,
            draft_model,
            draft_ngl: self.draft_ngl.clone(),
            model_alias: Some(self.current_effective_model_name()),
            use_draft,
            variant_key,
            total_layers: self.total_layers,
            clear_mmproj_device: self.mmproj_device.trim().is_empty()
                && !self.original_mmproj_device.trim().is_empty(),
            override_params,
        }
    }

    /// Collects all unsaved parameter configuration overrides in the dashboard as structured diff entries.
    #[must_use]
    #[allow(clippy::too_many_lines)]
    pub fn collect_unsaved_changes(&self) -> Vec<ConfigChangeEntry> {
        let mut changes = Vec::new();
        let push_diff =
            |changes: &mut Vec<ConfigChangeEntry>, label: &str, old: &str, new: &str| {
                if old != new {
                    changes.push(ConfigChangeEntry {
                        label: label.to_owned(),
                        old_val: old.to_owned(),
                        new_val: new.to_owned(),
                    });
                }
            };
        let push_omit_diff =
            |changes: &mut Vec<ConfigChangeEntry>, label: &str, old: &str, new: &str| {
                if old != new {
                    let old_disp = if old.is_empty() {
                        "Omit (Default)"
                    } else {
                        old
                    };
                    let new_disp = if new.is_empty() {
                        "Omit (Default)"
                    } else {
                        new
                    };
                    changes.push(ConfigChangeEntry {
                        label: label.to_owned(),
                        old_val: old_disp.to_owned(),
                        new_val: new_disp.to_owned(),
                    });
                }
            };
        let format_sidecar = |list: &[Option<PathBuf>], idx: usize| -> String {
            list.get(idx).and_then(|o| o.as_ref()).map_or_else(
                || "None (Disabled)".to_owned(),
                |p| {
                    p.file_name()
                        .map_or_else(|| "None".to_owned(), |n| n.to_string_lossy().into_owned())
                },
            )
        };

        // 0. Custom Name (all variant keys)
        let active_key = self.current_variant_key();
        let orig_active_custom = self
            .original_custom_names
            .get(active_key)
            .map_or("", String::as_str);
        let curr_active_custom = self.custom_names.get(active_key).map_or("", String::as_str);
        push_diff(
            &mut changes,
            "Custom Name",
            orig_active_custom,
            curr_active_custom,
        );
        if self.custom_names != self.original_custom_names {
            let mut extra_keys: Vec<&String> = self
                .custom_names
                .keys()
                .chain(self.original_custom_names.keys())
                .filter(|k| k.as_str() != active_key)
                .collect();
            extra_keys.sort();
            extra_keys.dedup();
            for k in extra_keys {
                let old_v = self.original_custom_names.get(k).map_or("", String::as_str);
                let new_v = self.custom_names.get(k).map_or("", String::as_str);
                if old_v != new_v {
                    changes.push(ConfigChangeEntry {
                        label: format!("Custom Name ({k})"),
                        old_val: old_v.to_owned(),
                        new_val: new_v.to_owned(),
                    });
                }
            }
        }

        // 1. Target Config File
        push_diff(
            &mut changes,
            "Target Config File",
            &self.original_config_file_name,
            &self.config_file_name,
        );
        // 2. Total Layers
        if self.total_layers != self.original_total_layers {
            changes.push(ConfigChangeEntry {
                label: "Total Layers".to_owned(),
                old_val: self.original_total_layers.map_or_default(|l| l.to_string()),
                new_val: self.total_layers.map_or_default(|l| l.to_string()),
            });
        }
        // 3. Variants
        push_diff(
            &mut changes,
            "Variants",
            &self.original_variants,
            &self.variants,
        );
        // 4. Hidden
        if self.hidden != self.original_hidden {
            changes.push(ConfigChangeEntry {
                label: "Hidden".to_owned(),
                old_val: self.original_hidden.to_string(),
                new_val: self.hidden.to_string(),
            });
        }
        // 5. Context Size
        if self.ctx_str != self.original_ctx_str {
            changes.push(ConfigChangeEntry {
                label: "Context Size".to_owned(),
                old_val: crate::config::format_ctx_display(&self.original_ctx_str),
                new_val: crate::config::format_ctx_display(&self.ctx_str),
            });
        }
        // 6. GPU Layers
        push_diff(&mut changes, "GPU Layers", &self.original_ngl, &self.ngl);
        // 7. MMProj (Vision)
        if self.mmproj_index != self.original_mmproj_index {
            changes.push(ConfigChangeEntry {
                label: "MMProj (Vision)".to_owned(),
                old_val: format_sidecar(&self.mmproj_list, self.original_mmproj_index),
                new_val: format_sidecar(&self.mmproj_list, self.mmproj_index),
            });
        }
        // 8. MMProj Device
        if self.mmproj_device != self.original_mmproj_device {
            let fmt_mmproj_device = |val: &str| -> String {
                if val.is_empty() {
                    "Inherit (Global)".to_owned()
                } else {
                    val.to_owned()
                }
            };
            changes.push(ConfigChangeEntry {
                label: "MMProj Device".to_owned(),
                old_val: fmt_mmproj_device(&self.original_mmproj_device),
                new_val: fmt_mmproj_device(&self.mmproj_device),
            });
        }
        // 9. N-CPU-MoE Layers
        push_diff(
            &mut changes,
            "N-CPU-MoE Layers",
            &self.original_n_cpu_moe,
            &self.n_cpu_moe,
        );
        // 10. MoE Cache (MiB)
        push_diff(
            &mut changes,
            "MoE Cache (MiB)",
            &self.original_moe_cache_mib,
            &self.moe_cache_mib,
        );
        // 11-16. Sampling params
        push_diff(&mut changes, "Temperature", &self.original_temp, &self.temp);
        push_diff(&mut changes, "Top P", &self.original_top_p, &self.top_p);
        push_diff(&mut changes, "Top K", &self.original_top_k, &self.top_k);
        push_diff(&mut changes, "Min P", &self.original_min_p, &self.min_p);
        push_diff(
            &mut changes,
            "Repeat Penalty",
            &self.original_repeat_penalty,
            &self.repeat_penalty,
        );
        push_diff(
            &mut changes,
            "Repeat Last N",
            &self.original_repeat_last_n,
            &self.repeat_last_n,
        );
        // 16-20. DRY params
        push_diff(
            &mut changes,
            "DRY Multiplier",
            &self.original_dry_multiplier,
            &self.dry_multiplier,
        );
        push_diff(
            &mut changes,
            "DRY Base",
            &self.original_dry_base,
            &self.dry_base,
        );
        push_diff(
            &mut changes,
            "DRY Allowed Length",
            &self.original_dry_allowed_length,
            &self.dry_allowed_length,
        );
        push_diff(
            &mut changes,
            "DRY Penalty Last N",
            &self.original_dry_penalty_last_n,
            &self.dry_penalty_last_n,
        );
        push_diff(
            &mut changes,
            "DRY Seq Breaker",
            &self.original_dry_sequence_breaker,
            &self.dry_sequence_breaker,
        );
        // 21-25. Reasoning params
        push_omit_diff(
            &mut changes,
            "Reasoning Format",
            &self.original_reasoning_format,
            &self.reasoning_format,
        );
        push_omit_diff(
            &mut changes,
            "Reasoning Mode",
            &self.original_reasoning,
            &self.reasoning,
        );
        push_diff(
            &mut changes,
            "Reasoning Budget",
            &self.original_reasoning_budget,
            &self.reasoning_budget,
        );
        push_omit_diff(
            &mut changes,
            "Reasoning Effort",
            &self.original_reasoning_effort,
            &self.reasoning_effort,
        );
        push_omit_diff(
            &mut changes,
            "Reasoning Preserve",
            &self.original_reasoning_preserve,
            &self.reasoning_preserve,
        );
        // 26-32. Draft & Speculative params
        if self.draft_index != self.original_draft_index {
            changes.push(ConfigChangeEntry {
                label: "Draft Model".to_owned(),
                old_val: format_sidecar(&self.draft_list, self.original_draft_index),
                new_val: format_sidecar(&self.draft_list, self.draft_index),
            });
        }
        push_diff(
            &mut changes,
            "Draft GPU Layers",
            &self.original_draft_ngl,
            &self.draft_ngl,
        );
        push_omit_diff(
            &mut changes,
            "Speculative Type",
            &self.original_spec_type,
            &self.spec_type,
        );
        push_diff(
            &mut changes,
            "Spec Draft N Max",
            &self.original_spec_draft_n_max,
            &self.spec_draft_n_max,
        );
        push_diff(
            &mut changes,
            "Spec Draft P Min",
            &self.original_spec_draft_p_min,
            &self.spec_draft_p_min,
        );
        push_diff(
            &mut changes,
            "Spec Draft N Ubatch",
            &self.original_spec_draft_n_ubatch,
            &self.spec_draft_n_ubatch,
        );
        push_omit_diff(
            &mut changes,
            "Spec Draft Sampling",
            &self.original_spec_draft_sampling,
            &self.spec_draft_sampling,
        );

        changes
    }

    /// Checks if there are unsaved parameter configuration overrides in the dashboard.
    #[must_use]
    pub fn has_unsaved_changes(&self) -> bool {
        !self.collect_unsaved_changes().is_empty()
    }

    /// Periodically scans the models directory in the background and invalidates/updates presets when file changes settle.
    pub fn check_models_dir_changes(&mut self) {
        if self.models_dir_changed_dirty && !self.has_unsaved_changes() {
            self.models_dir_changed_dirty = false;
            let _ = self.regenerate_and_reload_presets();
        }

        let mut watcher = ModelsDirWatcher {
            last_state: self.last_models_dir_state.clone(),
            last_stable_state: self.last_stable_models_dir_state.clone(),
        };

        match watcher.poll(&self.models_dir) {
            ModelsDirPollResult::Invalid => {
                self.models_dir_invalid = true;
            }
            ModelsDirPollResult::Changed(new_state) => {
                self.models_dir_invalid = false;
                if self.has_unsaved_changes() {
                    self.models_dir_changed_dirty = true;
                }
                let _ = self.regenerate_and_reload_presets();
                self.last_stable_models_dir_state = Some(new_state);
            }
            ModelsDirPollResult::Settling | ModelsDirPollResult::Unchanged => {
                self.models_dir_invalid = false;
            }
        }
        self.last_models_dir_state = watcher.last_state;
    }
    /// Handles models directory changes detected by the background watcher.
    pub fn handle_models_dir_changed(&mut self, new_state: ModelsDirState) {
        self.models_dir_invalid = false;
        self.asset_cache_dirty = true;
        if self.has_unsaved_changes() {
            self.models_dir_changed_dirty = true;
        } else {
            let _ = self.regenerate_and_reload_presets();
        }
        self.last_stable_models_dir_state = Some(new_state.clone());
        self.last_models_dir_state = Some(new_state);
    }

    /// Handles invalid models directory state detected by the background watcher.
    pub const fn handle_models_dir_invalid(&mut self) {
        self.models_dir_invalid = true;
    }

    /// Regenerates the presets INI file and reloads the active list of presets into TUI memory.
    #[allow(clippy::missing_errors_doc)]
    pub fn regenerate_and_reload_presets(&mut self) -> Result<(), std::io::Error> {
        self.asset_cache_dirty = true;
        let current_preset_name = self
            .presets
            .get(self.preset_index)
            .map(|(name, _)| name.clone());

        crate::discovery::generate_presets_ini(
            &self.models_dir,
            &self.preset_path,
            &self.global_config,
        )?;

        let new_presets = crate::discovery::discover_presets_from_ini(&self.preset_path);
        self.presets = new_presets;

        let mut should_reload = true;
        if let Some(ref name) = current_preset_name {
            if let Some(pos) = self.presets.iter().position(|(p_name, _)| p_name == name) {
                self.preset_index = pos;
                if self.has_unsaved_changes() {
                    should_reload = false;
                }
            } else {
                self.preset_index = 0;
            }
        } else {
            self.preset_index = 0;
        }

        self.rebuild_grouped_models();

        if should_reload {
            self.load_current_preset_settings(None);
        }

        if self.is_router_mode && self.active_server.is_some() {
            self.router_sync_state = super::RouterSyncState::NeedsRestart;
        }

        Ok(())
    }
}

fn update_float_setting(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    val_str: &str,
) {
    if !val_str.is_empty()
        && let Ok(f) = val_str.parse::<f64>()
        && let Some(num) = serde_json::Number::from_f64(f)
    {
        obj.insert(key.to_owned(), serde_json::Value::Number(num));
        return;
    }
    obj.remove(key);
}

fn update_int_setting(
    obj: &mut serde_json::Map<String, serde_json::Value>,
    key: &str,
    val_str: &str,
) {
    if !val_str.is_empty()
        && let Ok(i) = val_str.parse::<i64>()
    {
        obj.insert(key.to_owned(), serde_json::Value::Number(i.into()));
        return;
    }
    obj.remove(key);
}
