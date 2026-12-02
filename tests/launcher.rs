#![allow(
    missing_docs,
    unused_qualifications,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::cargo,
    clippy::restriction
)]

use llama_herd::config::{ModelAssets, UserSettings};
use llama_herd::launcher::{
    build_launch_parameters, build_router_launch_parameters, parse_server_version,
    resolve_load_mode,
};
use std::collections::HashMap;
use std::path::PathBuf;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn test_build_launch_parameters_defaults() -> TestResult {
    // Given default setup parameters for a single model launch
    // When calling build_launch_parameters
    // Then correct default CLI options (host, port, ngl, threads) are produced for llama-server

    let exe_path = PathBuf::from("/bin/llama-server");
    let model_path = PathBuf::from("/models/gemma-2b.gguf");

    let assets = ModelAssets {
        config: HashMap::new(),
        jinja_template: None,
    };

    let settings = UserSettings {
        ctx: 2048,
        ngl: "32".to_owned(),
        mmproj: None,
        draft_model: None,
        draft_ngl: "".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    let global_config = HashMap::new();

    let params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &global_config,
        8080,
    );

    // Verify binary and model paths
    assert_eq!(params[0], "/bin/llama-server");

    // Model option
    let m_idx = params.iter().position(|r| r == "-m").unwrap();
    assert_eq!(params[m_idx + 1], "/models/gemma-2b.gguf");

    // Default host and port
    let host_idx = params.iter().position(|r| r == "--host").unwrap();
    assert_eq!(params[host_idx + 1], "127.0.0.1");
    let port_idx = params.iter().position(|r| r == "--port").unwrap();
    assert_eq!(params[port_idx + 1], "8080");

    // NGL and context size
    let ngl_idx = params.iter().position(|r| r == "-ngl").unwrap();
    assert_eq!(params[ngl_idx + 1], "32");
    let ctx_idx = params.iter().position(|r| r == "--ctx-size").unwrap();
    assert_eq!(params[ctx_idx + 1], "2048");

    // Unified KV cache is enabled
    assert!(params.contains(&"--kv-unified".to_owned()));

    // Log verbosity default
    let lv_idx = params.iter().position(|r| r == "--log-verbosity").unwrap();
    assert_eq!(params[lv_idx + 1], "3");

    // Cache quantization options
    let ctk_idx = params.iter().position(|r| r == "-ctk").unwrap();
    assert_eq!(params[ctk_idx + 1], "f16");

    // UI is enabled by default, so --no-ui should not be present
    assert!(!params.contains(&"--no-ui".to_owned()));

    Ok(())
}

#[test]
fn test_build_launch_parameters_overrides() -> TestResult {
    // Given custom overrides, draft models, mmproj, and jinja templates
    // When calling build_launch_parameters
    // Then all corresponding option flags are populated correctly in the launcher arguments

    let exe_path = PathBuf::from("/bin/llama-server");
    let model_path = PathBuf::from("/models/gemma-2b.gguf");

    // 1. Setup custom config assets
    let mut config_data = HashMap::new();
    let mut short_map = serde_json::Map::new();
    short_map.insert(
        "sps".to_owned(),
        serde_json::Value::Number(serde_json::Number::from_f64(0.8).unwrap()),
    );
    config_data.insert(
        "llama-server-short".to_owned(),
        serde_json::Value::Object(short_map),
    );

    config_data.insert(
        "slot-prompt-similarity".to_owned(),
        serde_json::Value::Number(serde_json::Number::from_f64(0.95).unwrap()),
    );

    let mut herd_map = serde_json::Map::new();
    herd_map.insert("custom-ignored".to_owned(), serde_json::json!(true));
    config_data.insert("llama-herd".to_owned(), serde_json::Value::Object(herd_map));

    let assets = ModelAssets {
        config: config_data,
        jinja_template: Some(PathBuf::from("/models/gemma.jinja")),
    };

    // 2. Setup user settings including draft model, mmproj
    let settings = UserSettings {
        ctx: 8192,
        ngl: "auto".to_owned(),
        mmproj: Some(PathBuf::from("/models/mmproj.gguf")),
        draft_model: Some(PathBuf::from("/models/gemma-draft.gguf")),
        draft_ngl: "16".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    // 3. Setup global overrides
    let mut global_config = HashMap::new();
    global_config.insert("ui".to_owned(), serde_json::json!(false));
    global_config.insert("host".to_owned(), serde_json::json!("127.0.0.1"));
    global_config.insert("port".to_owned(), serde_json::json!(9000));
    global_config.insert("kv-quant".to_owned(), serde_json::json!("q4_0"));
    global_config.insert("batch-size".to_owned(), serde_json::json!(512));
    global_config.insert("ubatch-size".to_owned(), serde_json::json!(256));
    global_config.insert("tools".to_owned(), serde_json::json!("web-search"));

    let params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &global_config,
        9000,
    );

    // Verify overrides
    let host_idx = params.iter().position(|r| r == "--host").unwrap();
    assert_eq!(params[host_idx + 1], "127.0.0.1");
    let port_idx = params.iter().position(|r| r == "--port").unwrap();
    assert_eq!(params[port_idx + 1], "9000");

    // UI disabled
    assert!(params.contains(&"--no-ui".to_owned()));

    // Cache quantization override
    let ctk_idx = params.iter().position(|r| r == "-ctk").unwrap();
    assert_eq!(params[ctk_idx + 1], "q4_0");

    // Batch sizes & tools
    let b_idx = params.iter().position(|r| r == "-b").unwrap();
    assert_eq!(params[b_idx + 1], "512");
    let ub_idx = params.iter().position(|r| r == "-ub").unwrap();
    assert_eq!(params[ub_idx + 1], "256");
    let tools_idx = params.iter().position(|r| r == "--tools").unwrap();
    assert_eq!(params[tools_idx + 1], "web-search");

    // Custom key passthrough formatting
    let sps_idx = params.iter().position(|r| r == "-sps").unwrap();
    assert_eq!(params[sps_idx + 1], "0.8");
    let l_sps_idx = params
        .iter()
        .position(|r| r == "--slot-prompt-similarity")
        .unwrap();
    assert_eq!(params[l_sps_idx + 1], "0.95");

    // Verify custom "llama-herd" keys are NOT passed directly to llama-server
    assert!(!params.contains(&"--custom-ignored".to_owned()));

    // Draft model arguments (-md and -ngld)
    let md_idx = params.iter().position(|r| r == "-md").unwrap();
    assert_eq!(params[md_idx + 1], "/models/gemma-draft.gguf");
    let ngld_idx = params.iter().position(|r| r == "-ngld").unwrap();
    assert_eq!(params[ngld_idx + 1], "16");

    // MMProj arguments
    let mmproj_idx = params.iter().position(|r| r == "--mmproj").unwrap();
    assert_eq!(params[mmproj_idx + 1], "/models/mmproj.gguf");

    // Jinja template arguments
    assert!(params.contains(&"--jinja".to_owned()));
    let templ_idx = params
        .iter()
        .position(|r| r == "--chat-template-file")
        .unwrap();
    assert_eq!(params[templ_idx + 1], "/models/gemma.jinja");

    Ok(())
}

#[test]
fn test_build_launch_parameters_speculative_types() -> TestResult {
    let exe_path = PathBuf::from("llama-server");
    let model_path = PathBuf::from("model.gguf");

    let mut config_data = HashMap::new();
    let mut long_map = serde_json::Map::new();
    long_map.insert("spec-type".to_owned(), serde_json::json!("draft-eagle3"));
    config_data.insert(
        "llama-server-long".to_owned(),
        serde_json::Value::Object(long_map),
    );

    let assets = ModelAssets {
        config: config_data,
        jinja_template: None,
    };
    let settings = UserSettings {
        ctx: 2048,
        ngl: "0".to_owned(),
        mmproj: None,
        draft_model: Some(PathBuf::from("draft.gguf")),
        draft_ngl: "0".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    let params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &HashMap::new(),
        8080,
    );

    let spec_idx = params.iter().position(|r| r == "--spec-type").unwrap();
    assert_eq!(params[spec_idx + 1], "draft-eagle3");

    Ok(())
}

#[test]
fn test_build_router_launch_parameters_logic() -> TestResult {
    // Given parameters for Router Mode loading
    // When calling build_router_launch_parameters
    // Then correct options like --models-preset, --models-max, and binding arguments are compiled

    let exe_path = PathBuf::from("/bin/llama-server");
    let preset_path = PathBuf::from("/base/models-preset.ini");

    let mut global_config = HashMap::new();
    global_config.insert("host".to_owned(), serde_json::json!("0.0.0.0"));
    global_config.insert("port".to_owned(), serde_json::json!(8000));
    global_config.insert("models-max".to_owned(), serde_json::json!(3));
    global_config.insert("ui".to_owned(), serde_json::json!(false));

    let params = build_router_launch_parameters(&exe_path, &preset_path, &global_config, 8000);

    // Verify base arguments
    assert_eq!(params[0], "/bin/llama-server");

    // Models preset INI path
    let pr_idx = params.iter().position(|r| r == "--models-preset").unwrap();
    assert_eq!(params[pr_idx + 1], "/base/models-preset.ini");

    // Max active models limit
    let max_idx = params.iter().position(|r| r == "--models-max").unwrap();
    assert_eq!(params[max_idx + 1], "3");

    // Binding overrides
    let host_idx = params.iter().position(|r| r == "--host").unwrap();
    assert_eq!(params[host_idx + 1], "0.0.0.0");
    let port_idx = params.iter().position(|r| r == "--port").unwrap();
    assert_eq!(params[port_idx + 1], "8000");

    // UI disable toggle mapped correctly
    assert!(params.contains(&"--no-ui".to_owned()));

    Ok(())
}

#[test]
fn test_build_launch_parameters_draft_fallback_loading() -> TestResult {
    let dir = tempfile::tempdir()?;
    let models_dir = dir.path().join("models");
    std::fs::create_dir(&models_dir)?;

    let model_path = models_dir.join("main-model.gguf");
    std::fs::write(&model_path, "dummy").unwrap();

    let draft_path = models_dir.join("draft-model.gguf");
    std::fs::write(&draft_path, "dummy").unwrap();

    let draft_config_path = models_dir.join("draft-model.toml");
    std::fs::write(
        &draft_config_path,
        r#"
[llama-server-long]
spec-type = "draft-mtp"
spec-draft-n-max = 6
spec-draft-p-min = 0.85
"#,
    )
    .unwrap();

    let assets = ModelAssets {
        config: HashMap::new(),
        jinja_template: None,
    };

    let settings = UserSettings {
        ctx: 2048,
        ngl: "0".to_owned(),
        mmproj: None,
        draft_model: Some(draft_path),
        draft_ngl: "0".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    let params = build_launch_parameters(
        &PathBuf::from("llama-server"),
        &model_path,
        &assets,
        &settings,
        &HashMap::new(),
        8080,
    );

    let spec_type_idx = params.iter().position(|r| r == "--spec-type").unwrap();
    assert_eq!(params[spec_type_idx + 1], "draft-mtp");

    let n_max_idx = params
        .iter()
        .position(|r| r == "--spec-draft-n-max")
        .unwrap();
    assert_eq!(params[n_max_idx + 1], "6");

    let p_min_idx = params
        .iter()
        .position(|r| r == "--spec-draft-p-min")
        .unwrap();
    assert_eq!(params[p_min_idx + 1], "0.85");

    Ok(())
}

#[test]
fn test_build_launch_parameters_new_rich_settings() -> TestResult {
    let exe_path = PathBuf::from("/bin/llama-server");
    let model_path = PathBuf::from("/models/gemma-2b.gguf");

    let assets = ModelAssets {
        config: HashMap::new(),
        jinja_template: None,
    };

    let settings = UserSettings {
        ctx: 2048,
        ngl: "32".to_owned(),
        mmproj: None,
        draft_model: None,
        draft_ngl: "".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    let mut global_config = HashMap::new();
    global_config.insert("cache-type-k".to_owned(), serde_json::json!("q4_0"));
    global_config.insert("cache-type-v".to_owned(), serde_json::json!("q4_1"));
    global_config.insert("kv-unified".to_owned(), serde_json::json!(false));
    global_config.insert("api-key".to_owned(), serde_json::json!("secret-token-123"));
    global_config.insert("metrics".to_owned(), serde_json::json!(true));
    global_config.insert("log-verbosity".to_owned(), serde_json::json!(5));

    let params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &global_config,
        8080,
    );

    // Verify cache type options are separate
    let ctk_idx = params.iter().position(|r| r == "-ctk").unwrap();
    assert_eq!(params[ctk_idx + 1], "q4_0");

    let ctv_idx = params.iter().position(|r| r == "-ctv").unwrap();
    assert_eq!(params[ctv_idx + 1], "q4_1");

    // Unified KV cache is disabled (since we passed false)
    assert!(!params.contains(&"--kv-unified".to_owned()));

    // API key and metrics are present
    let api_idx = params.iter().position(|r| r == "--api-key").unwrap();
    assert_eq!(params[api_idx + 1], "secret-token-123");

    assert!(params.contains(&"--metrics".to_owned()));

    let lv_idx = params.iter().position(|r| r == "--log-verbosity").unwrap();
    assert_eq!(params[lv_idx + 1], "5");

    // Now test router mode too
    let router_params = build_router_launch_parameters(
        &exe_path,
        &PathBuf::from("/models/presets.ini"),
        &global_config,
        8080,
    );

    assert!(!router_params.contains(&"--kv-unified".to_owned()));

    let r_api_idx = router_params.iter().position(|r| r == "--api-key").unwrap();
    assert_eq!(router_params[r_api_idx + 1], "secret-token-123");

    assert!(router_params.contains(&"--metrics".to_owned()));

    let r_lv_idx = router_params
        .iter()
        .position(|r| r == "--log-verbosity")
        .unwrap();
    assert_eq!(router_params[r_lv_idx + 1], "5");

    Ok(())
}

#[test]
fn test_build_launch_parameters_checkpointing_and_mmap() -> TestResult {
    let exe_path = PathBuf::from("/bin/llama-server");
    let model_path = PathBuf::from("/models/gemma-2b.gguf");

    let mut config_data = HashMap::new();
    let mut long_map = serde_json::Map::new();
    long_map.insert("temp".to_owned(), serde_json::json!(1.0));
    long_map.insert("top-p".to_owned(), serde_json::json!(0.95));
    long_map.insert("top-k".to_owned(), serde_json::json!(64));
    config_data.insert(
        "llama-server-long".to_owned(),
        serde_json::Value::Object(long_map),
    );

    let assets = ModelAssets {
        config: config_data,
        jinja_template: None,
    };

    let settings = UserSettings {
        ctx: 2048,
        ngl: "32".to_owned(),
        mmproj: None,
        draft_model: None,
        draft_ngl: "".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    let mut global_config = HashMap::new();
    global_config.insert("ctx-checkpoints".to_owned(), serde_json::json!(128));
    global_config.insert("checkpoint-min-step".to_owned(), serde_json::json!(2048));
    global_config.insert("no-mmap".to_owned(), serde_json::json!(true));

    let params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &global_config,
        8080,
    );

    let temp_idx = params.iter().position(|r| r == "--temp").unwrap();
    assert_eq!(params[temp_idx + 1], "1");

    let top_p_idx = params.iter().position(|r| r == "--top-p").unwrap();
    assert_eq!(params[top_p_idx + 1], "0.95");

    let top_k_idx = params.iter().position(|r| r == "--top-k").unwrap();
    assert_eq!(params[top_k_idx + 1], "64");

    let checkpoints_idx = params
        .iter()
        .position(|r| r == "--ctx-checkpoints")
        .unwrap();
    assert_eq!(params[checkpoints_idx + 1], "128");

    let step_idx = params
        .iter()
        .position(|r| r == "--checkpoint-min-step")
        .unwrap();
    assert_eq!(params[step_idx + 1], "2048");

    let load_mode_idx = params.iter().position(|r| r == "--load-mode").unwrap();
    assert_eq!(params[load_mode_idx + 1], "none");
    assert!(!params.contains(&"--no-mmap".to_owned()));

    Ok(())
}

#[test]
fn test_build_launch_parameters_subtraction_resolution() -> Result<(), Box<dyn std::error::Error>> {
    let exe_path = PathBuf::from("llama-server");
    let model_path = PathBuf::from("model.gguf");

    let mut config_data = HashMap::new();
    let mut herd_map = serde_json::Map::new();
    herd_map.insert("total-layers".to_owned(), serde_json::json!(40));
    config_data.insert("llama-herd".to_owned(), serde_json::Value::Object(herd_map));

    let assets = ModelAssets {
        config: config_data,
        jinja_template: None,
    };

    let settings = UserSettings {
        ctx: 2048,
        ngl: "--5".to_owned(),
        mmproj: None,
        draft_model: None,
        draft_ngl: "".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    let params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &HashMap::new(),
        8080,
    );

    let ngl_idx = params.iter().position(|r| r == "-ngl").unwrap();
    assert_eq!(params[ngl_idx + 1], "35"); // 40 - 5 = 35

    Ok(())
}

#[test]
fn test_build_launch_parameters_tensor_split_and_fit() -> TestResult {
    let exe_path = PathBuf::from("/bin/llama-server");
    let model_path = PathBuf::from("/models/gemma-2b.gguf");

    let mut config_data = HashMap::new();
    let mut long_map = serde_json::Map::new();
    long_map.insert("tensor-split".to_owned(), serde_json::json!("1,2"));
    long_map.insert("fit".to_owned(), serde_json::json!("on"));
    long_map.insert("fitt".to_owned(), serde_json::json!(2048));
    config_data.insert(
        "llama-server-long".to_owned(),
        serde_json::Value::Object(long_map),
    );

    let assets = ModelAssets {
        config: config_data,
        jinja_template: None,
    };

    let settings = UserSettings {
        ctx: 2048,
        ngl: "32".to_owned(),
        mmproj: None,
        draft_model: None,
        draft_ngl: "".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    let params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &HashMap::new(),
        8080,
    );

    let ts_idx = params.iter().position(|r| r == "--tensor-split").unwrap();
    assert_eq!(params[ts_idx + 1], "1,2");

    let fit_idx = params.iter().position(|r| r == "-fit").unwrap();
    assert_eq!(params[fit_idx + 1], "on");

    let fitt_idx = params.iter().position(|r| r == "-fitt").unwrap();
    assert_eq!(params[fitt_idx + 1], "2048");

    Ok(())
}

#[test]
fn test_build_router_launch_parameters_tensor_split() -> TestResult {
    let exe_path = PathBuf::from("/bin/llama-server");
    let preset_path = PathBuf::from("/base/models-preset.ini");

    let mut global_config = HashMap::new();
    global_config.insert("tensor-split".to_owned(), serde_json::json!("1,1"));
    global_config.insert("fit".to_owned(), serde_json::json!("on"));
    global_config.insert("fitt".to_owned(), serde_json::json!(1024));

    let params = build_router_launch_parameters(&exe_path, &preset_path, &global_config, 8000);

    let ts_idx = params.iter().position(|r| r == "--tensor-split").unwrap();
    assert_eq!(params[ts_idx + 1], "1,1");

    let fit_idx = params.iter().position(|r| r == "-fit").unwrap();
    assert_eq!(params[fit_idx + 1], "on");

    let fitt_idx = params.iter().position(|r| r == "-fitt").unwrap();
    assert_eq!(params[fitt_idx + 1], "1024");

    Ok(())
}

#[test]
fn test_parse_server_version() -> TestResult {
    // 1. Modern llama.cpp with semver and build number in parentheses (b10894 release)
    let output_modern = "version: 0.4.0-dev (build 10894, commit d344123fe)\nbuilt with Clang 20.1.8 for Windows x86_64";
    assert_eq!(parse_server_version(output_modern), "0.4.0-dev b10894");

    // 2. Modern llama.cpp with (b10894, commit ...)
    let output_paren_b = "version: 0.4.0 (b10894, commit d344123fe)";
    assert_eq!(parse_server_version(output_paren_b), "0.4.0 b10894");

    // 3. Semver with leading 'v' should have 'v' stripped
    let output_v_semver = "version: v0.4.0-dev (build 10894, commit d344123fe)";
    assert_eq!(parse_server_version(output_v_semver), "0.4.0-dev b10894");

    // 4. Legacy llama.cpp with integer build number
    let output_legacy_int = "version: 4567 (commit d344123fe)\nbuilt with GCC for Linux";
    assert_eq!(parse_server_version(output_legacy_int), "b4567");

    // 5. Legacy llama.cpp with 'b' prefix
    let output_legacy_b = "version: b4567 (commit d344123fe)";
    assert_eq!(parse_server_version(output_legacy_b), "b4567");

    // 6. Alternate llama version prefix
    let output_alt_prefix = "llama version 3210 (commit d344123fe)";
    assert_eq!(parse_server_version(output_alt_prefix), "b3210");

    // 7. Build info format from common/build-info.cpp
    let output_build_info = "main: build = 10894 (d344123fe)\nbuilt with Clang";
    assert_eq!(parse_server_version(output_build_info), "b10894");

    // 8. Pure semver without build number
    let output_semver = "version: 0.4.0 (commit d344123fe)";
    assert_eq!(parse_server_version(output_semver), "0.4.0");

    // 9. Pure semver with leading 'v' without build number
    let output_v_only = "version: v0.4.0 (commit d344123fe)";
    assert_eq!(parse_server_version(output_v_only), "0.4.0");

    // 10. Pure semver-dev
    let output_semver_dev = "version: 0.4.0-dev";
    assert_eq!(parse_server_version(output_semver_dev), "0.4.0-dev");

    // 11. Fallback on empty or unknown
    assert_eq!(parse_server_version(""), "Unknown");

    // 12. Real binary verification if d:\llama-cpp\llama-server.exe exists
    let real_exe = PathBuf::from(r"d:\llama-cpp\llama-server.exe");
    if real_exe.exists() {
        use llama_herd::launcher::get_server_version;
        let ver = get_server_version(&real_exe);
        assert!(!ver.is_empty() && ver != "Unknown");
    }

    Ok(())
}

#[test]
fn test_build_launch_parameters_model_alias() -> TestResult {
    let exe_path = PathBuf::from("/bin/llama-server");
    let model_path = PathBuf::from("/models/gemma-2b.gguf");

    // 1. Explicit model_alias from UserSettings
    let assets = ModelAssets {
        config: HashMap::new(),
        jinja_template: None,
    };
    let settings_explicit = UserSettings {
        ctx: 2048,
        ngl: "32".to_owned(),
        mmproj: None,
        draft_model: None,
        draft_ngl: "".to_owned(),
        model_alias: Some("Gemma 4 Custom".to_owned()),
        ..UserSettings::default()
    };
    let params1 = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings_explicit,
        &HashMap::new(),
        8080,
    );
    let alias_idx1 = params1.iter().position(|r| r == "--alias").unwrap();
    assert_eq!(params1[alias_idx1 + 1], "Gemma 4 Custom");

    // 2. Fallback to custom-name in assets config when model_alias is None
    let mut config_data = HashMap::new();
    let mut herd_map = serde_json::Map::new();
    herd_map.insert(
        "custom-name".to_owned(),
        serde_json::json!("Configured Custom"),
    );
    config_data.insert("llama-herd".to_owned(), serde_json::Value::Object(herd_map));
    let assets_with_custom = ModelAssets {
        config: config_data,
        jinja_template: None,
    };
    let settings_none = UserSettings {
        ctx: 2048,
        ngl: "32".to_owned(),
        mmproj: None,
        draft_model: None,
        draft_ngl: "".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };
    let params2 = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets_with_custom,
        &settings_none,
        &HashMap::new(),
        8080,
    );
    let alias_idx2 = params2.iter().position(|r| r == "--alias").unwrap();
    assert_eq!(params2[alias_idx2 + 1], "Configured Custom");

    // 3. Fallback to clean generated model id when no custom name exists
    let params3 = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings_none,
        &HashMap::new(),
        8080,
    );
    let alias_idx3 = params3.iter().position(|r| r == "--alias").unwrap();
    assert_eq!(params3[alias_idx3 + 1], "gemma-2b");

    Ok(())
}

#[test]
fn test_resolve_load_mode_logic() {
    // Explicit takes priority
    assert_eq!(
        resolve_load_mode(Some("mmap+mlock"), false, false),
        Some("mmap+mlock".to_owned())
    );
    assert_eq!(
        resolve_load_mode(Some("dio"), true, true),
        Some("dio".to_owned())
    );
    assert_eq!(
        resolve_load_mode(Some("auto"), false, false),
        Some("auto".to_owned())
    );

    // Fallback to legacy mlock
    assert_eq!(
        resolve_load_mode(None, true, false),
        Some("mlock".to_owned())
    );
    assert_eq!(
        resolve_load_mode(None, true, true),
        Some("mlock".to_owned())
    );

    // Fallback to legacy no-mmap
    assert_eq!(
        resolve_load_mode(None, false, true),
        Some("none".to_owned())
    );

    // Default when neither is set
    assert_eq!(resolve_load_mode(None, false, false), None);
}

#[test]
fn test_build_launch_parameters_load_mode_and_mlock() -> TestResult {
    let exe_path = PathBuf::from("llama-server");
    let model_path = PathBuf::from("model.gguf");
    let assets = ModelAssets {
        config: HashMap::new(),
        jinja_template: None,
    };
    let settings = UserSettings {
        ctx: 2048,
        ngl: "0".to_owned(),
        mmproj: None,
        draft_model: None,
        draft_ngl: "0".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    // 1. mlock = true generates --load-mode mlock
    let mut global_config = HashMap::new();
    global_config.insert("mlock".to_owned(), serde_json::json!(true));
    let params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &global_config,
        8080,
    );
    let lm_idx = params.iter().position(|r| r == "--load-mode").unwrap();
    assert_eq!(params[lm_idx + 1], "mlock");
    assert!(!params.contains(&"--mlock".to_owned()));

    // 2. Explicit load-mode = "mmap+mlock"
    let mut global_config_lm = HashMap::new();
    global_config_lm.insert("load-mode".to_owned(), serde_json::json!("mmap+mlock"));
    let params_lm = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &global_config_lm,
        8080,
    );
    let lm_idx2 = params_lm.iter().position(|r| r == "--load-mode").unwrap();
    assert_eq!(params_lm[lm_idx2 + 1], "mmap+mlock");

    // 3. Router mode with mlock = true
    let router_params = build_router_launch_parameters(
        &exe_path,
        &PathBuf::from("/models/presets.ini"),
        &global_config,
        8080,
    );
    let r_lm_idx = router_params
        .iter()
        .position(|r| r == "--load-mode")
        .unwrap();
    assert_eq!(router_params[r_lm_idx + 1], "mlock");
    assert!(!router_params.contains(&"--mlock".to_owned()));

    Ok(())
}

#[test]
fn test_build_launch_parameters_speculative_n_ubatch_and_sampling() -> TestResult {
    let exe_path = PathBuf::from("llama-server");
    let model_path = PathBuf::from("model.gguf");

    let mut config_data = HashMap::new();
    let mut draft_map = serde_json::Map::new();
    draft_map.insert("spec-type".to_owned(), serde_json::json!("draft-mtp"));
    draft_map.insert("spec-draft-n-max".to_owned(), serde_json::json!(5));
    draft_map.insert("spec-draft-p-min".to_owned(), serde_json::json!(0.9));
    draft_map.insert("spec-draft-n-ubatch".to_owned(), serde_json::json!(16));
    draft_map.insert(
        "spec-draft-sampling".to_owned(),
        serde_json::json!("probabilistic"),
    );
    config_data.insert(
        "llama-server-long".to_owned(),
        serde_json::Value::Object(draft_map),
    );

    let assets = ModelAssets {
        config: config_data,
        jinja_template: None,
    };
    let settings = UserSettings {
        ctx: 2048,
        ngl: "0".to_owned(),
        mmproj: None,
        draft_model: Some(PathBuf::from("draft.gguf")),
        draft_ngl: "0".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    let params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &HashMap::new(),
        8080,
    );

    let ubatch_idx = params
        .iter()
        .position(|r| r == "--spec-draft-n-ubatch")
        .unwrap();
    assert_eq!(params[ubatch_idx + 1], "16");

    let sampling_idx = params
        .iter()
        .position(|r| r == "--spec-draft-sampling")
        .unwrap();
    assert_eq!(params[sampling_idx + 1], "probabilistic");

    Ok(())
}

#[test]
fn test_build_launch_parameters_moe_cache_mib() -> TestResult {
    let exe_path = PathBuf::from("llama-server");
    let model_path = PathBuf::from("model.gguf");
    let assets = ModelAssets {
        config: HashMap::new(),
        jinja_template: None,
    };
    let settings = UserSettings {
        ctx: 2048,
        ngl: "0".to_owned(),
        mmproj: None,
        draft_model: None,
        draft_ngl: "0".to_owned(),
        model_alias: None,
        ..UserSettings::default()
    };

    let mut global_config = HashMap::new();
    global_config.insert("moe-cache-mib".to_owned(), serde_json::json!(2048));

    let params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &global_config,
        8080,
    );

    let moe_idx = params.iter().position(|r| r == "--moe-cache-mib").unwrap();
    assert_eq!(params[moe_idx + 1], "2048");

    let router_params = build_router_launch_parameters(
        &exe_path,
        &PathBuf::from("/models/presets.ini"),
        &global_config,
        8080,
    );

    let r_moe_idx = router_params
        .iter()
        .position(|r| r == "--moe-cache-mib")
        .unwrap();
    assert_eq!(router_params[r_moe_idx + 1], "2048");

    Ok(())
}

#[test]
fn test_remove_active_pid_preserves_trailing_newline_across_instances() {
    let dir = tempfile::tempdir().expect("tempdir");
    let pids_file = dir.path().join("active_pids.txt");

    // Simulate two entries written by separate llama-herd instances
    llama_herd::launcher::write_pids_lines_for_test(
        &pids_file,
        &["1001:2001".to_owned(), "1002:2002".to_owned()],
    )
    .expect("seed pids");

    llama_herd::launcher::remove_pid_from_file(&pids_file, 2001).expect("remove first");
    let after_remove = std::fs::read_to_string(&pids_file).expect("read after remove");
    assert_eq!(after_remove, "1002:2002\n");

    llama_herd::launcher::append_pid_to_file(&pids_file, 1003, 2003).expect("append new");
    let after_append = std::fs::read_to_string(&pids_file).expect("read after append");
    assert_eq!(after_append, "1002:2002\n1003:2003\n");
}

#[test]
fn test_terminate_process_tree_ignores_invalid_or_self_pids() {
    // Must cleanly no-op instead of attempting to kill init (PID 1 / 0) or current test process
    llama_herd::launcher::terminate_process_tree(0);
    llama_herd::launcher::terminate_process_tree(1);
    llama_herd::launcher::terminate_process_tree(std::process::id());
}

#[test]
fn test_is_expected_process_alive_rejects_unrelated_process_name() {
    // Current process is the test binary, not "definitely-not-llama-herd-owner"
    let alive = llama_herd::launcher::is_expected_process_alive(
        std::process::id(),
        &["definitely-not-llama-herd-owner"],
    );
    assert!(!alive);
}

#[test]
fn test_router_threads_auto_negative_u64_guard_and_single_mode_variant_override() {
    let dir = tempfile::tempdir().expect("tempdir");
    let model = dir.path().join("demo.gguf");
    std::fs::write(&model, b"GGUF").expect("gguf");
    std::fs::write(
        dir.path().join("demo.toml"),
        "[llama-server-long]\nctx-size = -1\n[llama-herd.variant-overrides.base]\ntemp = 0.42\n",
    )
    .expect("toml");

    let mut global = std::collections::HashMap::new();
    global.insert("threads".to_owned(), serde_json::json!("auto"));
    let router_args = llama_herd::launcher::build_router_launch_parameters(
        std::path::Path::new("llama-server"),
        &dir.path().join("models-preset.ini"),
        &global,
        8080,
    );
    // Should either omit -1 threads or preserve auto rather than converting "auto" to "-1"
    assert!(!router_args.windows(2).any(|w| w == ["-t", "-1"]));

    let assets = llama_herd::config::discover_assets(&model, dir.path());
    let settings = llama_herd::config::UserSettings::default();
    let single_args = llama_herd::launcher::build_launch_parameters(
        std::path::Path::new("llama-server"),
        &model,
        &assets,
        &settings,
        &global,
        8080,
    );
    assert!(!single_args.iter().any(|a| a == &u64::MAX.to_string()));
    assert!(single_args.windows(2).any(|w| w == ["--temp", "0.42"]));
}

#[test]
fn test_single_and_router_parity_kv_unified_ssl_port_and_ngram() {
    let dir = tempfile::tempdir().expect("tempdir");
    let model = dir.path().join("demo.gguf");
    std::fs::write(&model, b"GGUF").expect("gguf");
    std::fs::write(
        dir.path().join("demo.toml"),
        "[llama-server-long]\nkv-unified = false\nspec-type = \"ngram-simple\"\nspec-draft-n-max = 8\n",
    )
    .expect("toml");

    let mut global = std::collections::HashMap::new();
    global.insert("kv-unified".to_owned(), serde_json::json!(false));
    global.insert(
        "ssl-cert-file".to_owned(),
        serde_json::json!("/tmp/cert.pem"),
    );
    // Deliberately omit ssl-key-file (or set to "none") to verify incomplete pair guard
    global.insert("ssl-key-file".to_owned(), serde_json::json!("none"));

    let router_args = llama_herd::launcher::build_router_launch_parameters(
        std::path::Path::new("llama-server"),
        &dir.path().join("models-preset.ini"),
        &global,
        8080,
    );
    assert!(
        router_args.iter().any(|a| a == "--no-kv-unified"),
        "router must emit --no-kv-unified when kv-unified = false: {router_args:?}"
    );
    assert!(
        !router_args.iter().any(|a| a == "--ssl-cert-file"),
        "incomplete SSL cert/key pair must not emit partial --ssl-cert-file: {router_args:?}"
    );

    let assets = llama_herd::config::discover_assets(&model, dir.path());
    let settings = llama_herd::config::UserSettings::default();
    let single_args = llama_herd::launcher::build_launch_parameters(
        std::path::Path::new("llama-server"),
        &model,
        &assets,
        &settings,
        &global,
        8080,
    );
    assert!(single_args.iter().any(|a| a == "--no-kv-unified"));
    assert!(!single_args.iter().any(|a| a == "--ssl-cert-file"));
    assert!(
        single_args
            .windows(2)
            .any(|w| w == ["--spec-type", "ngram-simple"]),
        "draftless ngram-simple spec-type must be emitted in Single Mode: {single_args:?}"
    );
    assert!(
        single_args
            .windows(2)
            .any(|w| w == ["--spec-draft-n-max", "8"]),
        "draftless spec-draft-n-max must be emitted in Single Mode: {single_args:?}"
    );

    assert!(llama_herd::launcher::resolve_port("0").is_err());
    assert!(llama_herd::launcher::resolve_port_for_host("0", "0.0.0.0").is_err());
}

#[test]
fn test_single_mode_total_layers_only_resolves_delta() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("gemma-31b.gguf");
    std::fs::write(&model, b"GGUF").unwrap();

    // Case 1: total-layers = 61 and ngl omitted -> launches with -ngl auto
    std::fs::write(
        dir.path().join("gemma-31b.toml"),
        "[llama-herd]\ntotal-layers = 61\n",
    )
    .unwrap();
    let assets_omitted = llama_herd::config::discover_assets(&model, dir.path());
    let args_omitted = build_launch_parameters(
        std::path::Path::new("llama-server"),
        &model,
        &assets_omitted,
        &UserSettings::default(),
        &HashMap::new(),
        8080,
    );
    assert!(
        args_omitted.windows(2).any(|w| w == ["-ngl", "auto"]),
        "total-layers must not override omitted ngl: {args_omitted:?}"
    );

    // Case 2: total-layers = 61 and ngl = "auto" -> launches with -ngl auto
    std::fs::write(
        dir.path().join("gemma-31b.toml"),
        "[llama-herd]\ntotal-layers = 61\n[llama-server-long]\nngl = \"auto\"\n",
    )
    .unwrap();
    let assets_auto = llama_herd::config::discover_assets(&model, dir.path());
    let args_auto = build_launch_parameters(
        std::path::Path::new("llama-server"),
        &model,
        &assets_auto,
        &UserSettings::default(),
        &HashMap::new(),
        8080,
    );
    assert!(
        args_auto.windows(2).any(|w| w == ["-ngl", "auto"]),
        "total-layers must not override ngl = \"auto\": {args_auto:?}"
    );

    // Case 3: total-layers = 61 and ngl = "--10" -> resolves 61 - 10 = 51
    std::fs::write(
        dir.path().join("gemma-31b.toml"),
        "[llama-herd]\ntotal-layers = 61\n[llama-server-long]\nngl = \"--10\"\n",
    )
    .unwrap();
    let assets_delta = llama_herd::config::discover_assets(&model, dir.path());
    let args_delta = build_launch_parameters(
        std::path::Path::new("llama-server"),
        &model,
        &assets_delta,
        &UserSettings::default(),
        &HashMap::new(),
        8080,
    );
    assert!(
        args_delta.windows(2).any(|w| w == ["-ngl", "51"]),
        "total-layers must compute double-minus delta 61 - 10 = 51: {args_delta:?}"
    );
}

#[test]
fn test_device_flag_auto_omitted_and_none_emitted() -> TestResult {
    let exe_path = PathBuf::from("llama-server");
    let model_path = PathBuf::from("model.gguf");
    let assets = ModelAssets {
        config: HashMap::new(),
        jinja_template: None,
    };
    let settings = UserSettings::default();

    // 1. "auto" / "AUTO" / "all" / "" / multi-device: --device omitted for auto, is_single_gpu_device is false
    for auto_val in ["auto", "AUTO"] {
        let mut global = HashMap::new();
        global.insert("device".to_owned(), serde_json::json!(auto_val));
        assert!(
            !llama_herd::launcher::is_single_gpu_device(&global),
            "device={auto_val} must not be single-GPU"
        );
        let params =
            build_launch_parameters(&exe_path, &model_path, &assets, &settings, &global, 8080);
        assert!(
            !params.iter().any(|p| p == "--device"),
            "device={auto_val} must omit --device: {params:?}"
        );
    }

    let mut multi_global = HashMap::new();
    multi_global.insert("device".to_owned(), serde_json::json!("CUDA0,CUDA1"));
    assert!(
        !llama_herd::launcher::is_single_gpu_device(&multi_global),
        "comma-separated device list must not be single-GPU"
    );

    let mut all_global = HashMap::new();
    all_global.insert("device".to_owned(), serde_json::json!("all"));
    assert!(
        !llama_herd::launcher::is_single_gpu_device(&all_global),
        "device=all must not be single-GPU"
    );

    // 2. "none": --device none IS emitted and auto_tensor_split is suppressed
    let mut none_global = HashMap::new();
    none_global.insert("device".to_owned(), serde_json::json!("none"));
    assert!(
        llama_herd::launcher::is_single_gpu_device(&none_global),
        "device=none must suppress auto tensor split"
    );
    let none_params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &none_global,
        8080,
    );
    assert!(
        none_params.windows(2).any(|w| w == ["--device", "none"]),
        "device=none must emit --device none: {none_params:?}"
    );
    assert!(
        !none_params.iter().any(|p| p == "--tensor-split"),
        "device=none must suppress auto --tensor-split: {none_params:?}"
    );

    // 3. "CUDA0": --device CUDA0 IS emitted and auto_tensor_split is suppressed
    let mut cuda0_global = HashMap::new();
    cuda0_global.insert("device".to_owned(), serde_json::json!("CUDA0"));
    assert!(
        llama_herd::launcher::is_single_gpu_device(&cuda0_global),
        "device=CUDA0 must suppress auto tensor split"
    );
    let cuda0_params = build_launch_parameters(
        &exe_path,
        &model_path,
        &assets,
        &settings,
        &cuda0_global,
        8080,
    );
    assert!(
        cuda0_params.windows(2).any(|w| w == ["--device", "CUDA0"]),
        "device=CUDA0 must emit --device CUDA0: {cuda0_params:?}"
    );
    assert!(
        !cuda0_params.iter().any(|p| p == "--tensor-split"),
        "device=CUDA0 must suppress auto --tensor-split: {cuda0_params:?}"
    );

    Ok(())
}

#[test]
fn test_single_mode_mmproj_device_routing() -> TestResult {
    let exe_path = PathBuf::from("llama-server");
    let model_path = PathBuf::from("vision-model.gguf");
    let empty_assets = ModelAssets {
        config: HashMap::new(),
        jinja_template: None,
    };

    let mut global_cuda1 = HashMap::new();
    global_cuda1.insert("mmproj-device".to_owned(), serde_json::json!("CUDA1"));

    // 1. settings.mmproj = Some(...) + global mmproj-device = "CUDA1" -> --mmproj-device CUDA1
    let vision_settings = UserSettings {
        mmproj: Some(PathBuf::from("mmproj-f16.gguf")),
        ..UserSettings::default()
    };
    let params_global = build_launch_parameters(
        &exe_path,
        &model_path,
        &empty_assets,
        &vision_settings,
        &global_cuda1,
        8080,
    );
    assert!(
        params_global
            .windows(2)
            .any(|w| w == ["--mmproj-device", "CUDA1"]),
        "global mmproj-device must emit --mmproj-device CUDA1 when mmproj is active: {params_global:?}"
    );

    // 2. Model [llama-server-long] mmproj-device = "none" overrides global "CUDA1"
    let mut model_long = serde_json::Map::new();
    model_long.insert("mmproj-device".to_owned(), serde_json::json!("none"));
    let mut model_cfg = HashMap::new();
    model_cfg.insert(
        "llama-server-long".to_owned(),
        serde_json::Value::Object(model_long),
    );
    let model_assets = ModelAssets {
        config: model_cfg,
        jinja_template: None,
    };
    let params_model_override = build_launch_parameters(
        &exe_path,
        &model_path,
        &model_assets,
        &vision_settings,
        &global_cuda1,
        8080,
    );
    assert!(
        params_model_override
            .windows(2)
            .any(|w| w == ["--mmproj-device", "none"]),
        "model mmproj-device=none must override global CUDA1: {params_model_override:?}"
    );
    assert!(
        !params_model_override.iter().any(|p| p == "CUDA1"),
        "overridden global CUDA1 must not appear: {params_model_override:?}"
    );

    // 3. settings.override_params.mmproj_device overrides both model and global
    let mut override_settings = vision_settings.clone();
    override_settings.override_params.mmproj_device = Some("CUDA0".to_owned());
    let params_user_override = build_launch_parameters(
        &exe_path,
        &model_path,
        &model_assets,
        &override_settings,
        &global_cuda1,
        8080,
    );
    assert!(
        params_user_override
            .windows(2)
            .any(|w| w == ["--mmproj-device", "CUDA0"]),
        "UserSettings override_params.mmproj_device=CUDA0 must override model and global: {params_user_override:?}"
    );

    // 3b. [llama-herd.variant-overrides.vision] mmproj-device overrides [llama-server-long] in Single Mode
    let mut variant_vision_map = serde_json::Map::new();
    variant_vision_map.insert("mmproj-device".to_owned(), serde_json::json!("Vulkan0"));
    let mut variant_overrides_map = serde_json::Map::new();
    variant_overrides_map.insert(
        "vision".to_owned(),
        serde_json::Value::Object(variant_vision_map),
    );
    let mut lh_map = serde_json::Map::new();
    lh_map.insert(
        "variant-overrides".to_owned(),
        serde_json::Value::Object(variant_overrides_map),
    );
    let mut variant_cfg = model_assets.config.clone();
    variant_cfg.insert("llama-herd".to_owned(), serde_json::Value::Object(lh_map));
    let variant_assets = ModelAssets {
        config: variant_cfg,
        jinja_template: None,
    };
    let params_variant_override = build_launch_parameters(
        &exe_path,
        &model_path,
        &variant_assets,
        &vision_settings,
        &global_cuda1,
        8080,
    );
    assert!(
        params_variant_override
            .windows(2)
            .any(|w| w == ["--mmproj-device", "Vulkan0"]),
        "variant-overrides.vision mmproj-device must override model and global in Single Mode: {params_variant_override:?}"
    );

    // 3c. Empty override_params.mmproj_device inherits global rather than suppressing it
    let mut empty_override_settings = vision_settings.clone();
    empty_override_settings.override_params.mmproj_device = Some(String::new());
    let params_empty_override = build_launch_parameters(
        &exe_path,
        &model_path,
        &empty_assets,
        &empty_override_settings,
        &global_cuda1,
        8080,
    );
    assert!(
        params_empty_override
            .windows(2)
            .any(|w| w == ["--mmproj-device", "CUDA1"]),
        "empty override_params.mmproj_device must inherit global CUDA1: {params_empty_override:?}"
    );

    // 4. mmproj-device = "auto" / "AUTO" omits --mmproj-device (even when overriding global "CUDA1")
    for auto_val in ["auto", "AUTO"] {
        let mut auto_global = HashMap::new();
        auto_global.insert("mmproj-device".to_owned(), serde_json::json!(auto_val));
        let params_auto = build_launch_parameters(
            &exe_path,
            &model_path,
            &empty_assets,
            &vision_settings,
            &auto_global,
            8080,
        );
        assert!(
            !params_auto.iter().any(|p| p == "--mmproj-device"),
            "global mmproj-device={auto_val} must omit --mmproj-device: {params_auto:?}"
        );

        let mut auto_override_settings = vision_settings.clone();
        auto_override_settings.override_params.mmproj_device = Some(auto_val.to_owned());
        let params_auto_override = build_launch_parameters(
            &exe_path,
            &model_path,
            &empty_assets,
            &auto_override_settings,
            &global_cuda1,
            8080,
        );
        assert!(
            !params_auto_override.iter().any(|p| p == "--mmproj-device"),
            "override mmproj-device={auto_val} must omit --mmproj-device: {params_auto_override:?}"
        );
    }

    // 5. settings.mmproj = None omits --mmproj-device even if global & model set it
    let non_vision_settings = UserSettings {
        mmproj: None,
        ..UserSettings::default()
    };
    let params_no_mmproj = build_launch_parameters(
        &exe_path,
        &model_path,
        &model_assets,
        &non_vision_settings,
        &global_cuda1,
        8080,
    );
    assert!(
        !params_no_mmproj.iter().any(|p| p == "--mmproj-device"),
        "--mmproj-device must not be emitted when settings.mmproj is None: {params_no_mmproj:?}"
    );

    // 6. Uppercase/mixed-case "NONE" normalizes to lowercase "none" for both --device and --mmproj-device
    let mut global_upper_none = HashMap::new();
    global_upper_none.insert("device".to_owned(), serde_json::json!("NONE"));
    global_upper_none.insert("mmproj-device".to_owned(), serde_json::json!("None"));
    let params_upper_none = build_launch_parameters(
        &exe_path,
        &model_path,
        &empty_assets,
        &vision_settings,
        &global_upper_none,
        8080,
    );
    assert!(
        params_upper_none
            .windows(2)
            .any(|w| w == ["--device", "none"]),
        "device='NONE' must normalize to lowercase 'none': {params_upper_none:?}"
    );
    assert!(
        params_upper_none
            .windows(2)
            .any(|w| w == ["--mmproj-device", "none"]),
        "mmproj-device='None' must normalize to lowercase 'none': {params_upper_none:?}"
    );

    // 7. clear_mmproj_device clears TOML model mmproj-device so launch falls back to global_config
    let mut global_none = HashMap::new();
    global_none.insert("mmproj-device".to_owned(), serde_json::json!("none"));
    let clear_settings = UserSettings {
        mmproj: Some(PathBuf::from("mmproj.gguf")),
        clear_mmproj_device: true,
        ..UserSettings::default()
    };
    let params_cleared = build_launch_parameters(
        &exe_path,
        &model_path,
        &model_assets,
        &clear_settings,
        &global_none,
        8080,
    );
    assert!(
        params_cleared
            .windows(2)
            .any(|w| w == ["--mmproj-device", "none"]),
        "clear_mmproj_device must strip model TOML mmproj-device and fall back to global 'none': {params_cleared:?}"
    );

    Ok(())
}

#[test]
fn test_router_mode_cli_omits_mmproj_device_and_respects_device_none() -> TestResult {
    let exe_path = PathBuf::from("llama-server");
    let preset_path = PathBuf::from("/models/models-preset.ini");

    let mut global_config = HashMap::new();
    global_config.insert("mmproj-device".to_owned(), serde_json::json!("CUDA1"));
    global_config.insert("device".to_owned(), serde_json::json!("none"));

    let router_params =
        build_router_launch_parameters(&exe_path, &preset_path, &global_config, 8080);

    assert!(
        router_params.windows(2).any(|w| w == ["--device", "none"]),
        "router mode must emit --device none when device=none: {router_params:?}"
    );
    assert!(
        !router_params.iter().any(|p| p == "--mmproj-device"),
        "router mode CLI must never emit --mmproj-device: {router_params:?}"
    );
    assert!(
        !router_params.iter().any(|p| p == "--tensor-split"),
        "router mode with device=none must suppress auto --tensor-split: {router_params:?}"
    );

    let mut global_auto = HashMap::new();
    global_auto.insert("mmproj-device".to_owned(), serde_json::json!("CUDA1"));
    global_auto.insert("device".to_owned(), serde_json::json!("AUTO"));
    let router_auto = build_router_launch_parameters(&exe_path, &preset_path, &global_auto, 8080);
    assert!(
        !router_auto.iter().any(|p| p == "--device"),
        "router mode with device=AUTO must omit --device: {router_auto:?}"
    );
    assert!(
        !router_auto.iter().any(|p| p == "--mmproj-device"),
        "router mode CLI must never emit --mmproj-device: {router_auto:?}"
    );

    Ok(())
}
