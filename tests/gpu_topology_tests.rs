//! Integration tests for GPU topology scanner and driver output parsers.

use llama_herd::config::is_restricted_key;
use llama_herd::discovery::{
    DriverType, GpuDevice, ServerDevice, calculate_tensor_split,
    convert_gpu_topology_to_server_devices, invalidate_server_devices_cache,
    parse_list_devices_output, parse_nvidia_smi_output, parse_rocm_smi_output, parse_wddm_output,
    scan_gpu_topology, scan_server_devices, scan_server_devices_uncached,
};
use std::path::Path;

#[test]
fn test_parse_nvidia_smi_output() {
    let sample = r"
index, name, memory.total [MiB], memory.free [MiB]
0, NVIDIA GeForce RTX 4090, 24564 MiB, 22000 MiB
1, NVIDIA RTX A6000, 49152 MiB, 45000 MiB
";

    let devices = parse_nvidia_smi_output(sample);
    assert_eq!(devices.len(), 2);

    assert_eq!(devices[0].index, 0);
    assert_eq!(devices[0].name, "NVIDIA GeForce RTX 4090");
    assert_eq!(devices[0].total_vram_mb, 24564);
    assert_eq!(devices[0].free_vram_mb, 22000);
    assert_eq!(devices[0].driver_type, DriverType::Cuda);

    assert_eq!(devices[1].index, 1);
    assert_eq!(devices[1].name, "NVIDIA RTX A6000");
    assert_eq!(devices[1].total_vram_mb, 49152);
    assert_eq!(devices[1].free_vram_mb, 45000);
    assert_eq!(devices[1].driver_type, DriverType::Cuda);
}

#[test]
fn test_parse_rocm_smi_output() {
    // Test key-value CLI format
    let kv_sample = r"
==================== ROCm System Management Interface ====================
GPU[0]		: Device Name: AMD Radeon RX 7900 XTX
GPU[0]		: VRAM Total Memory (B): 25769803776
GPU[0]		: VRAM Total Free Memory (B): 21474836480
GPU[1]		: Device Name: AMD Radeon RX 6800 XT
GPU[1]		: VRAM Total Memory (B): 17179869184
GPU[1]		: VRAM Total Used Memory (B): 4294967296
==========================================================================
";

    let devices = parse_rocm_smi_output(kv_sample);
    assert_eq!(devices.len(), 2);

    assert_eq!(devices[0].index, 0);
    assert_eq!(devices[0].name, "AMD Radeon RX 7900 XTX");
    assert_eq!(devices[0].total_vram_mb, 24576);
    assert_eq!(devices[0].free_vram_mb, 20480);
    assert_eq!(devices[0].driver_type, DriverType::Rocm);

    assert_eq!(devices[1].index, 1);
    assert_eq!(devices[1].name, "AMD Radeon RX 6800 XT");
    assert_eq!(devices[1].total_vram_mb, 16384);
    assert_eq!(devices[1].free_vram_mb, 12288);
    assert_eq!(devices[1].driver_type, DriverType::Rocm);

    // Test CSV format fallback
    let csv_sample = r"
index, name, total_vram, free_vram
0, AMD Radeon RX 7900 XTX, 24576 MiB, 20480 MiB
";
    let csv_devices = parse_rocm_smi_output(csv_sample);
    assert_eq!(csv_devices.len(), 1);
    assert_eq!(csv_devices[0].name, "AMD Radeon RX 7900 XTX");
    assert_eq!(csv_devices[0].total_vram_mb, 24576);
}

#[test]
fn test_parse_wddm_output() {
    // Test PowerShell ConvertTo-Csv output
    let csv_sample = r#"
"Name","AdapterRAM"
"NVIDIA GeForce RTX 3080","10737418240"
"Intel(R) UHD Graphics 770","1073741824"
"#;

    let devices = parse_wddm_output(csv_sample);
    assert_eq!(devices.len(), 2);

    assert_eq!(devices[0].index, 0);
    assert_eq!(devices[0].name, "NVIDIA GeForce RTX 3080");
    assert_eq!(devices[0].total_vram_mb, 10240);
    assert_eq!(devices[0].driver_type, DriverType::Wddm);

    assert_eq!(devices[1].index, 1);
    assert_eq!(devices[1].name, "Intel(R) UHD Graphics 770");
    assert_eq!(devices[1].total_vram_mb, 1024);
    assert_eq!(devices[1].driver_type, DriverType::Wddm);
}

#[test]
fn test_scan_gpu_topology_fallback() {
    let devices = scan_gpu_topology();
    // Verify scan returns a valid Vec (either empty on systems without supported GPU tools, or detected GPUs)
    for dev in &devices {
        assert_ne!(dev.name, "");
        assert!(matches!(
            dev.driver_type,
            DriverType::Cuda | DriverType::Rocm | DriverType::Wddm | DriverType::Unknown
        ));
    }
}

#[test]
fn test_tensor_split_symmetric() {
    let gpus = vec![
        GpuDevice {
            index: 0,
            name: "GPU 0".to_owned(),
            total_vram_mb: 24576,
            free_vram_mb: 20000,
            driver_type: DriverType::Cuda,
        },
        GpuDevice {
            index: 1,
            name: "GPU 1".to_owned(),
            total_vram_mb: 24576,
            free_vram_mb: 20000,
            driver_type: DriverType::Cuda,
        },
    ];
    let split = calculate_tensor_split(&gpus, 0.12);
    assert_eq!(split, Some("1,1".to_owned()));
}

#[test]
fn test_tensor_split_asymmetric() {
    let gpus = vec![
        GpuDevice {
            index: 0,
            name: "GPU 0".to_owned(),
            total_vram_mb: 24576,
            free_vram_mb: 20000,
            driver_type: DriverType::Cuda,
        },
        GpuDevice {
            index: 1,
            name: "GPU 1".to_owned(),
            total_vram_mb: 49152,
            free_vram_mb: 40000,
            driver_type: DriverType::Cuda,
        },
    ];
    let split = calculate_tensor_split(&gpus, 0.12);
    assert_eq!(split, Some("1,2".to_owned()));
}

#[test]
fn test_tensor_split_single_gpu() {
    let single_gpu = vec![GpuDevice {
        index: 0,
        name: "GPU 0".to_owned(),
        total_vram_mb: 24576,
        free_vram_mb: 20000,
        driver_type: DriverType::Cuda,
    }];
    assert_eq!(calculate_tensor_split(&single_gpu, 0.12), None);

    let empty_gpus: Vec<GpuDevice> = vec![];
    assert_eq!(calculate_tensor_split(&empty_gpus, 0.12), None);
}

#[test]
fn test_tensor_split_three_gpus() {
    let gpus = vec![
        GpuDevice {
            index: 0,
            name: "GPU 0".to_owned(),
            total_vram_mb: 8192,
            free_vram_mb: 7000,
            driver_type: DriverType::Cuda,
        },
        GpuDevice {
            index: 1,
            name: "GPU 1".to_owned(),
            total_vram_mb: 16384,
            free_vram_mb: 14000,
            driver_type: DriverType::Cuda,
        },
        GpuDevice {
            index: 2,
            name: "GPU 2".to_owned(),
            total_vram_mb: 8192,
            free_vram_mb: 7000,
            driver_type: DriverType::Cuda,
        },
    ];
    let split = calculate_tensor_split(&gpus, 0.12);
    assert_eq!(split, Some("1,2,1".to_owned()));
}

#[test]
fn test_tensor_split_headroom_subtraction() {
    let gpus = vec![
        GpuDevice {
            index: 0,
            name: "GPU 0".to_owned(),
            total_vram_mb: 24576,
            free_vram_mb: 20000,
            driver_type: DriverType::Cuda,
        },
        GpuDevice {
            index: 1,
            name: "GPU 1".to_owned(),
            total_vram_mb: 49152,
            free_vram_mb: 40000,
            driver_type: DriverType::Cuda,
        },
    ];
    assert_eq!(calculate_tensor_split(&gpus, 0.0), Some("1,2".to_owned()));
    assert_eq!(calculate_tensor_split(&gpus, 0.50), Some("1,2".to_owned()));

    let zero_vram = vec![
        GpuDevice {
            index: 0,
            name: "GPU 0".to_owned(),
            total_vram_mb: 0,
            free_vram_mb: 0,
            driver_type: DriverType::Cuda,
        },
        GpuDevice {
            index: 1,
            name: "GPU 1".to_owned(),
            total_vram_mb: 0,
            free_vram_mb: 0,
            driver_type: DriverType::Cuda,
        },
    ];
    assert_eq!(calculate_tensor_split(&zero_vram, 0.12), None);
}

#[test]
fn test_restricted_keys_tensor_split() {
    assert!(is_restricted_key("tensor-split"));
    assert!(is_restricted_key("fit"));
    assert!(is_restricted_key("fitt"));
}

#[test]
fn test_tensor_split_preserves_24gb_plus_16gb_ratio_and_ignores_zero_vram_igpu() {
    use llama_herd::topology::{DriverType, GpuDevice, calculate_tensor_split};

    let gpus_24_16 = vec![
        GpuDevice {
            index: 0,
            name: "RTX 4090".to_owned(),
            total_vram_mb: 24576,
            free_vram_mb: 22000,
            driver_type: DriverType::Cuda,
        },
        GpuDevice {
            index: 1,
            name: "RTX 4080".to_owned(),
            total_vram_mb: 16384,
            free_vram_mb: 15000,
            driver_type: DriverType::Cuda,
        },
    ];
    let split = calculate_tensor_split(&gpus_24_16, 0.12).expect("split");
    assert_eq!(split, "1.5,1");

    // 1 real dGPU + 1 0-MB virtual/iGPU must NOT enable split
    let dgpu_plus_igpu = vec![
        gpus_24_16[1].clone(),
        GpuDevice {
            index: 1,
            name: "Virtual Adapter".to_owned(),
            total_vram_mb: 0,
            free_vram_mb: 0,
            driver_type: DriverType::Wddm,
        },
    ];
    assert_eq!(calculate_tensor_split(&dgpu_plus_igpu, 0.12), None);
}

#[test]
fn test_parse_vram_with_unit_converts_small_byte_values() {
    use llama_herd::topology::{parse_vram_mb, parse_vram_with_unit};
    assert_eq!(parse_vram_with_unit("67108864", true), Some(64));
    assert_eq!(parse_vram_mb("24576 MiB"), Some(24576));
    assert_eq!(parse_vram_mb("16 GiB"), Some(16384));
    assert_eq!(parse_vram_mb("67108864 B"), Some(64));
}

#[test]
fn test_parse_wddm_output_handles_over_4gb_64bit_vram_and_skips_virtual_adapters() {
    use llama_herd::topology::parse_wddm_output;
    let output = "NVIDIA GeForce RTX 4090|25757220864\nMicrosoft Basic Display Adapter|0\n";
    let gpus = parse_wddm_output(output);
    assert_eq!(gpus.len(), 1);
    assert_eq!(gpus[0].name, "NVIDIA GeForce RTX 4090");
    assert_eq!(gpus[0].total_vram_mb, 24564);
}

#[test]
fn test_scan_gpu_topology_uncached_and_cached() {
    use llama_herd::topology::{scan_gpu_topology, scan_gpu_topology_uncached};
    let uncached = scan_gpu_topology_uncached();
    let cached = scan_gpu_topology();
    assert_eq!(uncached, cached);
}

#[test]
fn test_parse_list_devices_output_multi_gpu_and_noise() {
    let output = "\
ggml_cuda_init: found 2 CUDA devices:
  Device 0: NVIDIA GeForce RTX 3090, compute capability 8.6, VMM: yes
load_backend: loaded CUDA backend from C:\\llama\\ggml-cuda.dll
Available devices:
  CUDA0: NVIDIA GeForce RTX 3090 (24575 MiB, 22544 MiB free)
  CUDA1: NVIDIA GeForce RTX 3050 6GB (6144 MiB, 5900 MiB free)
  Vulkan0: AMD Radeon Graphics
";
    let devices = parse_list_devices_output(output);
    assert_eq!(
        devices.len(),
        3,
        "Expected 3 parsed devices from multi-GPU list-devices output"
    );

    assert_eq!(
        devices[0],
        ServerDevice {
            id: "CUDA0".to_owned(),
            name: "NVIDIA GeForce RTX 3090".to_owned(),
            total_vram_mb: Some(24575),
            free_vram_mb: Some(22544),
        },
        "First device should match CUDA0 RTX 3090"
    );
    assert_eq!(
        devices[1],
        ServerDevice {
            id: "CUDA1".to_owned(),
            name: "NVIDIA GeForce RTX 3050 6GB".to_owned(),
            total_vram_mb: Some(6144),
            free_vram_mb: Some(5900),
        },
        "Second device should match CUDA1 RTX 3050 6GB"
    );
    assert_eq!(
        devices[2],
        ServerDevice {
            id: "Vulkan0".to_owned(),
            name: "AMD Radeon Graphics".to_owned(),
            total_vram_mb: None,
            free_vram_mb: None,
        },
        "Third device should match Vulkan0 without VRAM"
    );

    assert_eq!(
        devices[0].display_label(),
        "CUDA0 — NVIDIA GeForce RTX 3090 (24575 MiB)",
        "display_label should format device with total VRAM"
    );
    assert_eq!(
        devices[2].display_label(),
        "Vulkan0 — AMD Radeon Graphics",
        "display_label should omit VRAM when total_vram_mb is None"
    );
}

#[test]
fn test_parse_list_devices_output_ignores_malformed_and_log_lines() {
    let output = "\n   \nAvailable devices:\nggml backend: loaded\nggml_cuda_init: initialized\nload_backend: loaded Vulkan backend\nbuild: 12775\n  Device 0: NVIDIA GeForce RTX 3090\n: missing id\nCUDA0:\n";
    let devices = parse_list_devices_output(output);
    assert!(
        devices.is_empty(),
        "Malformed, log, and header lines must produce an empty Vec, got: {devices:?}"
    );
}

#[test]
fn test_convert_gpu_topology_to_server_devices_driver_mapping() {
    let gpus = vec![
        GpuDevice {
            index: 0,
            name: "NVIDIA GeForce RTX 3090".to_owned(),
            total_vram_mb: 24576,
            free_vram_mb: 22000,
            driver_type: DriverType::Cuda,
        },
        GpuDevice {
            index: 1,
            name: "AMD Radeon RX 7900 XTX".to_owned(),
            total_vram_mb: 24576,
            free_vram_mb: 21000,
            driver_type: DriverType::Rocm,
        },
        GpuDevice {
            index: 0,
            name: "Intel UHD Graphics".to_owned(),
            total_vram_mb: 1024,
            free_vram_mb: 1024,
            driver_type: DriverType::Wddm,
        },
        GpuDevice {
            index: 2,
            name: "Generic Adapter".to_owned(),
            total_vram_mb: 4096,
            free_vram_mb: 3500,
            driver_type: DriverType::Unknown,
        },
    ];

    let converted = convert_gpu_topology_to_server_devices(&gpus);
    assert_eq!(
        converted,
        vec![
            ServerDevice {
                id: "CUDA0".to_owned(),
                name: "NVIDIA GeForce RTX 3090".to_owned(),
                total_vram_mb: Some(24576),
                free_vram_mb: Some(22000),
            },
            ServerDevice {
                id: "ROCm1".to_owned(),
                name: "AMD Radeon RX 7900 XTX".to_owned(),
                total_vram_mb: Some(24576),
                free_vram_mb: Some(21000),
            },
            ServerDevice {
                id: "Vulkan0".to_owned(),
                name: "Intel UHD Graphics".to_owned(),
                total_vram_mb: Some(1024),
                free_vram_mb: Some(1024),
            },
            ServerDevice {
                id: "Vulkan2".to_owned(),
                name: "Generic Adapter".to_owned(),
                total_vram_mb: Some(4096),
                free_vram_mb: Some(3500),
            },
        ],
        "DriverType mapping should produce CUDA/ROCm/Vulkan IDs and preserve metadata"
    );
}

#[test]
fn test_scan_server_devices_cache_invalidation_and_missing_exe_fallback() {
    invalidate_server_devices_cache();

    let missing_exe = Path::new("nonexistent-llama-server-xyz.exe");
    let scanned = scan_server_devices(missing_exe);
    let expected = convert_gpu_topology_to_server_devices(&scan_gpu_topology());

    let stable_scanned: Vec<(&str, &str, Option<u64>)> = scanned
        .iter()
        .map(|d| (d.id.as_str(), d.name.as_str(), d.total_vram_mb))
        .collect();
    let stable_expected: Vec<(&str, &str, Option<u64>)> = expected
        .iter()
        .map(|d| (d.id.as_str(), d.name.as_str(), d.total_vram_mb))
        .collect();
    assert_eq!(
        stable_scanned, stable_expected,
        "Missing server executable should fall back to GPU topology conversion on stable fields"
    );

    let cached_hit = scan_server_devices(missing_exe);
    assert_eq!(
        cached_hit, scanned,
        "Repeated scan_server_devices for same exe within TTL should return cached result"
    );

    let empty_uncached = scan_server_devices_uncached(Path::new(""));
    let stable_empty: Vec<(&str, &str, Option<u64>)> = empty_uncached
        .iter()
        .map(|d| (d.id.as_str(), d.name.as_str(), d.total_vram_mb))
        .collect();
    assert_eq!(
        stable_empty, stable_expected,
        "Empty server_exe path should fall back to GPU topology conversion without spawning"
    );

    invalidate_server_devices_cache();
}
