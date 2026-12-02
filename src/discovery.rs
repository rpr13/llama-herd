pub use crate::config::discover_assets;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static MODEL_ID_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"([b-zB-Z])(\d+)([a-zA-Z])").expect("Static regex is valid")
});
static E_SIZE_HYPHEN_RE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"(?i)\b(e)-(2|4)(b)\b").expect("Static regex is valid"));
static MULTIPLE_DASHES_RE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"-+").expect("Static regex is valid"));
static VARIANT_SUFFIX_RE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"-([a-zA-Z0-9_]+)$").expect("Static regex is valid"));
static SIZE_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)(^|[-._\s])(e[24]b|\d+(?:\.\d+)?(?:x\d+)?[bm])($|[-._\s])")
        .expect("Static regex is valid")
});
static QUANT_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(
        r"(?i)(^|[-._\s])((?:ud[-_])?(?:i?q\d+(?:_[0-9k]+(?:_(?:[sml]|xs|xxs|xl))?|_[a-z]{1,3}|k[sml]?)|tq[12]_0|mxfp4(?:_moe)?|nvfp4|f8_e4m3|fp8|f16|fp16|bf16|f32|fp32))($|[-._\s])",
    )
    .expect("Static regex is valid")
});
static SHARD_RE: LazyLock<regex::Regex> = LazyLock::new(|| {
    regex::Regex::new(r"(?i)-(\d{5})-of-(\d{5})\.gguf$").expect("Static regex is valid")
});
static SPLIT_RE: LazyLock<regex::Regex> =
    LazyLock::new(|| regex::Regex::new(r"[-._\s]+").expect("Static regex is valid"));

fn strip_delimiter_tokens(input: &str, re: &regex::Regex) -> String {
    let mut current = input.to_owned();
    loop {
        let next = re.replace_all(&current, "${1} ${3}").into_owned();
        if next == current {
            return next;
        }
        current = next;
    }
}

/// Checks if a GGUF filename is a secondary split shard (e.g. `model-00002-of-00005.gguf`),
/// keeping the primary shard (`-00001-of-...`).
#[must_use]
pub fn is_secondary_gguf_shard(filename: &str) -> bool {
    SHARD_RE
        .captures(filename)
        .and_then(|caps| caps.get(1))
        .and_then(|m| m.as_str().parse::<u32>().ok())
        .is_some_and(|idx| idx > 1)
}

/// Normalizes a model path stem into a standard clean model ID string.
#[must_use]
pub fn clean_model_id(path: &Path) -> String {
    let stem = if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf"))
    {
        path.file_stem().and_then(|s| s.to_str()).unwrap_or("")
    } else {
        path.file_stem().and_then(|s| s.to_str()).unwrap_or("")
    };
    let with_hyphens = stem.replace('.', "-");

    let formatted = MODEL_ID_RE.replace_all(&with_hyphens, |caps: &regex::Captures| {
        let p1 = &caps[1];
        let p2 = &caps[2];
        let p3 = &caps[3];
        if p1.eq_ignore_ascii_case("e") && (p2 == "2" || p2 == "4") && p3.eq_ignore_ascii_case("b")
        {
            format!("{p1}{p2}{p3}")
        } else {
            format!("{p1}-{p2}{p3}")
        }
    });
    let normalized = E_SIZE_HYPHEN_RE.replace_all(&formatted, "$1$2$3");
    MULTIPLE_DASHES_RE
        .replace_all(&normalized, "-")
        .into_owned()
}

/// Inserts a suffix (like 'vision' or 'draft') into a model ID before its final segment,
/// or appends `-{suffix}` when no hyphenated tail exists.
#[must_use]
pub fn insert_variant_suffix(name: &str, suffix: &str) -> String {
    if VARIANT_SUFFIX_RE.is_match(name) {
        let rep = format!("-{suffix}-${{1}}");
        VARIANT_SUFFIX_RE.replace(name, rep.as_str()).into_owned()
    } else {
        format!("{name}-{suffix}")
    }
}

/// Parses a `variants` configuration value supporting both TOML arrays and comma-separated strings.
#[must_use]
pub fn parse_variants_value(val: Option<&serde_json::Value>) -> Vec<String> {
    const VALID_VARIANTS: &[&str] = &["base", "draft", "vision", "draft-vision", "all"];
    let Some(val) = val else {
        return Vec::new();
    };

    let raw_items: Vec<String> = val.as_str().map_or_else(
        || {
            val.as_array().map_or_else(Vec::new, |arr| {
                arr.iter()
                    .filter_map(|item| item.as_str())
                    .flat_map(|s| s.split(','))
                    .map(|part| part.trim().to_ascii_lowercase())
                    .collect()
            })
        },
        |s| {
            s.split(',')
                .map(|part| part.trim().to_ascii_lowercase())
                .collect()
        },
    );

    let mut result = Vec::new();
    for item in raw_items {
        if VALID_VARIANTS.contains(&item.as_str()) && !result.contains(&item) {
            result.push(item);
        }
    }
    result
}

/// Sanitizes an INI scalar value by rejecting control characters (`\r`, `\n`, `\0`, etc.)
/// and bracketed INI section header injection attempts.
#[must_use]
pub fn sanitize_ini_value(val: &str) -> Option<String> {
    if val.chars().any(char::is_control) {
        return None;
    }
    let trimmed = val.trim();
    if trimmed.starts_with('[') {
        return None;
    }
    Some(val.to_owned())
}

fn format_ini_json_value(val: &serde_json::Value) -> Option<String> {
    if let Some(s) = val.as_str() {
        sanitize_ini_value(s)
    } else if let Some(b) = val.as_bool() {
        Some(b.to_string())
    } else if let Some(n) = val.as_i64() {
        Some(n.to_string())
    } else if let Some(u) = val.as_u64() {
        Some(u.to_string())
    } else if let Some(f) = val.as_f64() {
        f.is_finite().then(|| f.to_string())
    } else if let Some(arr) = val.as_array() {
        let mut items = Vec::with_capacity(arr.len());
        for item in arr {
            let formatted = if let Some(s) = item.as_str() {
                sanitize_ini_value(s)?
            } else if let Some(b) = item.as_bool() {
                b.to_string()
            } else if let Some(n) = item.as_i64() {
                n.to_string()
            } else if let Some(u) = item.as_u64() {
                u.to_string()
            } else {
                let f = item.as_f64()?;
                if !f.is_finite() {
                    return None;
                }
                f.to_string()
            };
            items.push(formatted);
        }
        Some(items.join(","))
    } else {
        None
    }
}

enum SidecarResolution {
    Unset,
    Explicit(Option<PathBuf>),
}

fn resolve_sidecar_setting(
    explicit_val: Option<&serde_json::Value>,
    models_dir: &Path,
) -> SidecarResolution {
    let Some(val) = explicit_val else {
        return SidecarResolution::Unset;
    };
    if val.as_bool() == Some(false) {
        return SidecarResolution::Explicit(None);
    }
    let Some(cfg) = val.as_str() else {
        return SidecarResolution::Unset;
    };
    let trimmed = cfg.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("false")
    {
        return SidecarResolution::Explicit(None);
    }
    let joined = models_dir.join(trimmed);
    if joined.exists() {
        return SidecarResolution::Explicit(Some(joined));
    }
    let direct = PathBuf::from(trimmed);
    if direct.exists() {
        return SidecarResolution::Explicit(Some(direct));
    }
    SidecarResolution::Explicit(None)
}

/// Resolves an explicit `mmproj` setting (`"none"`/`"false"` disables pairing) or auto-pairs.
#[must_use]
pub fn resolve_mmproj_setting(
    explicit_val: Option<&serde_json::Value>,
    models_dir: &Path,
    model_path: &Path,
    mmproj_files: &[PathBuf],
) -> Option<PathBuf> {
    match resolve_sidecar_setting(explicit_val, models_dir) {
        SidecarResolution::Explicit(path) => path,
        SidecarResolution::Unset => find_matching_mmproj(model_path, mmproj_files),
    }
}

/// Resolves an explicit `draft` setting (`"none"`/`"false"` disables pairing) or auto-pairs.
#[must_use]
pub fn resolve_draft_setting(
    explicit_val: Option<&serde_json::Value>,
    models_dir: &Path,
    model_path: &Path,
    draft_files: &[PathBuf],
) -> Option<PathBuf> {
    match resolve_sidecar_setting(explicit_val, models_dir) {
        SidecarResolution::Explicit(path) => path,
        SidecarResolution::Unset => find_matching_draft(model_path, draft_files),
    }
}

/// Finds the most compatible multimodal projector model (`mmproj`) for a given model.
#[must_use]
pub fn find_matching_mmproj(model_path: &Path, mmproj_files: &[PathBuf]) -> Option<PathBuf> {
    if mmproj_files.is_empty() {
        return None;
    }
    let model_name_lower = model_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let clean_tokens = |name: &str| -> Vec<String> {
        let cleaned_quant = strip_delimiter_tokens(name, &QUANT_RE);

        let ignore_tokens = [
            "mmproj", "gguf", "f32", "fp32", "f16", "fp16", "bf16", "it", "chat", "instruct",
            "vision",
        ];

        SPLIT_RE
            .split(&cleaned_quant)
            .filter(|&t| !t.is_empty() && !ignore_tokens.contains(&t))
            .map(str::to_owned)
            .collect()
    };

    let model_tokens = clean_tokens(&model_name_lower);

    let mut best_match: Option<(usize, PathBuf)> = None;

    for mf in mmproj_files {
        let stem = mf
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let mm_tokens = clean_tokens(&stem);

        if !mm_tokens.is_empty() && mm_tokens.iter().all(|t| model_tokens.contains(t)) {
            let score = mm_tokens.len();
            if best_match
                .as_ref()
                .is_none_or(|(best_score, _)| score > *best_score)
            {
                best_match = Some((score, mf.clone()));
            }
        }
    }
    best_match.map(|(_, path)| path)
}

/// Finds a compatible speculative draft model for a main model based on name token matching.
#[must_use]
pub fn find_matching_draft(model_path: &Path, draft_files: &[PathBuf]) -> Option<PathBuf> {
    let model_name_lower = model_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    let extract_tokens = |name: &str, strip_size: bool| -> Vec<String> {
        let text_after_size = if strip_size {
            strip_delimiter_tokens(name, &SIZE_RE)
        } else {
            name.to_owned()
        };
        let cleaned_quant = strip_delimiter_tokens(&text_after_size, &QUANT_RE);

        let ignore_tokens = [
            "assistant",
            "draft",
            "mtp",
            "dspark",
            "dflash",
            "dflash2",
            "eagle3",
            "lilicorr",
            "gguf",
            "it",
            "chat",
            "instruct",
            "vision",
        ];

        SPLIT_RE
            .split(&cleaned_quant)
            .filter(|&t| !t.is_empty() && !ignore_tokens.contains(&t))
            .map(str::to_owned)
            .collect()
    };

    let main_raw_tokens = extract_tokens(&model_name_lower, false);
    let main_stripped_tokens = extract_tokens(&model_name_lower, true);

    let mut best_match: Option<(usize, PathBuf)> = None;

    for df in draft_files {
        let df_stem_lower = df
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();

        let is_mtp = df_stem_lower.contains("mtp");

        // 1. Try matching with model size preserved (exact size match)
        let draft_raw_tokens = extract_tokens(&df_stem_lower, false);
        if !draft_raw_tokens.is_empty()
            && draft_raw_tokens.iter().all(|t| main_raw_tokens.contains(t))
        {
            let score = 100 + draft_raw_tokens.len();
            if best_match
                .as_ref()
                .is_none_or(|(best_score, _)| score > *best_score)
            {
                best_match = Some((score, df.clone()));
            }
            continue;
        }

        // MTP models are layer-specific and must NEVER match a different model size
        if is_mtp {
            continue;
        }

        // 2. Fallback matching with size stripped (cross-size speculative decoding, e.g. 1B draft for 8B main)
        let draft_stripped_tokens = extract_tokens(&df_stem_lower, true);
        if !draft_stripped_tokens.is_empty()
            && draft_stripped_tokens
                .iter()
                .all(|t| main_stripped_tokens.contains(t))
        {
            let score = draft_stripped_tokens.len();
            if best_match
                .as_ref()
                .is_none_or(|(best_score, _)| score > *best_score)
            {
                best_match = Some((score, df.clone()));
            }
        }
    }
    best_match.map(|(_, path)| path)
}

/// Discovers active preset names and model file paths defined in a preset INI file.
#[must_use]
pub fn discover_presets_from_ini(preset_path: &Path) -> Vec<(String, PathBuf)> {
    if !preset_path.exists() {
        return Vec::new();
    }
    if let Ok(content) = std::fs::read_to_string(preset_path) {
        let sections = crate::config::parse_settings_ini(&content);
        let mut presets = Vec::new();

        let mut sorted_keys: Vec<&String> = sections.keys().filter(|&k| k != "*").collect();
        sorted_keys.sort();

        for section in sorted_keys {
            if let Some(map) = sections.get(section) {
                if map.get("is-draft").map(String::as_str) == Some("true") {
                    continue;
                }
                if let Some(model_val) = map.get("model") {
                    presets.push((section.clone(), PathBuf::from(model_val)));
                }
            }
        }
        return presets;
    }
    Vec::new()
}

fn is_gguf_file(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("gguf"))
}

fn is_toml_file(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
}

/// Discovers model presets for all hidden models in the models directory.
/// Excludes vision projectors (`mmproj`), secondary GGUF shards, and speculative draft models.
#[must_use]
pub fn discover_hidden_presets(models_dir: &Path) -> Vec<(String, PathBuf)> {
    let mut all_ggufs = Vec::new();
    let mut toml_files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(models_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let file_name = path
                .file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned());
            if is_gguf_file(&path)
                && !file_name.to_lowercase().contains("mmproj")
                && !is_secondary_gguf_shard(&file_name)
            {
                all_ggufs.push(path);
            } else if is_toml_file(&path) {
                toml_files.push(path);
            }
        }
    }
    all_ggufs.sort();
    toml_files.sort_by_key(|a| std::cmp::Reverse(a.file_name().unwrap_or_default().len()));

    let mut hidden_presets = Vec::new();
    for model in &all_ggufs {
        let stem = model
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if is_auxiliary_sidecar_filename(&stem) {
            continue;
        }
        let cfg = get_model_toml_config(&stem, &toml_files);
        let is_draft = cfg.as_ref().is_some_and(is_model_draft) || is_draft_sidecar_filename(&stem);
        let is_hidden = cfg.as_ref().is_some_and(is_model_hidden);

        if !is_draft && is_hidden {
            hidden_presets.push((clean_model_id(model), model.clone()));
        }
    }

    hidden_presets
}

/// Checks if a model filename stem matches standard `llama.cpp` draft sidecar prefixes
/// (`mtp-`, `dspark-`, `dflash-`, `dflash2-`, `lilicorr-`, `eagle3-`).
#[must_use]
pub fn is_draft_sidecar_filename(stem_lower: &str) -> bool {
    stem_lower.starts_with("mtp-")
        || stem_lower.starts_with("dspark-")
        || stem_lower.starts_with("dflash-")
        || stem_lower.starts_with("dflash2-")
        || stem_lower.starts_with("lilicorr-")
        || stem_lower.starts_with("eagle3-")
}

/// Checks if a filename stem represents an auxiliary non-standalone sidecar
/// such as an external Per-Layer Embeddings (`--ple` / `--shard`) GGUF file.
#[must_use]
pub fn is_auxiliary_sidecar_filename(stem_lower: &str) -> bool {
    stem_lower.starts_with("ple-") || stem_lower.contains("-ple-")
}

/// Infers the default `--spec-type` for a draft model file based on its filename stem.
#[must_use]
pub fn default_spec_type_for_draft(draft_path: &Path) -> &'static str {
    let stem = draft_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if stem.starts_with("dspark-") || stem.contains("-dspark") || stem.contains("_dspark") {
        "draft-dspark"
    } else if stem.starts_with("lilicorr-")
        || stem.contains("-lilicorr")
        || stem.contains("_lilicorr")
    {
        "draft-lilicorr"
    } else if stem.starts_with("dflash2-") || stem.contains("-dflash2") || stem.contains("_dflash2")
    {
        "draft-dflash2"
    } else if stem.starts_with("dflash-") || stem.contains("-dflash") || stem.contains("_dflash") {
        "draft-dflash"
    } else if stem.starts_with("eagle3-") || stem.contains("eagle3") {
        "draft-eagle3"
    } else {
        "draft-mtp"
    }
}

fn get_model_toml_config(
    model_stem: &str,
    toml_files: &[PathBuf],
) -> Option<HashMap<String, serde_json::Value>> {
    for js in toml_files {
        let js_stem = js
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if model_stem.starts_with(&js_stem) {
            return Some(crate::config::load_toml_silent(js));
        }
    }
    None
}

fn is_model_draft<S: std::hash::BuildHasher>(
    config: &HashMap<String, serde_json::Value, S>,
) -> bool {
    let check_val = |val: Option<&serde_json::Value>| -> bool {
        val.is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("true"))
    };

    if let Some(lh) = config.get("llama-herd")
        && (check_val(lh.get("is-draft")) || check_val(lh.get("is-draft-only")))
    {
        return true;
    }

    check_val(config.get("is-draft")) || check_val(config.get("is-draft-only"))
}

/// Checks if a model configuration has `hidden = true` or `is-hidden = true`
/// either under `[llama-herd]` or at the root level.
#[must_use]
pub fn is_model_hidden<S: std::hash::BuildHasher>(
    config: &HashMap<String, serde_json::Value, S>,
) -> bool {
    let check_val = |val: Option<&serde_json::Value>| -> bool {
        val.is_some_and(|v| v.as_bool() == Some(true) || v.as_str() == Some("true"))
    };

    if let Some(lh) = config.get("llama-herd")
        && (check_val(lh.get("hidden")) || check_val(lh.get("is-hidden")))
    {
        return true;
    }

    check_val(config.get("hidden")) || check_val(config.get("is-hidden"))
}

fn json_to_i64(val: &serde_json::Value) -> Option<i64> {
    val.as_str().map_or_else(
        || {
            val.as_i64()
                .or_else(|| val.as_u64().and_then(|u| i64::try_from(u).ok()))
        },
        |s| s.trim().parse::<i64>().ok(),
    )
}

fn json_to_u64(val: &serde_json::Value) -> Option<u64> {
    val.as_str().map_or_else(
        || {
            val.as_u64()
                .or_else(|| val.as_i64().and_then(|i| u64::try_from(i).ok()))
        },
        |s| s.trim().parse::<u64>().ok(),
    )
}

fn json_to_f64(val: &serde_json::Value) -> Option<f64> {
    val.as_str().map_or_else(
        || {
            val.as_f64()
                .filter(|f| f.is_finite())
                .or_else(|| {
                    val.as_i64()
                        .and_then(|i| i32::try_from(i).ok())
                        .map(f64::from)
                })
                .or_else(|| {
                    val.as_u64()
                        .and_then(|u| u32::try_from(u).ok())
                        .map(f64::from)
                })
        },
        |s| s.trim().parse::<f64>().ok().filter(|f| f.is_finite()),
    )
}

fn config_lh_val<'a, S: std::hash::BuildHasher>(
    config: &'a HashMap<String, serde_json::Value, S>,
    key: &str,
) -> Option<&'a serde_json::Value> {
    config.get("llama-herd").and_then(|lh| lh.get(key))
}

fn config_long_val<'a, S: std::hash::BuildHasher>(
    config: &'a HashMap<String, serde_json::Value, S>,
    key: &str,
) -> Option<&'a serde_json::Value> {
    config
        .get("llama-server-long")
        .and_then(|l| l.get(key))
        .or_else(|| config.get(key))
}

fn config_merged_val<'a, S: std::hash::BuildHasher>(
    config: &'a HashMap<String, serde_json::Value, S>,
    key: &str,
) -> Option<&'a serde_json::Value> {
    config_lh_val(config, key).or_else(|| config_long_val(config, key))
}

fn extract_explicit_device(val: Option<&serde_json::Value>) -> Option<String> {
    val.filter(|v| crate::config::is_safe_value(v))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"))
        .and_then(sanitize_ini_value)
        .map(|s| {
            if s.eq_ignore_ascii_case("none") {
                "none".to_owned()
            } else {
                s
            }
        })
}

struct ScannedModelsDir {
    main_models: Vec<PathBuf>,
    draft_files: Vec<PathBuf>,
    mmproj_files: Vec<PathBuf>,
    toml_files: Vec<PathBuf>,
}

fn scan_models_dir_assets(models_dir: &Path) -> Result<ScannedModelsDir, std::io::Error> {
    let mut all_ggufs = Vec::new();
    let mut mmproj_files = Vec::new();
    let mut toml_files = Vec::new();

    for entry in std::fs::read_dir(models_dir)? {
        let Ok(entry) = entry else {
            continue;
        };
        let path = entry.path();
        if is_gguf_file(&path) {
            let file_name = path
                .file_name()
                .map_or_default(|n| n.to_string_lossy().into_owned());
            if is_secondary_gguf_shard(&file_name) {
                continue;
            }
            if file_name.to_lowercase().contains("mmproj") {
                mmproj_files.push(path);
            } else {
                all_ggufs.push(path);
            }
        } else if is_toml_file(&path) {
            toml_files.push(path);
        }
    }

    all_ggufs.sort();
    mmproj_files.sort();
    toml_files.sort_by_key(|a| std::cmp::Reverse(a.file_name().unwrap_or_default().len()));

    let mut main_models = Vec::new();
    let mut draft_files = Vec::new();
    for model in &all_ggufs {
        let stem = model
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if is_auxiliary_sidecar_filename(&stem) {
            continue;
        }
        let cfg = get_model_toml_config(&stem, &toml_files);
        let is_draft = cfg.as_ref().is_some_and(is_model_draft) || is_draft_sidecar_filename(&stem);
        let is_hidden = cfg.as_ref().is_some_and(is_model_hidden);

        if is_draft {
            draft_files.push(model.clone());
        } else if !is_hidden {
            main_models.push(model.clone());
        }
    }

    Ok(ScannedModelsDir {
        main_models,
        draft_files,
        mmproj_files,
        toml_files,
    })
}

fn append_global_ini_section<S: std::hash::BuildHasher>(
    lines: &mut Vec<String>,
    global_config: &HashMap<String, serde_json::Value, S>,
) {
    let cache_type_k = config_long_val(global_config, "cache-type-k")
        .or_else(|| config_long_val(global_config, "kv-quant"))
        .or_else(|| config_long_val(global_config, "kv_quant"))
        .and_then(|v| v.as_str())
        .and_then(sanitize_ini_value)
        .unwrap_or_else(|| "f16".to_owned());

    let cache_type_v = config_long_val(global_config, "cache-type-v")
        .or_else(|| config_long_val(global_config, "kv-quant"))
        .or_else(|| config_long_val(global_config, "kv_quant"))
        .and_then(|v| v.as_str())
        .and_then(sanitize_ini_value)
        .unwrap_or_else(|| "f16".to_owned());

    let ctx_checkpoints = config_long_val(global_config, "ctx-checkpoints").and_then(json_to_i64);
    let checkpoint_min_step =
        config_long_val(global_config, "checkpoint-min-step").and_then(json_to_i64);

    let flash_attn = config_long_val(global_config, "flash-attn")
        .and_then(|v| v.as_str())
        .and_then(sanitize_ini_value)
        .unwrap_or_else(|| "auto".to_owned());

    let kv_unified = config_long_val(global_config, "kv-unified")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);

    let global_load_mode = config_long_val(global_config, "load-mode").and_then(|v| v.as_str());
    let global_mlock = config_long_val(global_config, "mlock")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let no_mmap = config_long_val(global_config, "no-mmap")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);

    lines.push("version = 1".to_owned());
    lines.push("; Global settings shared across all presets".to_owned());
    lines.push("[*]".to_owned());
    lines.push(format!("flash-attn = {flash_attn}"));
    lines.push("jinja = true".to_owned());
    lines.push(format!("cache-type-k = {cache_type_k}"));
    lines.push(format!("cache-type-v = {cache_type_v}"));
    lines.push(format!("kv-unified = {kv_unified}"));
    if let Some(checkpoints) = ctx_checkpoints {
        lines.push(format!("ctx-checkpoints = {checkpoints}"));
    }
    if let Some(step) = checkpoint_min_step {
        lines.push(format!("checkpoint-min-step = {step}"));
    }
    if let Some(lm) = crate::launcher::resolve_load_mode(global_load_mode, global_mlock, no_mmap)
        && let Some(safe_lm) = sanitize_ini_value(&lm)
    {
        lines.push(format!("load-mode = {safe_lm}"));
    }
    lines.push(String::new());
}

fn resolve_variant_candidates<S: std::hash::BuildHasher>(
    config: &HashMap<String, serde_json::Value, S>,
    clean_name: &str,
    has_mmproj: bool,
    has_draft: bool,
) -> Vec<(&'static str, String, bool, bool)> {
    let custom_names_val = config_lh_val(config, "custom-name")
        .or_else(|| config_lh_val(config, "custom-names"))
        .or_else(|| config_long_val(config, "custom-name"))
        .or_else(|| config_long_val(config, "custom-names"));
    let get_variant_custom_name = |variant_id: &str| -> Option<String> {
        let val = custom_names_val?;
        val.as_object().map_or_else(
            || {
                if variant_id == "base" {
                    val.as_str()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(ToOwned::to_owned)
                } else {
                    None
                }
            },
            |obj| {
                obj.get(variant_id)
                    .and_then(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
            },
        )
    };

    let base_name = get_variant_custom_name("base").unwrap_or_else(|| clean_name.to_owned());
    let mut candidates = vec![("base", base_name.clone(), false, false)];
    if has_mmproj {
        let vis_name = get_variant_custom_name("vision")
            .unwrap_or_else(|| insert_variant_suffix(clean_name, "vision"));
        candidates.push(("vision", vis_name, false, true));
    }
    if has_draft {
        let draft_name = get_variant_custom_name("draft")
            .unwrap_or_else(|| insert_variant_suffix(clean_name, "draft"));
        candidates.push(("draft", draft_name, true, false));
    }
    if has_draft && has_mmproj {
        let dv_name = get_variant_custom_name("draft-vision")
            .unwrap_or_else(|| insert_variant_suffix(clean_name, "draft-vision"));
        candidates.push(("draft-vision", dv_name, true, true));
    }

    let variants_val = config_merged_val(config, "variants");
    if variants_val.is_none() {
        return candidates;
    }
    let enabled = parse_variants_value(variants_val);
    if enabled.iter().any(|v| v == "all") {
        return candidates;
    }
    let filtered: Vec<(&'static str, String, bool, bool)> = candidates
        .into_iter()
        .filter(|(id, _, _, _)| enabled.iter().any(|v| v == *id))
        .collect();
    if filtered.is_empty() {
        vec![("base", base_name, false, false)]
    } else {
        filtered
    }
}

fn append_ini_tensor_split_and_fit<S: std::hash::BuildHasher, GS: std::hash::BuildHasher>(
    current_preset: &mut Vec<String>,
    config: &HashMap<String, serde_json::Value, S>,
    global_config: &HashMap<String, serde_json::Value, GS>,
    auto_tensor_split: Option<&str>,
) {
    let single_device = crate::launcher::is_single_gpu_device(global_config);

    let config_ts = config_merged_val(config, "tensor-split")
        .or_else(|| config_long_val(global_config, "tensor-split"))
        .and_then(|v| v.as_str().map(|s| s.trim().to_owned()))
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("auto"));
    let tensor_split = config_ts.or_else(|| {
        if single_device {
            None
        } else {
            auto_tensor_split.map(ToOwned::to_owned)
        }
    });

    let emit_fit = |out: &mut Vec<String>, default_fit: Option<&str>| {
        let fit_opt = config_merged_val(config, "fit")
            .or_else(|| config_long_val(global_config, "fit"))
            .and_then(|v| {
                v.as_str().map_or_else(
                    || {
                        v.as_bool()
                            .map(|b| if b { "on".to_owned() } else { "off".to_owned() })
                    },
                    sanitize_ini_value,
                )
            })
            .or_else(|| default_fit.map(ToOwned::to_owned));
        let Some(fit_val) = fit_opt else {
            return;
        };
        let fitt_target = config_merged_val(config, "fitt")
            .or_else(|| config_long_val(global_config, "fitt"))
            .and_then(|v| {
                v.as_str()
                    .and_then(sanitize_ini_value)
                    .or_else(|| json_to_i64(v).map(|i| i.to_string()))
            })
            .unwrap_or_else(|| "1024".to_owned());
        out.push(format!("fit = {fit_val}"));
        out.push(format!("fitt = {fitt_target}"));
    };

    if let Some(ts) = tensor_split.as_deref().and_then(sanitize_ini_value)
        && !ts.is_empty()
        && ts != "none"
    {
        current_preset.push(format!("tensor-split = {ts}"));
        emit_fit(current_preset, Some("on"));
    } else {
        emit_fit(current_preset, None);
    }
}

fn append_ini_passthrough_options<S: std::hash::BuildHasher>(
    current_preset: &mut Vec<String>,
    config: &HashMap<String, serde_json::Value, S>,
) {
    let write_long_option = |k: &str, val: &serde_json::Value, out: &mut Vec<String>| {
        if crate::config::is_restricted_key(k) {
            return;
        }
        let Some(safe_key) = sanitize_ini_value(k) else {
            return;
        };
        if let Some(formatted) = format_ini_json_value(val) {
            out.push(format!("{safe_key} = {formatted}"));
        }
    };

    let mut sorted_root_keys: Vec<&String> = config.keys().collect();
    sorted_root_keys.sort();
    for k in sorted_root_keys {
        if k == "llama-herd" || k == "llama-server-short" || k == "llama-server-long" {
            continue;
        }
        write_long_option(k, &config[k], current_preset);
    }

    if let Some(long_obj) = config.get("llama-server-long").and_then(|v| v.as_object()) {
        let mut sorted_long_keys: Vec<&String> = long_obj.keys().collect();
        sorted_long_keys.sort();
        for k in sorted_long_keys {
            write_long_option(k, &long_obj[k], current_preset);
        }
    }

    if let Some(short_obj) = config.get("llama-server-short").and_then(|v| v.as_object()) {
        let mut sorted_short_keys: Vec<&String> = short_obj.keys().collect();
        sorted_short_keys.sort();
        for k in sorted_short_keys {
            if crate::config::is_restricted_short_key(k) {
                continue;
            }
            if let Some(safe_key) = sanitize_ini_value(k)
                && let Some(formatted) = format_ini_json_value(&short_obj[k])
            {
                current_preset.push(format!("{safe_key} = {formatted}"));
            }
        }
    }
}

fn append_ini_speculative_options<S: std::hash::BuildHasher>(
    current_preset: &mut Vec<String>,
    config: &HashMap<String, serde_json::Value, S>,
    draft_file: Option<&PathBuf>,
    toml_files: &[PathBuf],
    use_draft: bool,
) {
    if use_draft && let Some(df) = draft_file {
        let df_stem = df
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        let draft_config = get_model_toml_config(&df_stem, toml_files).unwrap_or_default();

        let default_spec = default_spec_type_for_draft(df);
        let mut spec_type = config_merged_val(config, "spec-type")
            .or_else(|| config_merged_val(&draft_config, "spec-type"))
            .and_then(|v| v.as_str())
            .and_then(sanitize_ini_value)
            .unwrap_or_else(|| default_spec.to_owned());
        if spec_type == "mtp" {
            "draft-mtp".clone_into(&mut spec_type);
        }

        let spec_draft_n_max = config_merged_val(config, "spec-draft-n-max")
            .or_else(|| config_merged_val(&draft_config, "spec-draft-n-max"))
            .and_then(json_to_u64)
            .unwrap_or(4);
        let spec_draft_p_min = config_merged_val(config, "spec-draft-p-min")
            .or_else(|| config_merged_val(&draft_config, "spec-draft-p-min"))
            .and_then(json_to_f64)
            .unwrap_or(0.0);

        let draft_ngl_val = config_merged_val(config, "gpu-layers-draft")
            .or_else(|| config_merged_val(config, "draft-ngl"))
            .or_else(|| config_merged_val(config, "ngld"))
            .or_else(|| config_merged_val(&draft_config, "gpu-layers-draft"))
            .or_else(|| config_merged_val(&draft_config, "ngld"))
            .or_else(|| config_merged_val(&draft_config, "n-gpu-layers"))
            .or_else(|| config_merged_val(&draft_config, "ngl"))
            .and_then(|v| {
                v.as_str()
                    .and_then(sanitize_ini_value)
                    .or_else(|| json_to_i64(v).map(|i| i.to_string()))
            });

        let draft_total_layers = config_merged_val(&draft_config, "total-layers")
            .and_then(|v| v.as_u64().and_then(|i| usize::try_from(i).ok()));

        let d_ngl = draft_ngl_val.as_deref().map_or_else(
            || "auto".to_owned(),
            |val_str| crate::config::calculate_ngl(val_str, "auto", draft_total_layers),
        );

        let df_normalized = df.to_string_lossy().replace('\\', "/");
        if let Some(safe_df) = sanitize_ini_value(&df_normalized) {
            current_preset.push(format!("model-draft = {safe_df}"));
        }
        current_preset.push(format!("spec-type = {spec_type}"));
        current_preset.push(format!("spec-draft-n-max = {spec_draft_n_max}"));
        current_preset.push(format!("spec-draft-p-min = {spec_draft_p_min}"));
        if let Some(n_ubatch) = config_merged_val(config, "spec-draft-n-ubatch")
            .or_else(|| config_merged_val(&draft_config, "spec-draft-n-ubatch"))
            .and_then(json_to_u64)
        {
            current_preset.push(format!("spec-draft-n-ubatch = {n_ubatch}"));
        }
        if let Some(sampling) = config_merged_val(config, "spec-draft-sampling")
            .or_else(|| config_merged_val(&draft_config, "spec-draft-sampling"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(sanitize_ini_value)
        {
            current_preset.push(format!("spec-draft-sampling = {sampling}"));
        }
        current_preset.push(format!("gpu-layers-draft = {d_ngl}"));
        return;
    }

    // Draftless speculative decoding (e.g. ngram-simple, ngram-map-k, ngram-map-k4v, ngram-mod, ngram-cache)
    if let Some(spec_type) = config_merged_val(config, "spec-type")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| s.to_ascii_lowercase().starts_with("ngram-"))
        .and_then(sanitize_ini_value)
    {
        current_preset.push(format!("spec-type = {spec_type}"));
        if let Some(n_max) = config_merged_val(config, "spec-draft-n-max").and_then(json_to_u64) {
            current_preset.push(format!("spec-draft-n-max = {n_max}"));
        }
        if let Some(p_min) = config_merged_val(config, "spec-draft-p-min").and_then(json_to_f64) {
            current_preset.push(format!("spec-draft-p-min = {p_min}"));
        }
        if let Some(n_ubatch) =
            config_merged_val(config, "spec-draft-n-ubatch").and_then(json_to_u64)
        {
            current_preset.push(format!("spec-draft-n-ubatch = {n_ubatch}"));
        }
        if let Some(sampling) = config_merged_val(config, "spec-draft-sampling")
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .and_then(sanitize_ini_value)
        {
            current_preset.push(format!("spec-draft-sampling = {sampling}"));
        }
    }
}

/// Generates a `models-preset.ini` file dynamically by scanning the models directory.
///
/// # Errors
///
/// Returns an `std::io::Error` if the models directory cannot be read or if the output file cannot be written.
pub fn generate_presets_ini<S: std::hash::BuildHasher + Default>(
    models_dir: &Path,
    output_path: &Path,
    global_config: &HashMap<String, serde_json::Value, S>,
) -> Result<PathBuf, std::io::Error> {
    let scanned = scan_models_dir_assets(models_dir)?;

    let mut lines = Vec::new();
    append_global_ini_section(&mut lines, global_config);

    let gpus = scan_gpu_topology();
    let auto_tensor_split = calculate_tensor_split(&gpus, 0.12);
    let mut seen_sections = std::collections::HashSet::new();

    for model_path in &scanned.main_models {
        let assets = discover_assets(model_path, models_dir);
        let clean_name = clean_model_id(model_path);

        let mmproj_val = config_merged_val(&assets.config, "mmproj");
        let mmproj_file =
            resolve_mmproj_setting(mmproj_val, models_dir, model_path, &scanned.mmproj_files);

        let draft_val = config_merged_val(&assets.config, "draft");
        let draft_file =
            resolve_draft_setting(draft_val, models_dir, model_path, &scanned.draft_files);

        let presets_to_generate = resolve_variant_candidates(
            &assets.config,
            &clean_name,
            mmproj_file.is_some(),
            draft_file.is_some(),
        );

        for (variant_id, raw_preset_name, use_draft, use_vision) in presets_to_generate {
            let safe_preset_name = sanitize_ini_value(&raw_preset_name).unwrap_or_else(|| {
                raw_preset_name
                    .chars()
                    .filter(|c| !c.is_control() && *c != '[' && *c != ']')
                    .collect()
            });
            if safe_preset_name.is_empty() || !seen_sections.insert(safe_preset_name.clone()) {
                continue;
            }

            let mut variant_config = assets.config.clone();
            crate::config::apply_variant_overrides_to_toml(&mut variant_config, variant_id);

            let variant_mmproj = if use_vision {
                resolve_mmproj_setting(
                    config_merged_val(&variant_config, "mmproj"),
                    models_dir,
                    model_path,
                    &scanned.mmproj_files,
                )
            } else {
                None
            };
            let variant_draft = if use_draft {
                resolve_draft_setting(
                    config_merged_val(&variant_config, "draft"),
                    models_dir,
                    model_path,
                    &scanned.draft_files,
                )
            } else {
                None
            };

            let section_lines = build_preset_section_lines(
                &safe_preset_name,
                model_path,
                assets.jinja_template.as_deref(),
                &variant_config,
                global_config,
                auto_tensor_split.as_deref(),
                variant_mmproj.as_ref(),
                variant_draft.as_ref(),
                &scanned.toml_files,
                use_draft,
            );
            lines.extend(section_lines);
        }
    }

    std::fs::write(output_path, lines.join("\n"))?;
    Ok(output_path.to_path_buf())
}

fn append_ini_sampling_and_reasoning<S: std::hash::BuildHasher, GS: std::hash::BuildHasher>(
    current_preset: &mut Vec<String>,
    config: &HashMap<String, serde_json::Value, S>,
    global_config: &HashMap<String, serde_json::Value, GS>,
    auto_tensor_split: Option<&str>,
) {
    if let Some(temp) = config_merged_val(config, "temp").and_then(json_to_f64) {
        current_preset.push(format!("temp = {temp}"));
    }
    if let Some(top_p) = config_merged_val(config, "top-p").and_then(json_to_f64) {
        current_preset.push(format!("top-p = {top_p}"));
    }
    if let Some(top_k) = config_merged_val(config, "top-k").and_then(json_to_i64) {
        current_preset.push(format!("top-k = {top_k}"));
    }
    if let Some(checkpoints) = config_merged_val(config, "ctx-checkpoints").and_then(json_to_i64) {
        current_preset.push(format!("ctx-checkpoints = {checkpoints}"));
    }
    if let Some(step) = config_merged_val(config, "checkpoint-min-step").and_then(json_to_i64) {
        current_preset.push(format!("checkpoint-min-step = {step}"));
    }

    for float_key in ["min-p", "repeat-penalty", "dry-multiplier", "dry-base"] {
        if let Some(val) = config_merged_val(config, float_key).and_then(json_to_f64) {
            current_preset.push(format!("{float_key} = {val}"));
        }
    }
    for int_key in [
        "repeat-last-n",
        "dry-allowed-length",
        "dry-penalty-last-n",
        "reasoning-budget",
    ] {
        if let Some(val) = config_merged_val(config, int_key).and_then(json_to_i64) {
            current_preset.push(format!("{int_key} = {val}"));
        }
    }

    if let Some(dsb) = config_merged_val(config, "dry-sequence-breaker")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(sanitize_ini_value)
    {
        current_preset.push(format!("dry-sequence-breaker = {dsb}"));
    }

    append_ini_tensor_split_and_fit(current_preset, config, global_config, auto_tensor_split);

    let reasoning = config_merged_val(config, "reasoning")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .and_then(sanitize_ini_value)
        .unwrap_or_else(|| "auto".to_owned());
    let explicit_rf = config_merged_val(config, "reasoning-format")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(sanitize_ini_value);

    if reasoning != "auto" {
        current_preset.push(format!("reasoning = {reasoning}"));
    }
    if let Some(rf) = explicit_rf {
        current_preset.push(format!("reasoning-format = {rf}"));
    } else if reasoning == "on" {
        current_preset.push("reasoning-format = deepseek".to_owned());
    }
    if let Some(re) = config_merged_val(config, "reasoning-effort")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .and_then(sanitize_ini_value)
    {
        current_preset.push(format!("reasoning-effort = {re}"));
    }
    if let Some(rp_val) = config_merged_val(config, "reasoning-preserve") {
        if let Some(b) = rp_val.as_bool() {
            current_preset.push(format!("reasoning-preserve = {b}"));
        } else if let Some(s) = rp_val.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            let normalized = match s.to_lowercase().as_str() {
                "true" | "on" | "1" => Some("true"),
                "false" | "off" | "0" => Some("false"),
                _ => None,
            };
            if let Some(norm) = normalized {
                current_preset.push(format!("reasoning-preserve = {norm}"));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_preset_section_lines<S: std::hash::BuildHasher, GS: std::hash::BuildHasher>(
    preset_name: &str,
    model_path: &Path,
    jinja_template: Option<&Path>,
    config: &HashMap<String, serde_json::Value, S>,
    global_config: &HashMap<String, serde_json::Value, GS>,
    auto_tensor_split: Option<&str>,
    mmproj_file: Option<&PathBuf>,
    draft_file: Option<&PathBuf>,
    toml_files: &[PathBuf],
    use_draft: bool,
) -> Vec<String> {
    let mut current_preset = Vec::new();
    current_preset.push(format!("; --- {preset_name} ---"));
    current_preset.push(format!("[{preset_name}]"));

    let model_norm = model_path.to_string_lossy().replace('\\', "/");
    if let Some(safe_model) = sanitize_ini_value(&model_norm) {
        current_preset.push(format!("model = {safe_model}"));
    }

    if let Some(template) = jinja_template {
        let tmpl_norm = template.to_string_lossy().replace('\\', "/");
        if let Some(safe_tmpl) = sanitize_ini_value(&tmpl_norm) {
            current_preset.push(format!("chat-template-file = {safe_tmpl}"));
        }
    }

    let ctx_size = config_merged_val(config, "ctx-size")
        .and_then(|v| crate::config::parse_ctx(v).ok())
        .unwrap_or(131_072);

    let total_layers = config_merged_val(config, "total-layers")
        .and_then(|v| v.as_u64().and_then(|i| usize::try_from(i).ok()));
    let ngl_val = config_merged_val(config, "n-gpu-layers")
        .or_else(|| config_merged_val(config, "ngl"))
        .and_then(|v| {
            v.as_str()
                .and_then(sanitize_ini_value)
                .or_else(|| json_to_i64(v).map(|i| i.to_string()))
        })
        .unwrap_or_else(|| "auto".to_owned());
    let current_ngl = crate::config::calculate_ngl(&ngl_val, "auto", total_layers);

    current_preset.push(format!("ctx-size = {ctx_size}"));
    current_preset.push(format!("n-gpu-layers = {current_ngl}"));

    append_ini_sampling_and_reasoning(
        &mut current_preset,
        config,
        global_config,
        auto_tensor_split,
    );

    append_ini_passthrough_options(&mut current_preset, config);

    let model_load_mode = config_merged_val(config, "load-mode").and_then(|v| v.as_str());
    let model_mlock = config_merged_val(config, "mlock")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let model_no_mmap = config_merged_val(config, "no-mmap")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if let Some(lm) =
        crate::launcher::resolve_load_mode(model_load_mode, model_mlock, model_no_mmap)
        && let Some(safe_lm) = sanitize_ini_value(&lm)
    {
        current_preset.push(format!("load-mode = {safe_lm}"));
    }

    if let Some(moe_mib) = config_merged_val(config, "moe-cache-mib").and_then(json_to_u64) {
        current_preset.push(format!("moe-cache-mib = {moe_mib}"));
    }
    if let Some(ncmoe) = config_merged_val(config, "n-cpu-moe").and_then(json_to_u64) {
        current_preset.push(format!("n-cpu-moe = {ncmoe}"));
    }

    if let Some(mm) = mmproj_file {
        let mm_norm = mm.to_string_lossy().replace('\\', "/");
        if let Some(safe_mm) = sanitize_ini_value(&mm_norm) {
            current_preset.push(format!("mmproj = {safe_mm}"));
        }
        let has_explicit_model_dev = config_merged_val(config, "mmproj-device")
            .filter(|v| crate::config::is_safe_value(v))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        if has_explicit_model_dev {
            if let Some(dev) = extract_explicit_device(config_merged_val(config, "mmproj-device")) {
                current_preset.push(format!("mmproj-device = {dev}"));
            }
        } else if let Some(dev) =
            extract_explicit_device(config_long_val(global_config, "mmproj-device"))
        {
            current_preset.push(format!("mmproj-device = {dev}"));
        }
    }

    append_ini_speculative_options(
        &mut current_preset,
        config,
        draft_file,
        toml_files,
        use_draft,
    );
    current_preset.push(String::new());
    current_preset
}

pub use crate::topology::*;

#[cfg(test)]
mod tests {
    use super::append_ini_tensor_split_and_fit;
    use std::collections::HashMap;

    #[test]
    fn test_ini_auto_tensor_split_suppression_by_global_device() {
        let model_cfg: HashMap<String, serde_json::Value> = HashMap::new();

        for multi_dev in ["", "auto", "AUTO", "all", "ALL", "CUDA0,CUDA1"] {
            let mut global_cfg = HashMap::new();
            global_cfg.insert("device".to_owned(), serde_json::json!(multi_dev));
            let mut lines = Vec::new();
            append_ini_tensor_split_and_fit(&mut lines, &model_cfg, &global_cfg, Some("1,1"));
            assert!(
                lines.iter().any(|l| l == "tensor-split = 1,1"),
                "device={multi_dev:?} must allow auto tensor-split in INI: {lines:?}"
            );
        }

        for single_dev in ["none", "NONE", "CUDA0", "Vulkan0"] {
            let mut global_cfg = HashMap::new();
            global_cfg.insert("device".to_owned(), serde_json::json!(single_dev));
            let mut lines = Vec::new();
            append_ini_tensor_split_and_fit(&mut lines, &model_cfg, &global_cfg, Some("1,1"));
            assert!(
                !lines.iter().any(|l| l.starts_with("tensor-split")),
                "device={single_dev:?} must suppress auto tensor-split in INI: {lines:?}"
            );
        }
    }
}
