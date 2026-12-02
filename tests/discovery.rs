#![allow(
    missing_docs,
    unused_qualifications,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::cargo,
    clippy::restriction
)]

use llama_herd::discovery::{
    clean_model_id, discover_hidden_presets, discover_presets_from_ini, find_matching_draft,
    find_matching_mmproj, generate_presets_ini, insert_variant_suffix,
};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::PathBuf;
use tempfile::tempdir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn test_clean_model_id_formatting() -> TestResult {
    // Given various raw GGUF filenames (with dots, version names, size markers)
    // When clean_model_id is called
    // Then the names are simplified, dots replaced with dashes, and multiple hyphens collapsed

    // 1. File path with dots
    assert_eq!(
        clean_model_id(&PathBuf::from("/models/gemma-2.2b.it.gguf")),
        "gemma-2-2b-it"
    );

    // 2. File path with version size markers needing spacing
    // e.g. "mistral7b" -> "mistral-7b"
    assert_eq!(
        clean_model_id(&PathBuf::from("mistral7b.gguf")),
        "mistral-7b"
    );
    assert_eq!(
        clean_model_id(&PathBuf::from("mistral8b-instruct.gguf")),
        "mistral-8b-instruct"
    );

    // 3. Consecutive hyphens collapsed
    assert_eq!(
        clean_model_id(&PathBuf::from("my--model---name.gguf")),
        "my-model-name"
    );

    // 4. Models with E2B and E4B sizes must not be split into E-2B or E-4B
    assert_eq!(
        clean_model_id(&PathBuf::from("gemma-4-E2B-it.gguf")),
        "gemma-4-E2B-it"
    );
    assert_eq!(
        clean_model_id(&PathBuf::from("gemma-4-E4B-it.gguf")),
        "gemma-4-E4B-it"
    );
    assert_eq!(
        clean_model_id(&PathBuf::from("gemma-4-E-2B-it.gguf")),
        "gemma-4-E2B-it"
    );
    assert_eq!(
        clean_model_id(&PathBuf::from("gemma-4-E-4B-it.gguf")),
        "gemma-4-E4B-it"
    );
    assert_eq!(
        clean_model_id(&PathBuf::from("gemma-4-e2b-it.gguf")),
        "gemma-4-e2b-it"
    );
    assert_eq!(
        clean_model_id(&PathBuf::from("gemma-4-e4b-it.gguf")),
        "gemma-4-e4b-it"
    );
    assert_eq!(
        clean_model_id(&PathBuf::from("gemma-4-e-2b-it.gguf")),
        "gemma-4-e2b-it"
    );
    assert_eq!(
        clean_model_id(&PathBuf::from("gemma-4-e-4b-it.gguf")),
        "gemma-4-e4b-it"
    );
    assert_eq!(
        clean_model_id(&PathBuf::from("gemma-4-E.2B-it.gguf")),
        "gemma-4-E2B-it"
    );
    assert_eq!(
        clean_model_id(&PathBuf::from("gemma-4-E.4B-it.gguf")),
        "gemma-4-E4B-it"
    );

    Ok(())
}

#[test]
fn test_insert_variant_suffix_logic() -> TestResult {
    // Given a cleaned model identifier and a variant suffix
    // When insert_variant_suffix is invoked
    // Then the suffix is injected right before the final component (e.g. before "-it" or "-instruct")

    // 1. Typical suffix replacement (e.g. insert "vision" before "-it")
    assert_eq!(
        insert_variant_suffix("gemma-2-9b-it", "vision"),
        "gemma-2-9b-vision-it"
    );

    // 2. Custom helper suffix (e.g. insert "draft" before "-instruct")
    assert_eq!(
        insert_variant_suffix("llama-3-8b-instruct", "draft"),
        "llama-3-8b-draft-instruct"
    );

    Ok(())
}

#[test]
fn test_find_matching_mmproj_heuristics() -> TestResult {
    // Given a main model and multiple candidate mmproj vision project files
    // When find_matching_mmproj is called
    // Then it returns the single available mmproj file or the token-matching one

    let mmproj_a = PathBuf::from("gemma-mmproj.gguf");
    let mmproj_b = PathBuf::from("llama-mmproj.gguf");
    let mmproj_files = vec![mmproj_a.clone(), mmproj_b.clone()];

    // 1. Standard token matching: "gemma-2-9b-it" should pair with "gemma-mmproj"
    let matched = find_matching_mmproj(&PathBuf::from("gemma-2-9b-it.gguf"), &mmproj_files);
    assert_eq!(matched, Some(mmproj_a));

    // 2. Projectors with F32, BF16, and quants matching complex model names
    let mmproj_c = PathBuf::from("gemma-4-12b-it-mmproj-F32.gguf");
    let mmproj_d = PathBuf::from("gemma-4-26B-A4B-it-mmproj-BF16.gguf");
    let rich_list = vec![mmproj_c.clone(), mmproj_d.clone()];
    let matched_c = find_matching_mmproj(
        &PathBuf::from("gemma-4-12B-it-heretic.Q8_0.gguf"),
        &rich_list,
    );
    assert_eq!(matched_c, Some(mmproj_c));

    // 3. Standalone fallback: should not match a mismatched projector even if it is the only candidate
    let single_list = vec![mmproj_b.clone()];
    let matched_single = find_matching_mmproj(&PathBuf::from("gemma-2-9b-it.gguf"), &single_list);
    assert_eq!(matched_single, None);

    // 4. E2B model matches mmproj when size token is stripped
    let mmproj_e = PathBuf::from("gemma-4-mmproj-F16.gguf");
    let e_list = vec![mmproj_e.clone()];
    let matched_e = find_matching_mmproj(&PathBuf::from("gemma-4-E2B-it.gguf"), &e_list);
    assert_eq!(matched_e, Some(mmproj_e));

    // 5. Empty list returns None
    let empty_list = vec![];
    let matched_none = find_matching_mmproj(&PathBuf::from("gemma-2-9b-it.gguf"), &empty_list);
    assert_eq!(matched_none, None);

    // 6. Multiple sized projectors: E2B model must match E2B projector, NOT 12b projector
    let mmproj_12b = PathBuf::from("gemma-4-12b-it-mmproj-BF16.gguf");
    let mmproj_e2b = PathBuf::from("gemma-4-E2B-it-mmproj-BF16.gguf");
    let mmproj_e4b = PathBuf::from("gemma-4-E4B-it-mmproj-BF16.gguf");
    let multi_size_list = vec![mmproj_12b, mmproj_e2b.clone(), mmproj_e4b];
    let matched_multi = find_matching_mmproj(
        &PathBuf::from("gemma-4-E2B-it-heretic.i1-Q5_K_M.gguf"),
        &multi_size_list,
    );
    assert_eq!(matched_multi, Some(mmproj_e2b));

    Ok(())
}

#[test]
fn test_find_matching_draft_heuristics() -> TestResult {
    // Given a main model path and multiple draft model options
    // When find_matching_draft is called
    // Then helper tags (assistant, draft, mtp, etc.) are ignored and correct matching draft path is selected

    let draft_a = PathBuf::from("gemma-2-draft.gguf");
    let draft_b = PathBuf::from("llama-3-1b-it-draft-q8_0.gguf");
    let draft_c = PathBuf::from("Qwen2.5-1.5B-Instruct-Draft-Q4_K_M.gguf");
    let drafts = vec![draft_a.clone(), draft_b.clone(), draft_c.clone()];

    // 1. Match based on remaining tokens: "gemma-2-9b-it" matches "gemma-2-draft"
    let matched = find_matching_draft(&PathBuf::from("gemma-2-9b-it.gguf"), &drafts);
    assert_eq!(matched, Some(draft_a));

    // 2. Unmatched returns None
    let matched_none = find_matching_draft(&PathBuf::from("mistral-7b.gguf"), &drafts);
    assert_eq!(matched_none, None);

    // 3. Match with sizes and quantization (Llama family): "llama-3-8b-instruct-q4_k_m.gguf" matches "llama-3-1b-it-draft-q8_0.gguf"
    let matched_llama =
        find_matching_draft(&PathBuf::from("llama-3-8b-instruct-q4_k_m.gguf"), &drafts);
    assert_eq!(matched_llama, Some(draft_b));

    // 4. Match with sizes and quantization (Qwen family): "Qwen2.5-7B-Instruct-Q8_0.gguf" matches "Qwen2.5-1.5B-Instruct-Draft-Q4_K_M.gguf"
    let matched_qwen =
        find_matching_draft(&PathBuf::from("Qwen2.5-7B-Instruct-Q8_0.gguf"), &drafts);
    assert_eq!(matched_qwen, Some(draft_c));

    Ok(())
}

#[test]
fn test_discover_presets_from_ini_filtering() -> TestResult {
    // Given an INI configuration containing active models, draft configurations, and global section
    // When calling discover_presets_from_ini
    // Then presets are read and returned alphabetically, excluding draft-only presets and the global "*" section

    let dir = tempdir()?;
    let path = dir.path().join("models-preset.ini");

    let content = r#"
        [*]
        flash-attn = auto

        [alpha-model]
        model = models/alpha-model.gguf

        [gemma-2-9b]
        model = models/gemma-2-9b.gguf

        [gemma-2-draft]
        model = models/gemma-2-draft.gguf
        is-draft = true

        [llama-3-8b]
        model = models/llama-3-8b.gguf
    "#;

    File::create(&path)?.write_all(content.as_bytes())?;

    let presets = discover_presets_from_ini(&path);
    assert_eq!(presets.len(), 3);

    // Verify ordering is alphabetical, excluding draft and *
    assert_eq!(presets[0].0, "alpha-model");
    assert_eq!(presets[0].1, PathBuf::from("models/alpha-model.gguf"));
    assert_eq!(presets[1].0, "gemma-2-9b");
    assert_eq!(presets[1].1, PathBuf::from("models/gemma-2-9b.gguf"));
    assert_eq!(presets[2].0, "llama-3-8b");
    assert_eq!(presets[2].1, PathBuf::from("models/llama-3-8b.gguf"));

    // File missing check
    let missing_path = dir.path().join("missing-presets.ini");
    assert!(discover_presets_from_ini(&missing_path).is_empty());

    Ok(())
}

#[test]
fn test_generate_presets_ini_generation() -> TestResult {
    // Given a mock models folder structure containing GGUFs, custom TOML configs, draft models, and mmproj files
    // When generating a presets INI file using generate_presets_ini
    // Then a correct models-preset.ini file is generated containing merged parameters, formatted keys, draft and vision mappings

    let dir = tempdir()?;
    let models_dir = dir.path().join("models");
    fs::create_dir(&models_dir)?;

    // 1. Create main model
    let main_model_path = models_dir.join("gemma-2-9b-it.gguf");
    fs::write(&main_model_path, "main model binary content")?;

    // Create main model TOML config
    let main_toml_path = models_dir.join("gemma-2-9b-it.toml");
    let main_toml_content = r#"
        [llama-herd]
        is-default = true
        total-layers = 42
        spec-type = "mtp"

        [llama-server-long]
        ctx-size = "8k"
        temp = 0.7
        slot-prompt-similarity = 0.9

        [llama-server-short]
        sps = 0.85
    "#;
    fs::write(&main_toml_path, main_toml_content)?;

    // 2. Create draft model
    let draft_model_path = models_dir.join("gemma-draft.gguf");
    fs::write(&draft_model_path, "draft model binary content")?;

    // Create draft model TOML config specifying it is a draft
    let draft_toml_path = models_dir.join("gemma-draft.toml");
    let draft_toml_content = r#"
        [llama-herd]
        is-draft = true
        total-layers = 8

        [llama-server-long]
        spec-type = "mtp"
        spec-draft-n-max = 5
    "#;
    fs::write(&draft_toml_path, draft_toml_content)?;

    // 3. Create mmproj vision model
    let mmproj_model_path = models_dir.join("gemma-mmproj.gguf");
    fs::write(&mmproj_model_path, "vision project binary content")?;

    // 4. Generate the preset
    let mut global_config = HashMap::new();
    global_config.insert("kv_quant".to_owned(), serde_json::json!("q4_k"));

    let output_ini = generate_presets_ini(
        &models_dir,
        &dir.path().join("models-preset.ini"),
        &global_config,
    )
    .unwrap();
    assert!(output_ini.exists());

    let ini_content = fs::read_to_string(&output_ini)?;

    // Verify sections and values
    // Must contain global section
    assert!(ini_content.contains("[*]"));
    assert!(ini_content.contains("cache-type-k = q4_k"));
    assert!(ini_content.contains("cache-type-v = q4_k"));

    // Must NOT contain a [default] section (obsolete duplicate default section removed)
    assert!(!ini_content.contains("[default]"));

    // Must contain the clean preset section
    assert!(ini_content.contains("[gemma-2-9b-it]"));

    // Must contain the generated draft-vision variations because both mmproj and draft exist
    assert!(ini_content.contains("[gemma-2-9b-vision-it]"));
    assert!(ini_content.contains("[gemma-2-9b-draft-it]"));
    assert!(ini_content.contains("[gemma-2-9b-draft-vision-it]"));

    // Verify properties mapped to INI format
    assert!(ini_content.contains("ctx-size = 8192")); // parsed "8k" -> 8192
    assert!(ini_content.contains("n-gpu-layers = auto")); // total-layers does not override auto NGL
    assert!(ini_content.contains("temp = 0.7"));

    // Verify passthrough formatting
    assert!(ini_content.contains("sps = 0.85")); // s-sps -> sps
    assert!(ini_content.contains("slot-prompt-similarity = 0.9"));

    // Verify mmproj vision path mapping
    assert!(ini_content.contains("mmproj ="));

    // Verify draft speculative decoding mapping
    assert!(ini_content.contains("model-draft ="));
    assert!(ini_content.contains("spec-type = draft-mtp")); // mtp mapped to draft-mtp
    assert!(ini_content.contains("gpu-layers-draft = auto"));
    assert!(ini_content.contains("spec-draft-n-max = 5"));

    Ok(())
}

#[test]
fn test_generate_presets_hyphenated_keys() {
    let dir = tempfile::tempdir().unwrap();
    let models_dir = dir.path().join("models");
    std::fs::create_dir(&models_dir).unwrap();

    let model_path = models_dir.join("test-model.gguf");
    std::fs::write(&model_path, "dummy").unwrap();

    let config_path = models_dir.join("test-model.toml");
    std::fs::write(
        &config_path,
        "[llama-herd]\ntotal-layers = 32\n\n[llama-server-long]\nctx-size = \"8k\"\n",
    )
    .unwrap();

    let global_config = std::collections::HashMap::new();
    let output_path = generate_presets_ini(
        &models_dir,
        &dir.path().join("models-preset.ini"),
        &global_config,
    )
    .unwrap();

    assert!(output_path.exists());
    let content = std::fs::read_to_string(output_path).unwrap();
    assert!(!content.contains("[default]"));
    assert!(content.contains("[test-model]"));
    assert!(content.contains("ctx-size = 8192"));
    assert!(content.contains("n-gpu-layers = auto"));
}

#[test]
fn test_generate_presets_draft_hyphenated_keys() {
    let dir = tempfile::tempdir().unwrap();
    let models_dir = dir.path().join("models");
    std::fs::create_dir(&models_dir).unwrap();

    let model_path = models_dir.join("main-model.gguf");
    std::fs::write(&model_path, "dummy").unwrap();

    let draft_path = models_dir.join("draft-model.gguf");
    std::fs::write(&draft_path, "dummy").unwrap();

    let draft_config_path = models_dir.join("draft-model.toml");
    std::fs::write(
        &draft_config_path,
        "[llama-herd]\nis-draft = true\ntotal-layers = 4\n\n[llama-server-long]\nspec-type = \"mtp\"\n",
    )
    .unwrap();

    let global_config = std::collections::HashMap::new();
    let output_path = generate_presets_ini(
        &models_dir,
        &dir.path().join("models-preset.ini"),
        &global_config,
    )
    .unwrap();

    let content = std::fs::read_to_string(output_path).unwrap();
    assert!(content.contains("model-draft ="));
    assert!(content.contains("spec-type = draft-mtp"));
    assert!(content.contains("gpu-layers-draft = auto"));
}

#[test]
fn test_generate_presets_custom_draft_ngl() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let models_dir = dir.path().join("models");
    std::fs::create_dir(&models_dir)?;

    let model_path = models_dir.join("main-model.gguf");
    std::fs::write(&model_path, "dummy")?;

    let draft_path = models_dir.join("draft-model.gguf");
    std::fs::write(&draft_path, "dummy")?;

    let draft_config_path = models_dir.join("draft-model.toml");
    std::fs::write(
        &draft_config_path,
        "[llama-herd]\nis-draft = true\ntotal-layers = 10\n\n[llama-server-long]\ngpu-layers-draft = \"--2\"\n",
    )?;

    let global_config = std::collections::HashMap::new();
    let output_path = generate_presets_ini(
        &models_dir,
        &dir.path().join("models-preset.ini"),
        &global_config,
    )?;

    let content = std::fs::read_to_string(output_path)?;
    // Check that the calculated value (10 - 2 = 8) is generated
    assert!(content.contains("gpu-layers-draft = 8"));
    Ok(())
}

#[test]
fn test_generate_presets_tensor_split_and_fit() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let models_dir = dir.path().join("models");
    std::fs::create_dir(&models_dir)?;

    let model_path = models_dir.join("ts-model.gguf");
    std::fs::write(&model_path, "dummy")?;

    let config_path = models_dir.join("ts-model.toml");
    std::fs::write(
        &config_path,
        "[llama-server-long]\ntensor-split = \"1,2\"\nfit = \"on\"\nfitt = 2048\n",
    )?;

    let global_config = std::collections::HashMap::new();
    let output_path = generate_presets_ini(
        &models_dir,
        &dir.path().join("models-preset.ini"),
        &global_config,
    )?;

    let content = std::fs::read_to_string(output_path)?;
    assert!(!content.contains("[default]"));
    assert!(content.contains("[ts-model]"));
    assert!(content.contains("tensor-split = 1,2"));
    assert!(content.contains("fit = on"));
    assert!(content.contains("fitt = 2048"));
    Ok(())
}

#[test]
fn test_generate_presets_with_variants_single_string() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let models_dir = dir.path().join("models");
    fs::create_dir(&models_dir)?;

    let main_model = models_dir.join("gemma-2-9b-it.gguf");
    fs::write(&main_model, "main")?;

    let main_toml = models_dir.join("gemma-2-9b-it.toml");
    fs::write(&main_toml, "[llama-herd]\nvariants = \"draft-vision\"\n")?;

    let draft_model = models_dir.join("gemma-draft.gguf");
    fs::write(&draft_model, "draft")?;
    let draft_toml = models_dir.join("gemma-draft.toml");
    fs::write(&draft_toml, "[llama-herd]\nis-draft = true\n")?;

    let mmproj_model = models_dir.join("gemma-mmproj.gguf");
    fs::write(&mmproj_model, "vision")?;

    let global_config = HashMap::new();
    let output_path = generate_presets_ini(
        &models_dir,
        &dir.path().join("models-preset.ini"),
        &global_config,
    )?;

    let content = fs::read_to_string(output_path)?;
    assert!(content.contains("[gemma-2-9b-draft-vision-it]"));
    assert!(!content.contains("[gemma-2-9b-it]"));
    assert!(!content.contains("[gemma-2-9b-draft-it]"));
    assert!(!content.contains("[gemma-2-9b-vision-it]"));
    Ok(())
}

#[test]
fn test_generate_presets_with_variants_array() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let models_dir = dir.path().join("models");
    fs::create_dir(&models_dir)?;

    let main_model = models_dir.join("gemma-2-9b-it.gguf");
    fs::write(&main_model, "main")?;

    let main_toml = models_dir.join("gemma-2-9b-it.toml");
    fs::write(
        &main_toml,
        "[llama-herd]\nvariants = [\"base\", \"draft-vision\"]\n",
    )?;

    let draft_model = models_dir.join("gemma-draft.gguf");
    fs::write(&draft_model, "draft")?;
    let draft_toml = models_dir.join("gemma-draft.toml");
    fs::write(&draft_toml, "[llama-herd]\nis-draft = true\n")?;

    let mmproj_model = models_dir.join("gemma-mmproj.gguf");
    fs::write(&mmproj_model, "vision")?;

    let global_config = HashMap::new();
    let output_path = generate_presets_ini(
        &models_dir,
        &dir.path().join("models-preset.ini"),
        &global_config,
    )?;

    let content = fs::read_to_string(output_path)?;
    assert!(content.contains("[gemma-2-9b-it]"));
    assert!(content.contains("[gemma-2-9b-draft-vision-it]"));
    assert!(!content.contains("[gemma-2-9b-draft-it]"));
    assert!(!content.contains("[gemma-2-9b-vision-it]"));
    Ok(())
}

#[test]
fn test_generate_presets_with_variants_fallback_base() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let models_dir = dir.path().join("models");
    fs::create_dir(&models_dir)?;

    let main_model = models_dir.join("gemma-2-9b-it.gguf");
    fs::write(&main_model, "main")?;

    let main_toml = models_dir.join("gemma-2-9b-it.toml");
    fs::write(&main_toml, "[llama-herd]\nvariants = \"draft-vision\"\n")?;

    // Neither draft nor mmproj files exist

    let global_config = HashMap::new();
    let output_path = generate_presets_ini(
        &models_dir,
        &dir.path().join("models-preset.ini"),
        &global_config,
    )?;

    let content = fs::read_to_string(output_path)?;
    assert!(content.contains("[gemma-2-9b-it]"));
    assert!(!content.contains("[gemma-2-9b-draft-vision-it]"));
    assert!(!content.contains("[gemma-2-9b-draft-it]"));
    assert!(!content.contains("[gemma-2-9b-vision-it]"));
    Ok(())
}

#[test]
fn test_custom_name_in_generated_presets() {
    let temp = tempfile::tempdir().unwrap();
    let models_dir = temp.path().join("models");
    std::fs::create_dir_all(&models_dir).unwrap();

    let model_path = models_dir.join("MyModel-7B.Q4_K_M.gguf");
    std::fs::write(&model_path, b"dummy").unwrap();

    let toml_content = r#"
[llama-herd]
variants = ["base"]

[llama-herd.custom-name]
base = "Renamed-Base"
"#;
    std::fs::write(models_dir.join("MyModel-7B.Q4_K_M.toml"), toml_content).unwrap();

    let ini_path = temp.path().join("models-preset.ini");
    let global_config = std::collections::HashMap::new();

    let _ = llama_herd::discovery::generate_presets_ini(&models_dir, &ini_path, &global_config)
        .unwrap();
    let content = std::fs::read_to_string(&ini_path).unwrap();

    assert!(content.contains("[Renamed-Base]"));
    assert!(!content.contains("[default]"));
}

#[test]
fn test_custom_name_all_variants_and_fallback() {
    let temp = tempfile::tempdir().unwrap();
    let models_dir = temp.path().join("models");
    std::fs::create_dir_all(&models_dir).unwrap();

    let model_path = models_dir.join("MyModel-7B.Q4_K_M.gguf");
    std::fs::write(&model_path, b"dummy").unwrap();

    let draft_path = models_dir.join("MyModel-Draft.gguf");
    std::fs::write(&draft_path, b"draft").unwrap();

    let mmproj_path = models_dir.join("MyModel-mmproj.gguf");
    std::fs::write(&mmproj_path, b"vision").unwrap();

    let draft_toml = r#"
[llama-herd]
is-draft = true
"#;
    std::fs::write(models_dir.join("MyModel-Draft.toml"), draft_toml).unwrap();

    let toml_content = r#"
[llama-herd]
variants = ["base", "draft", "vision", "draft-vision"]

[llama-herd.custom-name]
base = "Custom-Base"
draft = "Custom-Draft"
# vision is deliberately omitted to test fallback!
draft-vision = "Custom-Draft-Vision"
"#;
    std::fs::write(models_dir.join("MyModel-7B.Q4_K_M.toml"), toml_content).unwrap();

    let ini_path = temp.path().join("models-preset.ini");
    let global_config = std::collections::HashMap::new();

    let _ = llama_herd::discovery::generate_presets_ini(&models_dir, &ini_path, &global_config)
        .unwrap();
    let content = std::fs::read_to_string(&ini_path).unwrap();

    assert!(content.contains("[Custom-Base]"));
    assert!(content.contains("[Custom-Draft]"));
    assert!(content.contains("[Custom-Draft-Vision]"));
    // vision omitted from custom-name falls back to auto-generated suffix:
    assert!(content.contains("[MyModel-7B-vision-Q4_K_M]"));
    assert!(!content.contains("[default]"));
}

#[test]
fn test_custom_name_shorthand_string() {
    let temp = tempfile::tempdir().unwrap();
    let models_dir = temp.path().join("models");
    std::fs::create_dir_all(&models_dir).unwrap();

    let model_path = models_dir.join("MyModel-7B.Q4_K_M.gguf");
    std::fs::write(&model_path, b"dummy").unwrap();

    let toml_content = r#"
[llama-herd]
custom-name = "Shorthand-Base"
"#;
    std::fs::write(models_dir.join("MyModel-7B.Q4_K_M.toml"), toml_content).unwrap();

    let ini_path = temp.path().join("models-preset.ini");
    let global_config = std::collections::HashMap::new();

    let _ = llama_herd::discovery::generate_presets_ini(&models_dir, &ini_path, &global_config)
        .unwrap();
    let content = std::fs::read_to_string(&ini_path).unwrap();

    assert!(content.contains("[Shorthand-Base]"));
    assert!(!content.contains("[default]"));
}

#[test]
fn test_generate_presets_ini_excludes_hidden_models() {
    let temp_dir = tempfile::tempdir().unwrap();
    let models_dir = temp_dir.path();
    let gguf_active = models_dir.join("active-model.gguf");
    let toml_active = models_dir.join("active-model.toml");
    let gguf_hidden = models_dir.join("hidden-model.gguf");
    let toml_hidden = models_dir.join("hidden-model.toml");

    std::fs::write(&gguf_active, b"fake gguf").unwrap();
    std::fs::write(&toml_active, b"[llama-herd]\nhidden = false\n").unwrap();
    std::fs::write(&gguf_hidden, b"fake gguf").unwrap();
    std::fs::write(&toml_hidden, b"[llama-herd]\nhidden = true\n").unwrap();

    let output_ini = models_dir.join("models-preset.ini");
    let global_config = std::collections::HashMap::new();
    let _ = generate_presets_ini(models_dir, &output_ini, &global_config).unwrap();

    let ini_content = std::fs::read_to_string(&output_ini).unwrap();
    assert!(ini_content.contains("active-model"));
    assert!(!ini_content.contains("hidden-model"));

    let hidden_presets = discover_hidden_presets(models_dir);
    assert_eq!(hidden_presets.len(), 1);
    assert_eq!(hidden_presets[0].1, gguf_hidden);
}

#[test]
fn test_discover_hidden_presets_respects_aliases_and_root_keys() {
    let temp_dir = tempfile::tempdir().unwrap();
    let models_dir = temp_dir.path();

    // 1. [llama-herd] is-hidden = true
    let m1 = models_dir.join("model-lh-ishidden.gguf");
    std::fs::write(&m1, b"dummy").unwrap();
    std::fs::write(
        models_dir.join("model-lh-ishidden.toml"),
        b"[llama-herd]\nis-hidden = true\n",
    )
    .unwrap();

    // 2. root hidden = true
    let m2 = models_dir.join("model-root-hidden.gguf");
    std::fs::write(&m2, b"dummy").unwrap();
    std::fs::write(
        models_dir.join("model-root-hidden.toml"),
        b"hidden = true\n",
    )
    .unwrap();

    // 3. root is-hidden = true
    let m3 = models_dir.join("model-root-ishidden.gguf");
    std::fs::write(&m3, b"dummy").unwrap();
    std::fs::write(
        models_dir.join("model-root-ishidden.toml"),
        b"is-hidden = true\n",
    )
    .unwrap();

    // 4. visible model
    let m4 = models_dir.join("model-visible.gguf");
    std::fs::write(&m4, b"dummy").unwrap();

    let output_ini = models_dir.join("models-preset.ini");
    let global_config = std::collections::HashMap::new();
    let _ = generate_presets_ini(models_dir, &output_ini, &global_config).unwrap();

    let ini_content = std::fs::read_to_string(&output_ini).unwrap();
    assert!(ini_content.contains("model-visible"));
    assert!(!ini_content.contains("model-lh-ishidden"));
    assert!(!ini_content.contains("model-root-hidden"));
    assert!(!ini_content.contains("model-root-ishidden"));

    let hidden_presets = discover_hidden_presets(models_dir);
    assert_eq!(hidden_presets.len(), 3);
    let hidden_paths: Vec<_> = hidden_presets.into_iter().map(|(_, p)| p).collect();
    assert!(hidden_paths.contains(&m1));
    assert!(hidden_paths.contains(&m2));
    assert!(hidden_paths.contains(&m3));
    assert!(!hidden_paths.contains(&m4));
}

#[test]
fn test_discover_hidden_presets_skips_drafts_and_mmproj() {
    let temp_dir = tempfile::tempdir().unwrap();
    let models_dir = temp_dir.path();

    // Hidden draft model: should be skipped from hidden presets
    let draft_gguf = models_dir.join("draft-model.gguf");
    std::fs::write(&draft_gguf, b"dummy").unwrap();
    std::fs::write(
        models_dir.join("draft-model.toml"),
        b"[llama-herd]\nhidden = true\nis-draft = true\n",
    )
    .unwrap();

    // Hidden mmproj model: should be skipped from hidden presets
    let mmproj_gguf = models_dir.join("model-mmproj-f16.gguf");
    std::fs::write(&mmproj_gguf, b"dummy").unwrap();
    std::fs::write(
        models_dir.join("model-mmproj-f16.toml"),
        b"[llama-herd]\nhidden = true\n",
    )
    .unwrap();

    // Regular hidden model
    let hidden_gguf = models_dir.join("regular-hidden.gguf");
    std::fs::write(&hidden_gguf, b"dummy").unwrap();
    std::fs::write(
        models_dir.join("regular-hidden.toml"),
        b"[llama-herd]\nhidden = true\n",
    )
    .unwrap();

    let hidden_presets = discover_hidden_presets(models_dir);
    assert_eq!(hidden_presets.len(), 1);
    assert_eq!(hidden_presets[0].1, hidden_gguf);
}

#[test]
fn test_generate_presets_ini_with_load_mode_moe_and_spec_options() {
    let temp_dir = tempdir().unwrap();
    let models_dir = temp_dir.path();

    let main_gguf = models_dir.join("main-model.gguf");
    fs::write(&main_gguf, b"dummy main").unwrap();
    fs::write(
        models_dir.join("main-model.toml"),
        r#"
[llama-server-long]
load-mode = "mmap+mlock"
moe-cache-mib = 1024
"#,
    )
    .unwrap();

    let draft_gguf = models_dir.join("main-model-draft.gguf");
    fs::write(&draft_gguf, b"dummy draft").unwrap();
    fs::write(
        models_dir.join("main-model-draft.toml"),
        r#"
[llama-herd]
is-draft = true
total-layers = 16

[llama-server-long]
spec-type = "draft-mtp"
spec-draft-n-max = 5
spec-draft-p-min = 0.85
spec-draft-n-ubatch = 16
spec-draft-sampling = "probabilistic"
"#,
    )
    .unwrap();

    let ini_path = models_dir.join("models-preset.ini");
    let res = generate_presets_ini(models_dir, &ini_path, &HashMap::new());
    assert!(res.is_ok());

    let content = fs::read_to_string(&ini_path).unwrap();
    assert!(content.contains("load-mode = mmap+mlock"));
    assert!(content.contains("moe-cache-mib = 1024"));
    assert!(content.contains("spec-draft-n-ubatch = 16"));
    assert!(content.contains("spec-draft-sampling = probabilistic"));
}

#[test]
fn test_generate_presets_ini_with_variant_overrides() {
    let temp_dir = tempdir().unwrap();
    let models_dir = temp_dir.path();

    let main_gguf = models_dir.join("my-model.gguf");
    fs::write(&main_gguf, b"dummy main").unwrap();

    let mmproj_gguf = models_dir.join("my-model-mmproj-f16.gguf");
    fs::write(&mmproj_gguf, b"dummy mmproj").unwrap();

    let draft_gguf = models_dir.join("my-model-draft.gguf");
    fs::write(&draft_gguf, b"dummy draft").unwrap();
    fs::write(
        models_dir.join("my-model-draft.toml"),
        r#"
[llama-herd]
is-draft = true
"#,
    )
    .unwrap();

    fs::write(
        models_dir.join("my-model.toml"),
        r#"
[llama-herd]
variants = ["base", "draft-vision"]

[llama-server-long]
ctx-size = "64k"
n-gpu-layers = 33

[llama-herd.variant-overrides.draft-vision]
ctx-size = "32k"
n-gpu-layers = 20
"#,
    )
    .unwrap();

    let ini_path = models_dir.join("models-preset.ini");
    let res = generate_presets_ini(models_dir, &ini_path, &HashMap::new());
    assert!(res.is_ok());

    let content = fs::read_to_string(&ini_path).unwrap();
    let sections = llama_herd::config::parse_settings_ini(&content);

    let base_sec = sections
        .get("my-model")
        .expect("Expected base preset section");
    assert_eq!(base_sec.get("ctx-size").map(String::as_str), Some("65536"));
    assert_eq!(base_sec.get("n-gpu-layers").map(String::as_str), Some("33"));

    let dv_sec = sections
        .get("my-draft-vision-model")
        .expect("Expected draft-vision preset section");
    assert_eq!(dv_sec.get("ctx-size").map(String::as_str), Some("32768"));
    assert_eq!(dv_sec.get("n-gpu-layers").map(String::as_str), Some("20"));
}

#[test]
fn test_v1_speculative_types_and_ple_sidecar_filtering() {
    use llama_herd::discovery::{
        default_spec_type_for_draft, is_auxiliary_sidecar_filename, is_draft_sidecar_filename,
    };

    assert!(is_draft_sidecar_filename("dflash2-qwen3-8b-q8_0"));
    assert!(is_draft_sidecar_filename("lilicorr-qwen3-8b-q8_0"));
    assert!(!is_draft_sidecar_filename("ple-gemma-4-e4b-q4_k_m"));

    assert!(is_auxiliary_sidecar_filename("ple-gemma-4-e4b-q4_k_m"));
    assert!(is_auxiliary_sidecar_filename("gemma-4-e4b-ple-q4_k_m"));
    assert!(!is_auxiliary_sidecar_filename("gemma-4-26b-it-q4_k_m"));

    assert_eq!(
        default_spec_type_for_draft(std::path::Path::new("dflash2-qwen3-8b.gguf")),
        "draft-dflash2"
    );
    assert_eq!(
        default_spec_type_for_draft(std::path::Path::new("lilicorr-qwen3-8b.gguf")),
        "draft-lilicorr"
    );

    let temp_dir = tempdir().unwrap();
    let models_dir = temp_dir.path();
    fs::write(models_dir.join("gemma-4-e4b-it-Q4_K_M.gguf"), b"main").unwrap();
    fs::write(models_dir.join("ple-gemma-4-e4b-it-Q4_K_M.gguf"), b"ple").unwrap();

    let ini_path = models_dir.join("models-preset.ini");
    generate_presets_ini(models_dir, &ini_path, &HashMap::new()).unwrap();
    let content = fs::read_to_string(&ini_path).unwrap();
    let sections = llama_herd::config::parse_settings_ini(&content);

    assert!(sections.contains_key("gemma-4-e4b-it-Q4_K_M"));
    assert!(!sections.contains_key("ple-gemma-4-e4b-it-Q4_K_M"));
}

#[test]
fn test_clean_model_id_preserves_family_names_and_strips_modern_quants() {
    use llama_herd::discovery::{
        clean_model_id, find_matching_draft, find_matching_mmproj, insert_variant_suffix,
        is_secondary_gguf_shard,
    };
    use std::path::{Path, PathBuf};

    let m1 = clean_model_id(Path::new("mistral7b_q4_k_m.gguf"));
    assert!(!m1.contains("mistra-l"), "got {m1}");
    assert!(
        m1.to_ascii_lowercase().starts_with("mistral-7b"),
        "got {m1}"
    );

    let m2 = clean_model_id(Path::new("qwen2b.GGUF"));
    assert!(!m2.contains("qwe-n"), "got {m2}");
    assert_eq!(m2, "qwen-2b");

    // Underscore-delimited size & modern quant stripping in mmproj/draft pairing
    let model = Path::new("Qwen3_30B_A3B_UD_IQ3_XXS.GGUF");
    let mmproj = PathBuf::from("Qwen3-30B-A3B-mmproj-BF16.gguf");
    assert_eq!(
        find_matching_mmproj(model, std::slice::from_ref(&mmproj)),
        Some(mmproj)
    );

    let draft = PathBuf::from("Qwen3_0.6B_Draft_NVFP4.gguf");
    assert_eq!(
        find_matching_draft(model, std::slice::from_ref(&draft)),
        Some(draft)
    );

    assert!(is_secondary_gguf_shard("model-00002-of-00005.gguf"));
    assert!(is_secondary_gguf_shard("model-00002-of-00005.GGUF"));
    assert!(!is_secondary_gguf_shard("model-00001-of-00005.gguf"));

    let suffixed = insert_variant_suffix("llama3", "vision");
    assert_eq!(suffixed, "llama3-vision");
}

#[test]
fn test_discovery_honors_mmproj_none_and_comma_variants_and_avoids_duplicate_sections() {
    use llama_herd::discovery::{parse_variants_value, sanitize_ini_value};

    // Sub-fixture A: mmproj = "none" disables auto-pairing and vision variant generation
    let dir_a = tempdir().expect("tempdir a");
    let m_a = dir_a.path().join("model.gguf");
    let mm_a = dir_a.path().join("model-mmproj-BF16.gguf");
    fs::write(&m_a, b"GGUF").expect("gguf");
    fs::write(&mm_a, b"GGUF").expect("mmproj");
    fs::write(
        dir_a.path().join("model.toml"),
        "[llama-herd]\nmmproj = \"none\"\n",
    )
    .expect("toml");

    let ini_a_path = dir_a.path().join("models-preset.ini");
    generate_presets_ini(dir_a.path(), &ini_a_path, &HashMap::new()).expect("generate a");
    let ini_a = fs::read_to_string(&ini_a_path).expect("read ini a");
    assert!(
        !ini_a.contains("mmproj ="),
        "mmproj='none' must disable auto-pairing: {ini_a}"
    );
    assert!(
        !ini_a.contains("-vision"),
        "mmproj='none' must disable vision variant: {ini_a}"
    );
    // Unconfigured sampling defaults must not be forced into INI
    assert!(
        !ini_a.contains("\ntemp ="),
        "unexpected forced temp: {ini_a}"
    );
    assert!(
        !ini_a.contains("\ntop-p ="),
        "unexpected forced top-p: {ini_a}"
    );
    assert!(
        !ini_a.contains("\ntop-k ="),
        "unexpected forced top-k: {ini_a}"
    );

    // Sub-fixture B: comma-separated variants = "base, vision" + duplicate section deduplication
    let dir_b = tempdir().expect("tempdir b");
    let m_b = dir_b.path().join("model.gguf");
    let m_b_collision = dir_b.path().join("model-vision.gguf");
    let m_b_shard2 = dir_b.path().join("model-00002-of-00002.gguf");
    let mm_b = dir_b.path().join("model-mmproj-BF16.gguf");
    fs::write(&m_b, b"GGUF").expect("gguf");
    fs::write(&m_b_collision, b"GGUF").expect("collision gguf");
    fs::write(&m_b_shard2, b"GGUF").expect("shard2");
    fs::write(&mm_b, b"GGUF").expect("mmproj");
    fs::write(
        dir_b.path().join("model.toml"),
        "[llama-herd]\nvariants = \"base, vision\"\n[llama-server-long]\nspec-type = \"ngram-simple\"\n",
    )
    .expect("toml");

    let ini_b_path = dir_b.path().join("models-preset.ini");
    generate_presets_ini(dir_b.path(), &ini_b_path, &HashMap::new()).expect("generate b");
    let ini_b = fs::read_to_string(&ini_b_path).expect("read ini b");
    let vision_header_count = ini_b.matches("[model-vision]").count();
    assert_eq!(
        vision_header_count, 1,
        "comma-separated variants must expand [model-vision] and deduplicate collisions: {ini_b}"
    );
    assert!(
        !ini_b.contains("00002-of-00002"),
        "secondary shard must be skipped: {ini_b}"
    );
    assert!(
        ini_b.contains("spec-type = ngram-simple"),
        "draftless ngram-* spec-type must be preserved: {ini_b}"
    );

    assert_eq!(
        parse_variants_value(Some(&serde_json::json!("base, vision"))),
        vec!["base", "vision"]
    );
    assert_eq!(sanitize_ini_value("safe\n[injected]\nfoo=bar"), None);
    assert_eq!(sanitize_ini_value("ok-val"), Some("ok-val".to_owned()));

    // Missing directory must propagate error rather than returning empty silently
    let missing_dir = dir_b.path().join("does-not-exist");
    assert!(generate_presets_ini(&missing_dir, &ini_b_path, &HashMap::new()).is_err());
}

#[test]
fn test_total_layers_only_used_for_double_minus_delta() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let models_dir = dir.path().join("models");
    fs::create_dir(&models_dir)?;

    // Main models: omitted ngl, explicit ngl = "auto", and delta ngl = "--10"
    fs::write(models_dir.join("omitted-ngl.gguf"), b"GGUF")?;
    fs::write(
        models_dir.join("omitted-ngl.toml"),
        "[llama-herd]\ntotal-layers = 61\n",
    )?;

    fs::write(models_dir.join("auto-ngl.gguf"), b"GGUF")?;
    fs::write(
        models_dir.join("auto-ngl.toml"),
        "[llama-herd]\ntotal-layers = 61\n[llama-server-long]\nngl = \"auto\"\n",
    )?;

    fs::write(models_dir.join("delta-ngl.gguf"), b"GGUF")?;
    fs::write(
        models_dir.join("delta-ngl.toml"),
        "[llama-herd]\ntotal-layers = 61\n[llama-server-long]\nngl = \"--10\"\n",
    )?;

    // Draft pairing check: draft with explicit "auto" and draft with delta "--2"
    fs::write(models_dir.join("main-with-draft-auto.gguf"), b"GGUF")?;
    fs::write(models_dir.join("draft-auto.gguf"), b"GGUF")?;
    fs::write(
        models_dir.join("draft-auto.toml"),
        "[llama-herd]\nis-draft = true\ntotal-layers = 8\n[llama-server-long]\nngl = \"auto\"\n",
    )?;
    fs::write(
        models_dir.join("main-with-draft-auto.toml"),
        "[llama-herd]\ndraft = \"draft-auto.gguf\"\ntotal-layers = 32\n",
    )?;

    fs::write(models_dir.join("main-with-draft-delta.gguf"), b"GGUF")?;
    fs::write(models_dir.join("draft-delta.gguf"), b"GGUF")?;
    fs::write(
        models_dir.join("draft-delta.toml"),
        "[llama-herd]\nis-draft = true\ntotal-layers = 8\n[llama-server-long]\nngl = \"--2\"\n",
    )?;
    fs::write(
        models_dir.join("main-with-draft-delta.toml"),
        "[llama-herd]\ndraft = \"draft-delta.gguf\"\ntotal-layers = 32\n",
    )?;

    let ini_path = dir.path().join("models-preset.ini");
    generate_presets_ini(&models_dir, &ini_path, &HashMap::new())?;
    let content = fs::read_to_string(&ini_path)?;
    let sections = llama_herd::config::parse_settings_ini(&content);

    assert_eq!(
        sections
            .get("omitted-ngl")
            .and_then(|s| s.get("n-gpu-layers"))
            .map(String::as_str),
        Some("auto"),
        "omitted ngl with total-layers must remain auto: {content}"
    );
    assert_eq!(
        sections
            .get("auto-ngl")
            .and_then(|s| s.get("n-gpu-layers"))
            .map(String::as_str),
        Some("auto"),
        "explicit ngl = \"auto\" with total-layers must remain auto: {content}"
    );
    assert_eq!(
        sections
            .get("delta-ngl")
            .and_then(|s| s.get("n-gpu-layers"))
            .map(String::as_str),
        Some("51"),
        "double-minus ngl = \"--10\" with total-layers = 61 must compute 51: {content}"
    );
    assert_eq!(
        sections
            .get("main-with-draft-draft-auto")
            .and_then(|s| s.get("gpu-layers-draft"))
            .map(String::as_str),
        Some("auto"),
        "draft explicit \"auto\" with total-layers must remain auto: {content}"
    );
    assert_eq!(
        sections
            .get("main-with-draft-draft-delta")
            .and_then(|s| s.get("gpu-layers-draft"))
            .map(String::as_str),
        Some("6"),
        "draft \"--2\" with total-layers = 8 must compute 6: {content}"
    );

    Ok(())
}

#[test]
fn test_generate_presets_ini_emits_global_and_per_preset_mmproj_device()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempdir()?;
    let models_dir = dir.path().join("models");
    fs::create_dir(&models_dir)?;

    // Model 1: has mmproj, [llama-server-long] mmproj-device = "none", no variant override
    fs::write(models_dir.join("vl-alpha.gguf"), b"GGUF")?;
    fs::write(models_dir.join("vl-alpha-mmproj-f16.gguf"), b"MMPROJ")?;
    fs::write(
        models_dir.join("vl-alpha.toml"),
        r#"
[llama-herd]
variants = ["base", "vision"]

[llama-server-long]
mmproj-device = "none"
"#,
    )?;

    // Model 2: has mmproj, [llama-server-long] mmproj-device = "none", variant override "CUDA0" for vision
    fs::write(models_dir.join("vl-beta.gguf"), b"GGUF")?;
    fs::write(models_dir.join("vl-beta-mmproj-f16.gguf"), b"MMPROJ")?;
    fs::write(
        models_dir.join("vl-beta.toml"),
        r#"
[llama-herd]
variants = ["base", "vision"]

[llama-server-long]
mmproj-device = "none"

[llama-herd.variant-overrides.vision]
mmproj-device = "CUDA0"
"#,
    )?;

    // Model 3: has mmproj, mmproj-device = "auto" (must omit mmproj-device in preset even when global is set)
    fs::write(models_dir.join("vl-gamma.gguf"), b"GGUF")?;
    fs::write(models_dir.join("vl-gamma-mmproj-f16.gguf"), b"MMPROJ")?;
    fs::write(
        models_dir.join("vl-gamma.toml"),
        r#"
[llama-herd]
variants = ["vision"]

[llama-server-long]
mmproj-device = "auto"
"#,
    )?;

    // Model 4: has mmproj, NO mmproj-device in TOML (inherits global mmproj-device into preset)
    fs::write(models_dir.join("vl-delta.gguf"), b"GGUF")?;
    fs::write(models_dir.join("vl-delta-mmproj-f16.gguf"), b"MMPROJ")?;
    fs::write(
        models_dir.join("vl-delta.toml"),
        r#"
[llama-herd]
variants = ["vision"]
"#,
    )?;

    // Model 5: has mmproj, mmproj-device = "NONE" (must normalize to lowercase "none")
    fs::write(models_dir.join("vl-epsilon.gguf"), b"GGUF")?;
    fs::write(models_dir.join("vl-epsilon-mmproj-f16.gguf"), b"MMPROJ")?;
    fs::write(
        models_dir.join("vl-epsilon.toml"),
        r#"
[llama-herd]
variants = ["vision"]

[llama-server-long]
mmproj-device = "NONE"
"#,
    )?;

    // Sub-case A: global mmproj-device = "CUDA1", global device = "none"
    let mut global_cfg = HashMap::new();
    global_cfg.insert("mmproj-device".to_owned(), serde_json::json!("CUDA1"));
    global_cfg.insert("device".to_owned(), serde_json::json!("none"));

    let ini_a_path = dir.path().join("models-preset-a.ini");
    generate_presets_ini(&models_dir, &ini_a_path, &global_cfg)?;
    let content_a = fs::read_to_string(&ini_a_path)?;
    let sections_a = llama_herd::config::parse_settings_ini(&content_a);

    assert!(
        !sections_a
            .get("*")
            .expect("[*] section")
            .contains_key("mmproj-device"),
        "[*] must not emit mmproj-device so per-model 'auto' can follow --device: {content_a}"
    );
    assert!(
        !content_a.contains("tensor-split"),
        "global device = \"none\" must suppress tensor-split in INI: {content_a}"
    );

    // Alpha base (non-vision) omits mmproj-device; Alpha vision emits mmproj-device = none
    let alpha_base = sections_a.get("vl-alpha").expect("vl-alpha base preset");
    assert!(
        !alpha_base.contains_key("mmproj-device"),
        "non-vision preset must omit mmproj-device: {alpha_base:?}"
    );
    let alpha_vision = sections_a
        .get("vl-vision-alpha")
        .expect("vl-vision-alpha preset");
    assert_eq!(
        alpha_vision.get("mmproj-device").map(String::as_str),
        Some("none"),
        "vision preset with mmproj-device=\"none\" must emit mmproj-device = none: {alpha_vision:?}"
    );

    // Beta base omits mmproj-device; Beta vision uses variant-override "CUDA0"
    let beta_base = sections_a.get("vl-beta").expect("vl-beta base preset");
    assert!(
        !beta_base.contains_key("mmproj-device"),
        "non-vision preset must omit mmproj-device: {beta_base:?}"
    );
    let beta_vision = sections_a
        .get("vl-vision-beta")
        .expect("vl-vision-beta preset");
    assert_eq!(
        beta_vision.get("mmproj-device").map(String::as_str),
        Some("CUDA0"),
        "vision variant override must emit mmproj-device = CUDA0: {beta_vision:?}"
    );

    // Gamma vision with mmproj-device = "auto" omits mmproj-device even when global is "CUDA1"
    let gamma_vision = sections_a
        .get("vl-vision-gamma")
        .expect("vl-vision-gamma preset");
    assert!(
        !gamma_vision.contains_key("mmproj-device"),
        "preset with mmproj-device=\"auto\" must omit mmproj-device: {gamma_vision:?}"
    );

    // Delta vision with no mmproj-device inherits global "CUDA1"
    let delta_vision = sections_a
        .get("vl-vision-delta")
        .expect("vl-vision-delta preset");
    assert_eq!(
        delta_vision.get("mmproj-device").map(String::as_str),
        Some("CUDA1"),
        "vision preset without mmproj-device must inherit global CUDA1: {delta_vision:?}"
    );

    // Epsilon vision with mmproj-device = "NONE" normalizes to lowercase "none"
    let epsilon_vision = sections_a
        .get("vl-vision-epsilon")
        .expect("vl-vision-epsilon preset");
    assert_eq!(
        epsilon_vision.get("mmproj-device").map(String::as_str),
        Some("none"),
        "vision preset with mmproj-device=\"NONE\" must normalize to none: {epsilon_vision:?}"
    );

    // Sub-case B: global mmproj-device = "auto" omits mmproj-device in [*] and inheriting presets
    let mut global_auto = HashMap::new();
    global_auto.insert("mmproj-device".to_owned(), serde_json::json!("auto"));
    let ini_b_path = dir.path().join("models-preset-b.ini");
    generate_presets_ini(&models_dir, &ini_b_path, &global_auto)?;
    let content_b = fs::read_to_string(&ini_b_path)?;
    let sections_b = llama_herd::config::parse_settings_ini(&content_b);
    assert!(
        !sections_b
            .get("*")
            .expect("[*] section")
            .contains_key("mmproj-device"),
        "[*] must omit mmproj-device when global mmproj-device=\"auto\": {content_b}"
    );
    assert!(
        !sections_b
            .get("vl-vision-delta")
            .expect("vl-vision-delta preset")
            .contains_key("mmproj-device"),
        "inheriting preset must omit mmproj-device when global mmproj-device=\"auto\": {content_b}"
    );

    // Sub-case C: global mmproj-device = "NONE" normalizes to lowercase "none" on inheriting preset
    let mut global_none_upper = HashMap::new();
    global_none_upper.insert("mmproj-device".to_owned(), serde_json::json!("NONE"));
    let ini_c_path = dir.path().join("models-preset-c.ini");
    generate_presets_ini(&models_dir, &ini_c_path, &global_none_upper)?;
    let content_c = fs::read_to_string(&ini_c_path)?;
    let sections_c = llama_herd::config::parse_settings_ini(&content_c);
    assert_eq!(
        sections_c
            .get("vl-vision-delta")
            .and_then(|s| s.get("mmproj-device"))
            .map(String::as_str),
        Some("none"),
        "global mmproj-device=\"NONE\" must normalize to lowercase none: {content_c}"
    );

    Ok(())
}
