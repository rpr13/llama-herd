use super::AppState;
use std::path::PathBuf;

/// Represents the variant type of a model preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ModelVariant {
    /// Base model without draft or vision projector.
    Base,
    /// Speculative decoding draft model.
    Draft,
    /// Multimodal vision projector model.
    Vision,
    /// Speculative draft model and multimodal vision projector.
    DraftVision,
}

impl ModelVariant {
    /// Returns the short badge label for the model variant.
    #[must_use]
    #[allow(clippy::trivially_copy_pass_by_ref)]
    pub const fn badge_label(&self) -> &'static str {
        match self {
            Self::Base => "B",
            Self::Draft => "D",
            Self::Vision => "V",
            Self::DraftVision => "DV",
        }
    }

    /// Detects the model variant category from a preset name string.
    #[must_use]
    pub fn from_name(name: &str) -> Self {
        if name.contains("-draft-vision") {
            Self::DraftVision
        } else if name.contains("-draft-") || name.ends_with("-draft") {
            Self::Draft
        } else if name.contains("-vision-") || name.ends_with("-vision") {
            Self::Vision
        } else {
            Self::Base
        }
    }
}

/// A specific preset variant item associated with a base model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelVariantItem {
    /// The variant category of this preset.
    pub variant: ModelVariant,
    /// The preset name.
    pub preset_name: String,
    /// Index of this preset in the underlying `presets` list, or `None` when hidden and excluded from router `presets`.
    pub preset_index: Option<usize>,
}

/// A grouped model entry consolidating multiple preset variants of the same model file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupedModel {
    /// Clean display base name of the model.
    pub base_name: String,
    /// Path to the underlying model GGUF file.
    pub model_path: PathBuf,
    /// List of available preset variants for this model.
    pub variants: Vec<ModelVariantItem>,
    /// Index of the currently active variant in the `variants` list.
    pub selected_variant_index: usize,
    /// Flag indicating whether this model is marked hidden in its configuration.
    pub is_hidden: bool,
}

impl AppState {
    /// Synchronizes `models_list_state` selection with `selected_model_index` and `grouped_models`.
    pub fn sync_models_list_state(&mut self) {
        if self.grouped_models.is_empty() {
            self.selected_model_index = 0;
            self.models_list_state.select(None);
        } else {
            self.selected_model_index =
                self.selected_model_index.min(self.grouped_models.len() - 1);
            self.models_list_state
                .select(Some(self.selected_model_index));
        }
    }

    /// Rebuilds the grouped models data structure from self.presets and the preset INI configuration.
    #[allow(clippy::too_many_lines)]
    pub fn rebuild_grouped_models(&mut self) {
        if self.presets.is_empty() && !self.show_hidden {
            self.grouped_models.clear();
            self.sync_models_list_state();
            return;
        }

        let ini_content = std::fs::read_to_string(&self.preset_path).ok();
        let ini_sections = ini_content
            .as_deref()
            .map(crate::config::parse_settings_ini);

        let mut grouped: Vec<GroupedModel> = Vec::new();

        for (preset_index, (preset_name, model_path)) in self.presets.iter().enumerate() {
            if !self.show_hidden {
                let assets = crate::discovery::discover_assets(model_path, &self.models_dir);
                if crate::discovery::is_model_hidden(&assets.config) {
                    continue;
                }
            }

            let variant = if let Some(sec) = ini_sections.as_ref().and_then(|s| s.get(preset_name))
            {
                let has_draft = sec
                    .get("model-draft")
                    .is_some_and(|v| !v.trim().is_empty() && v != "none" && v != "false")
                    || sec
                        .get("draft-model")
                        .is_some_and(|v| !v.trim().is_empty() && v != "none" && v != "false");
                let has_mmproj = sec
                    .get("mmproj")
                    .is_some_and(|v| !v.trim().is_empty() && v != "none" && v != "false");
                match (has_draft, has_mmproj) {
                    (true, true) => ModelVariant::DraftVision,
                    (true, false) => ModelVariant::Draft,
                    (false, true) => ModelVariant::Vision,
                    (false, false) => ModelVariant::from_name(preset_name),
                }
            } else {
                ModelVariant::from_name(preset_name)
            };

            let item = ModelVariantItem {
                variant,
                preset_name: preset_name.clone(),
                preset_index: Some(preset_index),
            };

            if let Some(existing) = grouped.iter_mut().find(|g| g.model_path == *model_path) {
                existing.variants.push(item);
            } else {
                grouped.push(GroupedModel {
                    base_name: crate::discovery::clean_model_id(model_path),
                    model_path: model_path.clone(),
                    variants: vec![item],
                    selected_variant_index: 0,
                    is_hidden: false,
                });
            }
        }

        if self.show_hidden {
            let hidden_presets = crate::discovery::discover_hidden_presets(&self.models_dir);
            for (name, path) in hidden_presets {
                if let Some(existing) = grouped.iter_mut().find(|g| {
                    g.model_path.file_name() == path.file_name()
                        || g.base_name == crate::discovery::clean_model_id(&path)
                }) {
                    existing.is_hidden = true;
                } else {
                    let matching_idx = self.presets.iter().position(|(_, p)| {
                        p == &path
                            || p.file_name() == path.file_name()
                            || crate::discovery::clean_model_id(p)
                                == crate::discovery::clean_model_id(&path)
                    });
                    let item = ModelVariantItem {
                        variant: ModelVariant::Base,
                        preset_name: name,
                        preset_index: matching_idx,
                    };
                    grouped.push(GroupedModel {
                        base_name: crate::discovery::clean_model_id(&path),
                        model_path: path,
                        variants: vec![item],
                        selected_variant_index: 0,
                        is_hidden: true,
                    });
                }
            }
        }

        for g in &mut grouped {
            g.variants.sort_by_key(|v| v.variant);
        }

        // Preserve previous selected_variant_index for models if possible
        for g in &mut grouped {
            if let Some(prev) = self
                .grouped_models
                .iter()
                .find(|p| p.model_path == g.model_path)
                && prev.selected_variant_index < g.variants.len()
            {
                g.selected_variant_index = prev.selected_variant_index;
            }
        }

        let mut matched = false;
        for (m_idx, model) in grouped.iter_mut().enumerate() {
            if let Some(v_idx) = model
                .variants
                .iter()
                .position(|v| v.preset_index == Some(self.preset_index))
            {
                self.selected_model_index = m_idx;
                model.selected_variant_index = v_idx;
                matched = true;
                break;
            }
        }

        if !matched && !grouped.is_empty() {
            self.selected_model_index = 0;
            grouped[0].selected_variant_index = 0;
            if let Some(first_idx) = grouped[0].variants.first().and_then(|v| v.preset_index) {
                self.preset_index = first_idx;
            }
        }

        if grouped.is_empty() {
            self.selected_model_index = 0;
            self.preset_index = 0;
        } else {
            self.selected_model_index = self.selected_model_index.min(grouped.len() - 1);
            let model = &mut grouped[self.selected_model_index];
            if !model.variants.is_empty() {
                model.selected_variant_index = model
                    .selected_variant_index
                    .min(model.variants.len().saturating_sub(1));
            }
        }

        self.grouped_models = grouped;
        self.sync_models_list_state();
    }

    /// Toggles the visibility of hidden models in the dashboard left panel.
    pub fn toggle_show_hidden(&mut self) {
        self.show_hidden = !self.show_hidden;
        self.rebuild_grouped_models();
        if !self.grouped_models.is_empty() {
            self.sync_models_list_state();
            self.load_current_preset_settings(None);
        }
    }

    /// Cycles to the next variant for the currently selected model, wrapping around.
    pub fn cycle_variant_next(&mut self) {
        if self.grouped_models.is_empty() {
            self.sync_models_list_state();
            return;
        }
        if self.selected_model_index >= self.grouped_models.len() {
            self.selected_model_index = 0;
        }
        self.sync_models_list_state();
        let model = &mut self.grouped_models[self.selected_model_index];
        if model.variants.is_empty() {
            return;
        }
        model.selected_variant_index = (model.selected_variant_index + 1) % model.variants.len();
        if let Some(new_preset_index) = model.variants[model.selected_variant_index].preset_index {
            self.preset_index = new_preset_index;
        }
        self.load_current_preset_settings(None);
    }

    /// Cycles to the previous variant for the currently selected model, wrapping around.
    pub fn cycle_variant_prev(&mut self) {
        if self.grouped_models.is_empty() {
            self.sync_models_list_state();
            return;
        }
        if self.selected_model_index >= self.grouped_models.len() {
            self.selected_model_index = 0;
        }
        self.sync_models_list_state();
        let model = &mut self.grouped_models[self.selected_model_index];
        if model.variants.is_empty() {
            return;
        }
        model.selected_variant_index = if model.selected_variant_index == 0 {
            model.variants.len().saturating_sub(1)
        } else {
            model.selected_variant_index - 1
        };
        if let Some(new_preset_index) = model.variants[model.selected_variant_index].preset_index {
            self.preset_index = new_preset_index;
        }
        self.load_current_preset_settings(None);
    }

    /// Selects a grouped model by index and updates the active preset to its selected variant.
    pub fn select_model(&mut self, model_idx: usize) {
        if self.grouped_models.is_empty() {
            self.sync_models_list_state();
            return;
        }
        self.selected_model_index = model_idx.min(self.grouped_models.len() - 1);
        self.sync_models_list_state();
        let model = &mut self.grouped_models[self.selected_model_index];
        if model.variants.is_empty() {
            return;
        }
        if model.selected_variant_index >= model.variants.len() {
            model.selected_variant_index = 0;
        }
        if let Some(new_preset_index) = model.variants[model.selected_variant_index].preset_index {
            self.preset_index = new_preset_index;
        }
        self.load_current_preset_settings(None);
    }

    /// Returns the variant key string corresponding to the currently active variant.
    #[must_use]
    pub fn current_variant_key(&self) -> &'static str {
        let Some(model) = self.grouped_models.get(self.selected_model_index) else {
            return "base";
        };
        let Some(variant_item) = model.variants.get(model.selected_variant_index) else {
            return "base";
        };
        match variant_item.variant {
            ModelVariant::Base => "base",
            ModelVariant::Draft => "draft",
            ModelVariant::Vision => "vision",
            ModelVariant::DraftVision => "draft-vision",
        }
    }

    /// Returns the custom display name for the currently active variant, or an empty string if unset.
    #[must_use]
    pub fn current_custom_name(&self) -> &str {
        let key = self.current_variant_key();
        self.custom_names.get(key).map_or("", |s| s.as_str())
    }

    /// Returns the auto-generated preset name for the currently selected model variant based on clean model ID and variant suffixes.
    #[must_use]
    pub fn current_auto_preset_name(&self) -> String {
        let active_variant_item = self
            .grouped_models
            .get(self.selected_model_index)
            .and_then(|m| m.variants.get(m.selected_variant_index));
        let active_variant = active_variant_item.map_or(ModelVariant::Base, |v| v.variant);
        let clean_name = if let Some(m) = self.grouped_models.get(self.selected_model_index) {
            if let Some(p_idx) = active_variant_item.and_then(|v| v.preset_index)
                && let Some((_, path)) = self.presets.get(p_idx)
            {
                crate::discovery::clean_model_id(path)
            } else {
                m.base_name.clone()
            }
        } else if let Some((_, path)) = self.presets.get(self.preset_index) {
            crate::discovery::clean_model_id(path)
        } else {
            "None".to_owned()
        };

        match active_variant {
            ModelVariant::Base => clean_name,
            ModelVariant::Draft => crate::discovery::insert_variant_suffix(&clean_name, "draft"),
            ModelVariant::Vision => crate::discovery::insert_variant_suffix(&clean_name, "vision"),
            ModelVariant::DraftVision => {
                crate::discovery::insert_variant_suffix(&clean_name, "draft-vision")
            }
        }
    }

    /// Returns the effective model name: the custom name if set/non-empty, otherwise the auto-generated preset name.
    #[must_use]
    pub fn current_effective_model_name(&self) -> String {
        let custom = self.current_custom_name().trim();
        if !custom.is_empty() {
            return custom.to_owned();
        }
        self.current_auto_preset_name()
    }

    /// Sets or removes the custom display name for the currently active variant.
    #[allow(clippy::needless_pass_by_value)]
    pub fn set_current_custom_name(&mut self, val: String) {
        let key = self.current_variant_key().to_owned();
        let trimmed = val.trim().to_owned();
        if trimmed.is_empty() {
            self.custom_names.remove(&key);
        } else {
            self.custom_names.insert(key, trimmed);
        }
    }
}
