#![allow(
    missing_docs,
    unused_qualifications,
    clippy::all,
    clippy::pedantic,
    clippy::nursery,
    clippy::cargo,
    clippy::restriction
)]

use llama_herd::config::{
    calculate_ngl, format_arg_name, format_ctx_display, format_ini_key, get_global_config_string,
    get_optimal_threads, is_restricted_key, is_restricted_short_key, load_settings_from_ini,
    load_toml_safe, load_toml_silent, parse_ctx, parse_ctx_str, parse_settings_ini,
    remove_global_config_value, update_global_config_value,
};
use serde_json::json;
use std::fs::File;
use std::io::Write;
use tempfile::tempdir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn test_parse_ctx_values() -> TestResult {
    // Given different JSON types representing context sizes
    // When calling parse_ctx
    // Then correct context size integers are returned

    // 1. Valid numbers
    assert_eq!(parse_ctx(&json!(4096)).unwrap(), 4096);
    assert_eq!(parse_ctx(&json!(8192.0)).unwrap(), 8192);

    // 2. String representation with suffix 'k' or 'K'
    assert_eq!(parse_ctx(&json!("128k")).unwrap(), 131072);
    assert_eq!(parse_ctx(&json!("8K")).unwrap(), 8192);
    assert_eq!(parse_ctx(&json!("  4096  ")).unwrap(), 4096);

    // 3. Fallbacks for invalid/null types
    assert!(parse_ctx(&json!(null)).is_err());
    assert!(parse_ctx(&json!([])).is_err());
    assert!(parse_ctx(&json!({})).is_err());

    Ok(())
}

#[test]
fn test_parse_ctx_str_edge_cases() -> TestResult {
    // Given edge case context size strings (empty, invalid format, overflows)
    // When calling parse_ctx_str
    // Then it returns either the parsed value or the fallback context size (131072)

    // 1. Empty and invalid inputs
    assert!(parse_ctx_str("").is_err());
    assert!(parse_ctx_str("abc").is_err());
    assert!(parse_ctx_str("k").is_err());

    // 2. Extraneous whitespaces & mixed casing
    assert_eq!(parse_ctx_str("  32K  ").unwrap(), 32768);
    assert_eq!(parse_ctx_str("\n64k\t").unwrap(), 65536);

    // 3. Upper bounds/Overflows (saturating or fallback depending on parse outcome)
    // Very large string numbers that fail to parse as usize will trigger fallback
    assert!(parse_ctx_str(&format!("{}00000000000", usize::MAX)).is_err());
    assert_eq!(
        parse_ctx_str(&format!("{}", usize::MAX)).unwrap(),
        usize::MAX
    );

    Ok(())
}

#[test]
fn test_get_optimal_threads_format() -> TestResult {
    // Given the CPU core count querying helper
    // When calling get_optimal_threads
    // Then it returns a valid integer string representation that is greater than or equal to 1

    let threads_str = get_optimal_threads();
    assert!(!threads_str.is_empty());

    let parsed_val = threads_str.parse::<usize>()?;
    assert!(parsed_val >= 1);

    Ok(())
}

#[test]
fn test_calculate_ngl_logic() -> TestResult {
    // Given inputs for calculating number of GPU layers (ngl)
    // When calling calculate_ngl with layer counts and subtraction tokens
    // Then it performs correct saturating arithmetic or fallback selection

    // 1. Subtraction format "--N" (saturating subtract from total layers)
    assert_eq!(calculate_ngl("--4", "auto", Some(32)), "28");
    // Underflow / saturating check
    assert_eq!(calculate_ngl("--40", "auto", Some(32)), "0");

    // 2. Fallbacks when total layers are unknown
    assert_eq!(calculate_ngl("--4", "auto", None), "--4");

    // 3. Empty input defaults
    assert_eq!(calculate_ngl("", "auto", Some(32)), "auto");
    assert_eq!(calculate_ngl("", "32", None), "32");

    // 4. Custom integer values passed directly
    assert_eq!(calculate_ngl("16", "auto", Some(32)), "16");

    Ok(())
}

#[test]
fn test_is_restricted_key_checks() -> TestResult {
    // Given configuration keys
    // When checked via is_restricted_key
    // Then restricted options return true, and customizable pass-through keys return false

    // 1. Long forms
    assert!(is_restricted_key("ctx-size"));
    assert!(is_restricted_key("total-layers"));
    assert!(is_restricted_key("n-gpu-layers"));
    assert!(is_restricted_key("temp"));
    assert!(is_restricted_key("log-verbosity"));
    assert!(is_restricted_key("verbosity"));
    assert!(is_restricted_key("lv"));
    assert!(is_restricted_key("custom-name"));
    assert!(is_restricted_key("custom-names"));
    assert!(is_restricted_key("is-default"));

    // 2. Pass-through keys
    assert!(!is_restricted_key("slot-prompt-similarity"));
    assert!(!is_restricted_key("sps"));

    Ok(())
}

#[test]
fn test_format_arg_name_mapping() -> TestResult {
    // Given user custom keys
    // When calling format_arg_name
    // Then it formats to double dashes
    assert_eq!(
        format_arg_name("slot-prompt-similarity"),
        Some("--slot-prompt-similarity".to_owned())
    );
    assert_eq!(format_arg_name("sps"), Some("--sps".to_owned()));

    Ok(())
}

#[test]
fn test_format_ini_key_mapping() -> TestResult {
    // Given keys intended for preset INI formatting
    // When calling format_ini_key
    // Then it returns the key unchanged
    assert_eq!(
        format_ini_key("slot-prompt-similarity"),
        Some("slot-prompt-similarity".to_owned())
    );
    assert_eq!(format_ini_key("sps"), Some("sps".to_owned()));

    Ok(())
}

#[test]
fn test_parse_settings_ini_content() -> TestResult {
    // Given an INI string containing comments, sections, global section, and keys
    // When calling parse_settings_ini
    // Then a nested Map structure of sections to key-value pairs is correctly constructed

    let content = r#"
        # Comment line
        ; Another comment
        
        [*]
        flash-attn = auto
        kv-unified = true

        [gemma-2]
        model = gemma-2b.gguf
        ctx-size = 8192
    "#;

    let parsed = parse_settings_ini(content);

    // Assert section exists
    assert!(parsed.contains_key("*"));
    assert!(parsed.contains_key("gemma-2"));

    // Assert values
    let global = parsed.get("*").unwrap();
    assert_eq!(global.get("flash-attn").unwrap(), "auto");
    assert_eq!(global.get("kv-unified").unwrap(), "true");

    let preset = parsed.get("gemma-2").unwrap();
    assert_eq!(preset.get("model").unwrap(), "gemma-2b.gguf");
    assert_eq!(preset.get("ctx-size").unwrap(), "8192");

    Ok(())
}

#[test]
fn test_load_settings_from_ini_merge() -> TestResult {
    // Given a temporary INI file with default and specific preset values
    // When load_settings_from_ini is called
    // Then global defaults are merged and overwritten by specific preset values

    let dir = tempdir()?;
    let path = dir.path().join("preset.ini");

    let content = r#"
        [*]
        flash-attn = auto
        temp = 0.8

        [my-preset]
        model = test.gguf
        temp = 0.5
    "#;

    File::create(&path)?.write_all(content.as_bytes())?;

    // Load non-existing file should return None
    assert!(load_settings_from_ini("my-preset", &dir.path().join("nonexistent.ini")).is_none());

    // Load existing preset
    let loaded = load_settings_from_ini("my-preset", &path).unwrap();
    assert_eq!(loaded.get("flash-attn").unwrap(), "auto"); // from global *
    assert_eq!(loaded.get("model").unwrap(), "test.gguf"); // from my-preset
    assert_eq!(loaded.get("temp").unwrap(), "0.5"); // overridden from my-preset

    // Load non-existing preset within existing file should return None
    assert!(load_settings_from_ini("missing-preset", &path).is_none());

    Ok(())
}

#[test]
fn test_load_toml_skips_invalid_keys() -> TestResult {
    // Given a temporary TOML file containing tables and keys
    // When calling load_toml_silent or load_toml_safe
    // Then invalid keys containing underscores or leading dashes are skipped from the map

    let dir = tempdir()?;
    let path = dir.path().join("model.toml");

    let content = r#"
        host = "127.0.0.1"
        invalid_underscore_key = "value"
        -invalid-dash-start = 123
        [llama-herd]
        is-draft = true
        [llama-server-short]
        sps = 0.85
        [llama-server-long]
        ctx-size = "128k"
    "#;

    File::create(&path)?.write_all(content.as_bytes())?;

    // 1. Using silent loader
    let loaded_silent = load_toml_silent(&path);
    assert_eq!(
        loaded_silent.get("host").unwrap().as_str().unwrap(),
        "127.0.0.1"
    );
    let lh = loaded_silent
        .get("llama-herd")
        .unwrap()
        .as_object()
        .unwrap();
    assert!(lh.get("is-draft").unwrap().as_bool().unwrap());

    let short = loaded_silent
        .get("llama-server-short")
        .unwrap()
        .as_object()
        .unwrap();
    assert_eq!(short.get("sps").unwrap().as_f64().unwrap(), 0.85);

    let long = loaded_silent
        .get("llama-server-long")
        .unwrap()
        .as_object()
        .unwrap();
    assert_eq!(long.get("ctx-size").unwrap().as_str().unwrap(), "128k");

    assert!(!loaded_silent.contains_key("invalid_underscore_key"));
    assert!(!loaded_silent.contains_key("-invalid-dash-start"));

    // 2. Using safe loader
    let loaded_safe = load_toml_safe(&path).unwrap();
    assert_eq!(
        loaded_safe.get("host").unwrap().as_str().unwrap(),
        "127.0.0.1"
    );
    assert!(!loaded_safe.contains_key("invalid_underscore_key"));
    assert!(!loaded_safe.contains_key("-invalid-dash-start"));

    // Non-existent file safety
    let missing_path = dir.path().join("missing.toml");
    assert!(load_toml_silent(&missing_path).is_empty());
    assert!(load_toml_safe(&missing_path).is_err());

    Ok(())
}

#[test]
fn test_load_toml_silent_internal() {
    let test_path = std::path::Path::new("test_config_internal.toml");
    {
        let mut file = File::create(test_path).unwrap();
        std::io::Write::write_all(
            &mut file,
            b"host = \"127.0.0.1\"\nport = 8080\nthreads = 4\ntemp = 0.8\ninvalid_key = 123\n-invalid-dash = 456\n"
        ).unwrap();
    }

    let cfg = load_toml_silent(test_path);
    assert_eq!(cfg.get("host").unwrap().as_str().unwrap(), "127.0.0.1");
    assert_eq!(cfg.get("port").unwrap().as_i64().unwrap(), 8080);
    assert_eq!(cfg.get("threads").unwrap().as_i64().unwrap(), 4);
    assert_eq!(cfg.get("temp").unwrap().as_f64().unwrap(), 0.8);
    assert!(!cfg.contains_key("invalid_key"));
    assert!(!cfg.contains_key("-invalid-dash"));
    let _ = std::fs::remove_file(test_path);
}

#[test]
fn test_is_restricted_key_internal() {
    assert!(is_restricted_key("ctx-size"));
    assert!(is_restricted_key("total-layers"));
    assert!(is_restricted_key("n-gpu-layers"));
    assert!(is_restricted_key("temp"));
    assert!(is_restricted_key("log-verbosity"));
    assert!(is_restricted_key("verbosity"));
    assert!(is_restricted_key("lv"));
    assert!(is_restricted_key("custom-name"));
    assert!(is_restricted_key("custom-names"));
    assert!(is_restricted_key("is-default"));
    assert!(is_restricted_key("models-dir"));
    assert!(is_restricted_key("theme"));
    assert!(is_restricted_key("theme-transparent"));

    assert!(!is_restricted_key("slot-prompt-similarity"));
}

#[test]
fn test_format_arg_name_internal() {
    assert_eq!(
        format_arg_name("slot-prompt-similarity"),
        Some("--slot-prompt-similarity".to_owned())
    );
}

#[test]
fn test_format_ini_key_internal() {
    assert_eq!(
        format_ini_key("slot-prompt-similarity"),
        Some("slot-prompt-similarity".to_owned())
    );
}

#[test]
fn test_get_global_config_string() -> TestResult {
    use std::collections::HashMap;

    let mut config = HashMap::new();
    config.insert("host".to_owned(), serde_json::json!("127.0.0.1"));
    config.insert("port".to_owned(), serde_json::json!(8080));
    config.insert("ui".to_owned(), serde_json::json!(true));

    // Test direct root lookup
    assert_eq!(
        get_global_config_string(&config, "host", "0.0.0.0"),
        "127.0.0.1"
    );
    assert_eq!(get_global_config_string(&config, "port", "auto"), "8080");
    assert_eq!(get_global_config_string(&config, "ui", "false"), "true");

    // Test fallback
    assert_eq!(
        get_global_config_string(&config, "missing-key", "fallback-val"),
        "fallback-val"
    );

    // Test nesting llama-herd
    let mut herd_table = serde_json::Map::new();
    herd_table.insert("ui".to_owned(), serde_json::json!(false));
    config.insert(
        "llama-herd".to_owned(),
        serde_json::Value::Object(herd_table),
    );

    // Nested llama-herd has priority over root
    assert_eq!(get_global_config_string(&config, "ui", "true"), "false");

    // Test nesting llama-server-long
    let mut long_table = serde_json::Map::new();
    long_table.insert("host".to_owned(), serde_json::json!("192.168.1.1"));
    config.insert(
        "llama-server-long".to_owned(),
        serde_json::Value::Object(long_table),
    );

    // Nested llama-server-long has priority over llama-herd and root
    assert_eq!(
        get_global_config_string(&config, "host", "0.0.0.0"),
        "192.168.1.1"
    );

    Ok(())
}

#[test]
fn test_update_global_config_value() -> TestResult {
    use std::collections::HashMap;

    let mut config = HashMap::new();

    // 1. Initial insert (should go to root)
    update_global_config_value(&mut config, "host", serde_json::json!("127.0.0.1"));
    assert_eq!(config.get("host").unwrap().as_str().unwrap(), "127.0.0.1");

    // 2. Insert with llama-herd present but key not in llama-herd (should still go to root)
    let herd_table = serde_json::Map::new();
    config.insert(
        "llama-herd".to_owned(),
        serde_json::Value::Object(herd_table),
    );
    update_global_config_value(&mut config, "port", serde_json::json!(8080));
    assert_eq!(config.get("port").unwrap().as_i64().unwrap(), 8080);

    // 3. Update key that is already inside llama-herd
    let mut herd_table = serde_json::Map::new();
    herd_table.insert("ui".to_owned(), serde_json::json!(true));
    config.insert(
        "llama-herd".to_owned(),
        serde_json::Value::Object(herd_table),
    );

    update_global_config_value(&mut config, "ui", serde_json::json!(false));
    let updated_herd = config.get("llama-herd").unwrap().as_object().unwrap();
    assert!(!updated_herd.get("ui").unwrap().as_bool().unwrap());
    assert!(!config.contains_key("ui")); // should not be at root

    // 4. Update key that is already inside llama-server-long
    let mut long_table = serde_json::Map::new();
    long_table.insert("host".to_owned(), serde_json::json!("127.0.0.1"));
    config.insert(
        "llama-server-long".to_owned(),
        serde_json::Value::Object(long_table),
    );

    update_global_config_value(&mut config, "host", serde_json::json!("0.0.0.0"));
    let updated_long = config
        .get("llama-server-long")
        .unwrap()
        .as_object()
        .unwrap();
    assert_eq!(
        updated_long.get("host").unwrap().as_str().unwrap(),
        "0.0.0.0"
    );
    // root "host" is unchanged
    assert_eq!(config.get("host").unwrap().as_str().unwrap(), "127.0.0.1");

    Ok(())
}

#[test]
fn test_remove_global_config_value() -> TestResult {
    use std::collections::HashMap;

    let mut config = HashMap::new();
    config.insert("host".to_owned(), serde_json::json!("127.0.0.1"));

    // 1. Remove root value
    remove_global_config_value(&mut config, "host");
    assert!(!config.contains_key("host"));

    // 2. Remove nested value, verifying table cleanup
    let mut herd_table = serde_json::Map::new();
    herd_table.insert("ui".to_owned(), serde_json::json!(false));
    herd_table.insert("models-max".to_owned(), serde_json::json!(2));
    config.insert(
        "llama-herd".to_owned(),
        serde_json::Value::Object(herd_table),
    );

    // Remove one nested key (table still has models-max, so table should remain)
    remove_global_config_value(&mut config, "ui");
    assert!(config.contains_key("llama-herd"));
    let updated_herd = config.get("llama-herd").unwrap().as_object().unwrap();
    assert!(!updated_herd.contains_key("ui"));
    assert_eq!(updated_herd.get("models-max").unwrap().as_i64().unwrap(), 2);

    // Remove the last nested key (table is now empty, so table should be removed)
    remove_global_config_value(&mut config, "models-max");
    assert!(!config.contains_key("llama-herd"));

    Ok(())
}

#[test]
fn test_variants_key_is_restricted() {
    assert!(
        llama_herd::config::RESTRICTED_LONG.contains(&"variants"),
        "RESTRICTED_LONG must contain 'variants' to guard against server CLI flag injection"
    );
    assert!(
        llama_herd::config::RESTRICTED_LONG.contains(&"is-default"),
        "RESTRICTED_LONG must contain 'is-default' to guard against server CLI flag injection"
    );
}

#[test]
fn test_format_ctx_display() {
    // Exact multiples (power of 2)
    assert_eq!(format_ctx_display("131072"), "131072 (128k)");
    assert_eq!(format_ctx_display("65536"), "65536 (64k)");
    assert_eq!(format_ctx_display("32768"), "32768 (32k)");

    // Exact multiples (non-power of 2)
    assert_eq!(format_ctx_display("128000"), "128000 (125k)");

    // Inexact approximations (no decimals, integer division)
    assert_eq!(format_ctx_display("131584"), "131584 (~128k)");
    assert_eq!(format_ctx_display("130560"), "130560 (~127k)");
    assert_eq!(format_ctx_display("131900"), "131900 (~128k)");

    // Suffix input normalization
    assert_eq!(format_ctx_display("128k"), "131072 (128k)");
    assert_eq!(format_ctx_display("128K"), "131072 (128k)");
    assert_eq!(format_ctx_display("64k"), "65536 (64k)");

    // Boundary & small values
    assert_eq!(format_ctx_display("0"), "0 (0k)");
    assert_eq!(format_ctx_display("512"), "512 (~0k)");

    // Fallbacks
    assert_eq!(format_ctx_display(""), "");
    assert_eq!(format_ctx_display("   "), "");
    assert_eq!(format_ctx_display("invalid"), "invalid");
}

#[test]
fn test_hidden_and_is_hidden_are_restricted_keys() {
    assert!(is_restricted_key("hidden"));
    assert!(is_restricted_key("is-hidden"));
}

#[test]
fn test_alias_and_a_are_restricted_keys() {
    assert!(is_restricted_key("alias"));
    assert!(is_restricted_short_key("a"));
}

#[test]
fn test_theme_and_transparency_global_config() {
    let mut config = std::collections::HashMap::new();
    let mut herd_table = serde_json::Map::new();
    herd_table.insert(
        "theme".into(),
        serde_json::Value::String("gruvbox-dark".into()),
    );
    herd_table.insert("theme-transparent".into(), serde_json::Value::Bool(true));
    config.insert("llama-herd".into(), serde_json::Value::Object(herd_table));

    let theme_val = get_global_config_string(&config, "theme", "default");
    assert_eq!(theme_val, "gruvbox-dark");
}

#[test]
fn test_strongly_typed_model_toml_config() {
    use llama_herd::config::model::ModelTomlConfig;

    let toml_str = r#"
[llama-herd]
custom-name = "MyAwesomeModel"
variants = ["base", "vision"]
hidden = true
total-layers = 32

[llama-herd.variant-overrides.vision]
custom-name = "MyVisionModel"
mmproj = "mmproj-model-f16.gguf"

[llama-server-long]
ctx-size = "131072"
ngl = "auto"
temp = 0.7
top-p = 0.9
n-cpu-moe = 4
moe-cache-mib = 1024

[custom-section]
foo = "bar"
"#;

    let parsed = ModelTomlConfig::from_toml_str(toml_str).expect("Valid TOML");
    assert_eq!(
        parsed.llama_herd.custom_name,
        Some(serde_json::json!("MyAwesomeModel"))
    );
    assert_eq!(parsed.llama_herd.hidden, Some(true));
    assert_eq!(parsed.llama_herd.total_layers, Some(32));
    assert_eq!(parsed.llama_server.temp, Some(0.7));
    assert_eq!(parsed.llama_server.top_p, Some(0.9));
    assert_eq!(parsed.llama_server.n_cpu_moe, Some(4));
    assert_eq!(parsed.llama_server.moe_cache_mib, Some(1024));
    assert_eq!(
        parsed.get_custom_name_for_variant("vision"),
        Some("MyVisionModel")
    );
    assert_eq!(
        parsed.get_custom_name_for_variant("base"),
        Some("MyAwesomeModel")
    );

    // Serialization roundtrip
    let reserialized = parsed.to_toml_string().expect("Serialization succeeded");
    let reparsed = ModelTomlConfig::from_toml_str(&reserialized).expect("Reparsing succeeded");
    assert_eq!(reparsed.llama_server.temp, Some(0.7));
    assert_eq!(reparsed.llama_herd.hidden, Some(true));
}

#[test]
fn test_sanitization_blocks_whitespace_keys_and_shell_metachars() {
    use llama_herd::config::{is_invalid_key, is_restricted_key, is_safe_value};
    use serde_json::json;

    // Key validation
    assert!(is_invalid_key(""));
    assert!(is_invalid_key(" model"));
    assert!(is_invalid_key("model "));
    assert!(is_invalid_key("-model"));
    assert!(is_invalid_key("bad_key"));
    assert!(is_invalid_key("key=val"));
    assert!(is_invalid_key("bad[section]"));
    assert!(is_invalid_key("bad.key"));
    assert!(is_invalid_key("bad\"key"));
    assert!(is_invalid_key("bad'key"));
    assert!(is_invalid_key("line\nbreak"));
    assert!(is_invalid_key("null\0byte"));
    assert!(!is_invalid_key("slot-prompt-similarity"));

    assert!(is_restricted_key(" model"));
    assert!(is_restricted_key("spec-draft-max"));
    assert!(is_restricted_key("spec-draft-n-max"));
    assert!(is_restricted_key("draft"));
    assert!(is_restricted_key("draft-ngl"));
    assert!(is_restricted_key("draft-model"));
    assert!(is_restricted_key("api-key"));
    assert!(is_restricted_key("cache-ram"));
    assert!(is_restricted_key("fit-on"));
    assert!(is_restricted_key("llama-server"));
    assert!(is_restricted_key("server-path"));
    assert!(is_restricted_key("models-path"));
    assert!(is_restricted_key("is-default"));

    // Value validation
    assert!(!is_safe_value(&serde_json::Value::Null));
    assert!(!is_safe_value(&json!("-.")));
    assert!(!is_safe_value(&json!("-1.2.3")));
    assert!(!is_safe_value(&json!("-nan")));
    assert!(!is_safe_value(&json!("-inf")));
    assert!(!is_safe_value(&json!("abc;rm -rf /")));
    assert!(!is_safe_value(&json!("val|cat")));
    assert!(!is_safe_value(&json!("val&bg")));
    assert!(!is_safe_value(&json!("val`id`")));
    assert!(!is_safe_value(&json!("val$HOME")));
    assert!(!is_safe_value(&json!("val>out")));
    assert!(!is_safe_value(&json!("val<in")));
    assert!(!is_safe_value(&json!("val\n--evil")));
    assert!(!is_safe_value(&json!("val\r--evil")));
    assert!(!is_safe_value(&json!("val\0--evil")));
    assert!(is_safe_value(&json!("-1")));
    assert!(is_safe_value(&json!("-0.5")));
    assert!(is_safe_value(&json!(4096)));
}

#[test]
fn test_model_toml_accepts_bool_reasoning_preserve_and_int_draft_ngl() {
    let dir = tempfile::tempdir().expect("tempdir");
    let toml_path = dir.path().join("model.toml");
    std::fs::write(
        &toml_path,
        r#"
[llama-herd]
draft-ngl = 12
variants = "base, vision"

[llama-herd.variant-overrides.vision]
ctx-size = "64k"
ngl = 32
temp = 0.7
top-p = 0.9
top-k = 40

[llama-herd.variant-overrides.alt]
n-gpu-layers = 16
ctx-size = 8192

[llama-server-long]
reasoning-preserve = true
"#,
    )
    .expect("write");

    let (parsed, err) = llama_herd::config::load_model_toml_with_status(&toml_path);
    assert!(err.is_none(), "unexpected error: {err:?}");
    assert_eq!(parsed.llama_herd.draft_ngl.as_deref(), Some("12"));
    assert_eq!(
        parsed.llama_server.reasoning_preserve.as_deref(),
        Some("true")
    );
    let overrides = parsed
        .llama_herd
        .variant_overrides
        .as_ref()
        .expect("variant_overrides");
    let vis = overrides.get("vision").expect("vision override");
    assert_eq!(vis.ctx_size.as_deref(), Some("64k"));
    assert_eq!(vis.ngl.as_deref(), Some("32"));
    assert_eq!(vis.temp, Some(0.7));
    assert_eq!(vis.top_p, Some(0.9));
    assert_eq!(vis.top_k, Some(40));

    let alt = overrides.get("alt").expect("alt override");
    assert_eq!(alt.ngl.as_deref(), Some("16"));
    assert_eq!(alt.ctx_size.as_deref(), Some("8192"));

    // Invalid TOML reports status error without panicking
    let bad_path = dir.path().join("broken.toml");
    std::fs::write(&bad_path, "not = [valid toml").expect("write broken");
    let (_default_cfg, status_err) = llama_herd::config::load_model_toml_with_status(&bad_path);
    assert!(status_err.is_some());
}

#[test]
fn test_save_config_omits_null_handles_relative_filename_and_sorts_keys() {
    let dir = tempfile::tempdir().expect("tempdir");
    let cfg_path = dir.path().join("config.toml");
    let mut map = std::collections::HashMap::new();
    map.insert("z-key".to_owned(), serde_json::json!(1));
    map.insert("a-key".to_owned(), serde_json::json!("ok"));
    map.insert("null-key".to_owned(), serde_json::Value::Null);
    let mut nested = serde_json::Map::new();
    nested.insert("keep".to_owned(), serde_json::json!(true));
    nested.insert("drop".to_owned(), serde_json::Value::Null);
    map.insert("nested".to_owned(), serde_json::Value::Object(nested));

    llama_herd::config::save_config(&cfg_path, &map).expect("save cleanly");
    let raw = std::fs::read_to_string(&cfg_path).expect("read");
    assert!(!raw.contains("null-key"));
    assert!(!raw.contains("drop"));
    assert!(raw.contains("keep = true"));
    let a_pos = raw.find("a-key").expect("a-key");
    let z_pos = raw.find("z-key").expect("z-key");
    assert!(a_pos < z_pos, "keys must be deterministically ordered");

    // Relative filename (parent is empty "") must not fail create_dir_all("")
    let rel_path = std::path::Path::new("relative_save_config_test.toml");
    let mut rel_map = std::collections::HashMap::new();
    rel_map.insert("host".to_owned(), serde_json::json!("127.0.0.1"));
    // Run inside tempdir via unique relative path? Use tempdir? Wait: relative path uses CWD; clean up immediately.
    let save_res = llama_herd::config::save_config(rel_path, &rel_map);
    let _ = std::fs::remove_file(rel_path);
    save_res.expect("save relative filename cleanly");
}

#[test]
fn test_parse_settings_ini_merges_duplicate_sections() {
    let ini = "[sec]\na = 1\n[sec]\nb = 2\n";
    let parsed = llama_herd::config::parse_settings_ini(ini);
    let sec = parsed.get("sec").expect("sec");
    assert_eq!(sec.get("a").map(String::as_str), Some("1"));
    assert_eq!(sec.get("b").map(String::as_str), Some("2"));
}

#[test]
fn test_parse_ctx_str_and_calculate_ngl_reject_zero_neg_nan_inf() {
    assert!(parse_ctx_str("0").is_err());
    assert!(parse_ctx_str("0k").is_err());
    assert!(parse_ctx_str("0K").is_err());
    assert!(parse_ctx_str("-1").is_err());
    assert!(parse_ctx_str("NaN").is_err());
    assert!(parse_ctx_str("inf").is_err());

    assert_eq!(calculate_ngl("-1", "auto", Some(32)), "auto");
    assert_eq!(calculate_ngl("NaN", "auto", Some(32)), "auto");
    assert_eq!(calculate_ngl("inf", "auto", Some(32)), "auto");
    assert_eq!(calculate_ngl("-inf", "auto", Some(32)), "auto");
    assert_eq!(calculate_ngl("all", "auto", Some(32)), "all");
}

#[test]
fn test_asset_discovery_ignores_directories_and_empty_stems() {
    use llama_herd::config::{discover_assets, find_similar_config_files, resolve_toml_path};

    let dir = tempfile::tempdir().expect("tempdir");
    let models_dir = dir.path();
    let model_path = models_dir.join("qwen-7b.gguf");
    std::fs::write(&model_path, b"GGUF").expect("write model");

    // Directory named like a matching toml/jinja must be ignored
    std::fs::create_dir_all(models_dir.join("qwen.toml")).expect("mkdir toml");
    std::fs::create_dir_all(models_dir.join("qwen.jinja")).expect("mkdir jinja");
    // Empty stem file ".toml" (stem is ".toml" on Unix or empty stem if "a..toml"? Test ".toml")
    std::fs::write(models_dir.join(".toml"), "bad = true").expect("write dot toml");

    let assets = discover_assets(&model_path, models_dir);
    assert!(assets.config.is_empty());
    assert!(assets.jinja_template.is_none());

    let resolved = resolve_toml_path(&model_path, models_dir);
    assert_eq!(resolved, models_dir.join("qwen-7b.toml"));

    let similar = find_similar_config_files(&model_path, models_dir);
    assert!(
        similar.is_empty(),
        "directories must not appear: {similar:?}"
    );
}

#[test]
fn test_resolve_toml_path_handles_multibyte_utf8_filenames() {
    use llama_herd::config::resolve_toml_path;
    use std::path::Path;

    let dir = tempfile::tempdir().expect("tempdir");
    let models_dir = dir.path();

    assert_eq!(
        resolve_toml_path(Path::new("αβγ"), models_dir),
        models_dir.join("αβγ.toml")
    );
    assert_eq!(
        resolve_toml_path(Path::new("モデル.bin"), models_dir),
        models_dir.join("モデル.bin.toml")
    );
    assert_eq!(
        resolve_toml_path(Path::new("モデル.GGUF"), models_dir),
        models_dir.join("モデル.toml")
    );
}

#[test]
fn test_mmproj_device_is_restricted_and_typed_in_model_config() {
    use llama_herd::config::model::{LlamaServerLongConfig, ModelTomlConfig};
    use llama_herd::config::{RESTRICTED_KEYS, is_restricted_key};

    assert!(
        RESTRICTED_KEYS.contains(&"mmproj-device"),
        "mmproj-device must be in RESTRICTED_KEYS"
    );
    assert!(
        is_restricted_key("mmproj-device"),
        "is_restricted_key must return true for mmproj-device"
    );

    let default_long = LlamaServerLongConfig::default();
    assert!(
        default_long.is_empty(),
        "default LlamaServerLongConfig must be empty"
    );

    let with_only_mmproj_device = LlamaServerLongConfig {
        mmproj_device: Some("none".to_owned()),
        ..Default::default()
    };
    assert!(
        !with_only_mmproj_device.is_empty(),
        "LlamaServerLongConfig::is_empty() must be false when mmproj_device is Some"
    );

    let toml_str = r#"
[llama-server-long]
mmproj-device = "none"

[llama-herd.variant-overrides.vision]
mmproj-device = "CUDA1"
"#;

    let parsed = ModelTomlConfig::from_toml_str(toml_str).expect("valid model TOML");
    assert_eq!(
        parsed.llama_server.mmproj_device.as_deref(),
        Some("none"),
        "[llama-server-long] mmproj-device must deserialize into LlamaServerLongConfig::mmproj_device"
    );
    assert!(
        !parsed.llama_server.is_empty(),
        "parsed llama_server with only mmproj-device must not be empty"
    );

    let overrides = parsed
        .llama_herd
        .variant_overrides
        .as_ref()
        .expect("variant_overrides");
    let vis = overrides.get("vision").expect("vision override");
    assert_eq!(
        vis.mmproj_device.as_deref(),
        Some("CUDA1"),
        "[llama-herd.variant-overrides.vision] mmproj-device must deserialize into VariantOverrideConfig::mmproj_device"
    );

    let serialized = parsed.to_toml_string().expect("serialize model TOML");
    assert!(
        serialized.contains("mmproj-device = \"none\""),
        "serialized TOML must contain mmproj-device = \"none\": {serialized}"
    );
    assert!(
        serialized.contains("mmproj-device = \"CUDA1\""),
        "serialized TOML must contain mmproj-device = \"CUDA1\": {serialized}"
    );
}
