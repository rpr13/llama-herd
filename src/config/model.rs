//! Strongly typed data structures for model TOML sidecar configurations.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

fn deserialize_opt_string_flexible<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct OptStringVisitor;

    impl<'de> serde::de::Visitor<'de> for OptStringVisitor {
        type Value = Option<String>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a string, boolean, integer, finite float, or null")
        }

        fn visit_none<E>(self) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(None)
        }

        fn visit_unit<E>(self) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(None)
        }

        fn visit_some<D2>(self, deserializer: D2) -> Result<Self::Value, D2::Error>
        where
            D2: serde::Deserializer<'de>,
        {
            deserialize_opt_string_flexible(deserializer)
        }

        fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(Some(v.to_owned()))
        }

        fn visit_string<E>(self, v: String) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(Some(v))
        }

        fn visit_bool<E>(self, v: bool) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(Some(if v {
                "true".to_owned()
            } else {
                "false".to_owned()
            }))
        }

        fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(Some(v.to_string()))
        }

        fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            Ok(Some(v.to_string()))
        }

        fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
        where
            E: serde::de::Error,
        {
            if v.is_finite() {
                Ok(Some(v.to_string()))
            } else {
                Err(E::custom("non-finite float cannot be converted to string"))
            }
        }
    }

    deserializer.deserialize_any(OptStringVisitor)
}

/// Strongly-typed configuration parsed from a model's TOML sidecar.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ModelTomlConfig {
    /// Settings specific to `llama-herd` orchestration.
    #[serde(
        rename = "llama-herd",
        default,
        skip_serializing_if = "LlamaHerdConfig::is_empty"
    )]
    pub llama_herd: LlamaHerdConfig,

    /// Common `llama-server` runtime options.
    #[serde(
        rename = "llama-server-long",
        default,
        skip_serializing_if = "LlamaServerLongConfig::is_empty"
    )]
    pub llama_server: LlamaServerLongConfig,

    /// Any additional custom or root passthrough options.
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

/// Settings specific to `llama-herd` orchestration and variant management.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LlamaHerdConfig {
    /// Shorthand or per-variant custom display name(s).
    #[serde(rename = "custom-name", skip_serializing_if = "Option::is_none")]
    pub custom_name: Option<serde_json::Value>,

    /// Dictionary of custom display names keyed by variant name.
    #[serde(rename = "custom-names", skip_serializing_if = "Option::is_none")]
    pub custom_names: Option<HashMap<String, String>>,

    /// Variants configuration (e.g. "all", or `["base", "vision"]`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variants: Option<serde_json::Value>,

    /// Granular parameter overrides per variant.
    #[serde(rename = "variant-overrides", skip_serializing_if = "Option::is_none")]
    pub variant_overrides: Option<HashMap<String, VariantOverrideConfig>>,

    /// Whether this model should be hidden from default listings.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,

    /// Alias for `hidden`.
    #[serde(rename = "is-hidden", skip_serializing_if = "Option::is_none")]
    pub is_hidden: Option<bool>,

    /// Whether this model is a draft model.
    #[serde(rename = "is-draft", skip_serializing_if = "Option::is_none")]
    pub is_draft: Option<bool>,

    /// Whether this model is only used as a draft.
    #[serde(rename = "is-draft-only", skip_serializing_if = "Option::is_none")]
    pub is_draft_only: Option<bool>,

    /// Optional model alias / display name.
    #[serde(
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub alias: Option<String>,

    /// Total number of model layers.
    #[serde(rename = "total-layers", skip_serializing_if = "Option::is_none")]
    pub total_layers: Option<usize>,

    /// Path to vision multimodal projector (`mmproj`).
    #[serde(
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub mmproj: Option<String>,

    /// Path to speculative draft model.
    #[serde(
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub draft: Option<String>,

    /// GPU offload layer count for the draft model.
    #[serde(
        rename = "draft-ngl",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub draft_ngl: Option<String>,

    /// Passthrough for other herd-specific keys.
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

impl LlamaHerdConfig {
    /// Returns true if all fields are empty/unset.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.custom_name.is_none()
            && self.custom_names.is_none()
            && self.variants.is_none()
            && self.variant_overrides.is_none()
            && self.hidden.is_none()
            && self.is_hidden.is_none()
            && self.is_draft.is_none()
            && self.is_draft_only.is_none()
            && self.alias.is_none()
            && self.total_layers.is_none()
            && self.mmproj.is_none()
            && self.draft.is_none()
            && self.draft_ngl.is_none()
            && self.extra.is_empty()
    }
}

/// Granular overrides for a specific model variant.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VariantOverrideConfig {
    /// Custom display name for this specific variant.
    #[serde(
        rename = "custom-name",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub custom_name: Option<String>,

    /// Specific draft model for this variant.
    #[serde(
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub draft: Option<String>,

    /// GPU offload layer count for the draft model in this variant.
    #[serde(
        rename = "draft-ngl",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub draft_ngl: Option<String>,

    /// Specific multimodal projector for this variant.
    #[serde(
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub mmproj: Option<String>,

    /// Device identifier override for offloading the multimodal projector (`mmproj`) in this variant.
    #[serde(
        rename = "mmproj-device",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub mmproj_device: Option<String>,

    /// Whether this specific variant is hidden.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<bool>,

    /// Context size override for this variant (e.g. `"64k"` or `"8192"`).
    #[serde(
        rename = "ctx-size",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub ctx_size: Option<String>,

    /// GPU offload layer specification override for this variant.
    #[serde(
        default,
        alias = "n-gpu-layers",
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub ngl: Option<String>,

    /// Sampling temperature override for this variant.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp: Option<f64>,

    /// Top-P sampling threshold override for this variant.
    #[serde(rename = "top-p", skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f64>,

    /// Top-K sampling limit override for this variant.
    #[serde(rename = "top-k", skip_serializing_if = "Option::is_none")]
    pub top_k: Option<i64>,

    /// Passthrough for other variant override keys.
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

/// Common `llama-server` runtime options stored under `[llama-server-long]`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LlamaServerLongConfig {
    /// Context size in tokens (string like "128k" or integer).
    #[serde(rename = "ctx-size", skip_serializing_if = "Option::is_none")]
    pub ctx_size: Option<serde_json::Value>,

    /// GPU offload layer specification.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ngl: Option<serde_json::Value>,

    /// Alternative key for `ngl`.
    #[serde(rename = "n-gpu-layers", skip_serializing_if = "Option::is_none")]
    pub n_gpu_layers: Option<serde_json::Value>,

    /// Sampling temperature.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temp: Option<f64>,

    /// Top-P sampling threshold.
    #[serde(rename = "top-p", skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f64>,

    /// Top-K sampling limit.
    #[serde(rename = "top-k", skip_serializing_if = "Option::is_none")]
    pub top_k: Option<i64>,

    /// Min-P sampling threshold.
    #[serde(rename = "min-p", skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f64>,

    /// Repetition penalty factor.
    #[serde(rename = "repeat-penalty", skip_serializing_if = "Option::is_none")]
    pub repeat_penalty: Option<f64>,

    /// Repetition penalty context window in tokens.
    #[serde(rename = "repeat-last-n", skip_serializing_if = "Option::is_none")]
    pub repeat_last_n: Option<i64>,

    /// DRY repetition penalty multiplier.
    #[serde(rename = "dry-multiplier", skip_serializing_if = "Option::is_none")]
    pub dry_multiplier: Option<f64>,

    /// DRY repetition penalty base.
    #[serde(rename = "dry-base", skip_serializing_if = "Option::is_none")]
    pub dry_base: Option<f64>,

    /// DRY allowed sequence length before penalty applies.
    #[serde(rename = "dry-allowed-length", skip_serializing_if = "Option::is_none")]
    pub dry_allowed_length: Option<i64>,

    /// DRY penalty token window count.
    #[serde(rename = "dry-penalty-last-n", skip_serializing_if = "Option::is_none")]
    pub dry_penalty_last_n: Option<i64>,

    /// Sequence breaker characters for DRY sampling.
    #[serde(
        rename = "dry-sequence-breaker",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub dry_sequence_breaker: Option<String>,

    /// Reasoning / Thinking toggle or mode.
    #[serde(
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning: Option<String>,

    /// Reasoning format parser (e.g. "deepseek", "chatml").
    #[serde(
        rename = "reasoning-format",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning_format: Option<String>,

    /// Token budget for reasoning/thinking.
    #[serde(rename = "reasoning-budget", skip_serializing_if = "Option::is_none")]
    pub reasoning_budget: Option<i64>,

    /// Effort level for reasoning models.
    #[serde(
        rename = "reasoning-effort",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning_effort: Option<String>,

    /// Preserve reasoning content in output message.
    #[serde(
        rename = "reasoning-preserve",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub reasoning_preserve: Option<String>,

    /// Speculative decoding algorithm type.
    #[serde(
        rename = "spec-type",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub spec_type: Option<String>,

    /// Maximum speculative draft tokens (`spec-draft-n-max`).
    #[serde(rename = "spec-draft-n-max", skip_serializing_if = "Option::is_none")]
    pub spec_draft_n_max: Option<i64>,

    /// Maximum speculative draft tokens (legacy `spec-draft-max`).
    #[serde(rename = "spec-draft-max", skip_serializing_if = "Option::is_none")]
    pub spec_draft_max: Option<i64>,

    /// Minimum probability threshold for accepting speculative tokens.
    #[serde(rename = "spec-draft-p-min", skip_serializing_if = "Option::is_none")]
    pub spec_draft_p_min: Option<f64>,

    /// Micro-batch size for speculative draft verification.
    #[serde(
        rename = "spec-draft-n-ubatch",
        skip_serializing_if = "Option::is_none"
    )]
    pub spec_draft_n_ubatch: Option<usize>,

    /// Draft sampling policy.
    #[serde(
        rename = "spec-draft-sampling",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub spec_draft_sampling: Option<String>,

    /// CPU-offloaded `MoE` layer count.
    #[serde(rename = "n-cpu-moe", skip_serializing_if = "Option::is_none")]
    pub n_cpu_moe: Option<usize>,

    /// `MoE` weights cache size in MiB.
    #[serde(rename = "moe-cache-mib", skip_serializing_if = "Option::is_none")]
    pub moe_cache_mib: Option<usize>,

    /// Device identifier for offloading the multimodal projector (`mmproj`) (e.g. `"CUDA1"`, `"none"`).
    #[serde(
        rename = "mmproj-device",
        default,
        deserialize_with = "deserialize_opt_string_flexible",
        skip_serializing_if = "Option::is_none"
    )]
    pub mmproj_device: Option<String>,

    /// Additional passthrough parameters under `[llama-server-long]`.
    #[serde(flatten)]
    pub extra: HashMap<String, serde_json::Value>,
}

impl LlamaServerLongConfig {
    /// Returns true if all fields are empty/unset.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ctx_size.is_none()
            && self.ngl.is_none()
            && self.n_gpu_layers.is_none()
            && self.temp.is_none()
            && self.top_p.is_none()
            && self.top_k.is_none()
            && self.min_p.is_none()
            && self.repeat_penalty.is_none()
            && self.repeat_last_n.is_none()
            && self.dry_multiplier.is_none()
            && self.dry_base.is_none()
            && self.dry_allowed_length.is_none()
            && self.dry_penalty_last_n.is_none()
            && self.dry_sequence_breaker.is_none()
            && self.reasoning.is_none()
            && self.reasoning_format.is_none()
            && self.reasoning_budget.is_none()
            && self.reasoning_effort.is_none()
            && self.reasoning_preserve.is_none()
            && self.spec_type.is_none()
            && self.spec_draft_n_max.is_none()
            && self.spec_draft_max.is_none()
            && self.spec_draft_p_min.is_none()
            && self.spec_draft_n_ubatch.is_none()
            && self.spec_draft_sampling.is_none()
            && self.n_cpu_moe.is_none()
            && self.moe_cache_mib.is_none()
            && self.mmproj_device.is_none()
            && self.extra.is_empty()
    }
}

impl ModelTomlConfig {
    /// Parses a strongly typed model configuration from a TOML string.
    ///
    /// # Errors
    ///
    /// Returns a deserialization error if the string is not valid TOML.
    pub fn from_toml_str(s: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(s)
    }

    /// Serializes this configuration to a formatted TOML string.
    ///
    /// # Errors
    ///
    /// Returns a serialization error if the structure cannot be serialized to TOML.
    pub fn to_toml_string(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }

    /// Converts this structure to a dynamic JSON Map for backward compatibility.
    ///
    /// # Errors
    ///
    /// Returns an error if conversion fails.
    pub fn to_json_map(&self) -> Result<HashMap<String, serde_json::Value>, serde_json::Error> {
        let val = serde_json::to_value(self)?;
        if let serde_json::Value::Object(map) = val {
            Ok(map.into_iter().collect())
        } else {
            Ok(HashMap::new())
        }
    }

    /// Creates a strongly typed `ModelTomlConfig` from a dynamic JSON Map.
    ///
    /// # Errors
    ///
    /// Returns an error if deserialization from JSON value fails.
    pub fn from_json_map(
        map: &HashMap<String, serde_json::Value>,
    ) -> Result<Self, serde_json::Error> {
        let val =
            serde_json::Value::Object(map.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        serde_json::from_value(val)
    }

    /// Resolves the effective custom display name for a specific variant.
    #[must_use]
    pub fn get_custom_name_for_variant(&self, variant: &str) -> Option<&str> {
        if let Some(ref overrides) = self.llama_herd.variant_overrides
            && let Some(v_override) = overrides.get(variant)
            && let Some(ref name) = v_override.custom_name
            && !name.trim().is_empty()
        {
            return Some(name.trim());
        }

        if let Some(ref custom_names) = self.llama_herd.custom_names
            && let Some(name) = custom_names.get(variant)
            && !name.trim().is_empty()
        {
            return Some(name.trim());
        }

        if let Some(ref custom_name) = self.llama_herd.custom_name {
            if let Some(obj) = custom_name.as_object() {
                if let Some(val) = obj.get(variant).and_then(serde_json::Value::as_str)
                    && !val.trim().is_empty()
                {
                    return Some(val.trim());
                }
            } else if let Some(val) = custom_name.as_str()
                && !val.trim().is_empty()
            {
                return Some(val.trim());
            }
        }

        None
    }

    /// Checks if the model or variant is marked as hidden.
    #[must_use]
    pub fn is_hidden(&self) -> bool {
        self.llama_herd.hidden == Some(true)
            || self.llama_herd.is_hidden == Some(true)
            || self
                .extra
                .get("hidden")
                .and_then(serde_json::Value::as_bool)
                == Some(true)
            || self
                .extra
                .get("is-hidden")
                .and_then(serde_json::Value::as_bool)
                == Some(true)
    }
}

/// Loads a model configuration into a strongly-typed `ModelTomlConfig`,
/// returning a default instance along with an optional error status message on failure.
#[must_use]
pub fn load_model_toml_with_status(path: &Path) -> (ModelTomlConfig, Option<String>) {
    let contents = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            return (
                ModelTomlConfig::default(),
                Some(format!("Failed to read {}: {e}", path.display())),
            );
        }
    };

    match ModelTomlConfig::from_toml_str(&contents) {
        Ok(cfg) => (cfg, None),
        Err(e) => (
            ModelTomlConfig::default(),
            Some(format!("Failed to parse {}: {e}", path.display())),
        ),
    }
}
