// Minimal repro case for wgpu/RADV driver crash
// Crashes during shader compilation with SIGSEGV in radv_shader_spirv_to_nir

use std::borrow::Cow;

mod workaround;

const CRASHING_SHADER: &str = r#"
struct Params {
    num_nodes: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> seeds: array<u32>;
@group(0) @binding(2) var<storage, read> control_bits: array<u32>;
@group(0) @binding(3) var<storage, read> cw_seed: array<u32>;
@group(0) @binding(4) var<storage, read> cw_ctrl: array<u32>;
@group(0) @binding(5) var<storage, read_write> next_seeds: array<u32>;
@group(0) @binding(6) var<storage, read_write> next_control_bits: array<u32>;

// This function causes the driver crash
fn simple_prg(seed: array<u32, 4>, idx: u32) -> array<u32, 10> {
    var result: array<u32, 10>;

    let left_tweak = idx * 2u;
    for (var i = 0u; i < 4u; i = i + 1u) {
        result[i] = seed[i] ^ left_tweak;
    }

    let right_tweak = idx * 2u + 1u;
    for (var i = 0u; i < 4u; i = i + 1u) {
        result[4u + i] = seed[i] ^ right_tweak;
    }

    result[8u] = result[0] & 1u;
    result[9u] = result[4] & 1u;

    result[0] = result[0] & 0xFFFFFFFEu;
    result[4] = result[4] & 0xFFFFFFFEu;

    return result;
}

@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let node_idx = global_id.x;

    if node_idx >= params.num_nodes {
        return;
    }

    var seed: array<u32, 4>;
    for (var i = 0u; i < 4u; i = i + 1u) {
        seed[i] = seeds[node_idx * 4u + i];
    }
    let t = control_bits[node_idx];

    let expanded = simple_prg(seed, node_idx);

    var s_l: array<u32, 4>;
    var s_r: array<u32, 4>;
    for (var i = 0u; i < 4u; i = i + 1u) {
        s_l[i] = expanded[i];
        s_r[i] = expanded[4u + i];
    }
    var t_l = expanded[8u];
    var t_r = expanded[9u];

    if t != 0u {
        for (var i = 0u; i < 4u; i = i + 1u) {
            s_l[i] = s_l[i] ^ cw_seed[i];
            s_r[i] = s_r[i] ^ cw_seed[i];
        }
        t_l = t_l ^ cw_ctrl[0];
        t_r = t_r ^ cw_ctrl[1];
    }

    let left_idx = node_idx * 2u;
    for (var i = 0u; i < 4u; i = i + 1u) {
        next_seeds[left_idx * 4u + i] = s_l[i];
    }
    next_control_bits[left_idx] = t_l;

    let right_idx = node_idx * 2u + 1u;
    for (var i = 0u; i < 4u; i = i + 1u) {
        next_seeds[right_idx * 4u + i] = s_r[i];
    }
    next_control_bits[right_idx] = t_r;
}
"#;

fn main() {
    println!("Creating wgpu instance...");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        ..Default::default()
    });

    println!("Requesting adapter...");
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .expect("Failed to get adapter");

    let info = adapter.get_info();
    println!("Adapter: {:?}", info.name);
    println!("Backend: {:?}", info.backend);
    println!("Driver: {} {}", info.driver, info.driver_info);

    println!("Requesting device...");
    let (device, _queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("Test Device"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            memory_hints: Default::default(),
        },
        None,
    ))
    .expect("Failed to create device");

    println!("Compiling shader...");
    let shader_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("Crashing Shader"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(CRASHING_SHADER)),
    });

    println!("Creating bind group layout...");
    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Bind Group Layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: true },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 6,
                visibility: wgpu::ShaderStages::COMPUTE,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Storage { read_only: false },
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
        ],
    });

    println!("Creating pipeline layout...");
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("Pipeline Layout"),
        bind_group_layouts: &[&bind_group_layout],
        push_constant_ranges: &[],
    });

    println!("Creating compute pipeline...");
    println!("*** THIS WILL CRASH THE DRIVER ***");
    let _pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("Crashing Pipeline"),
        layout: Some(&pipeline_layout),
        module: &shader_module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });

    println!("SUCCESS: Pipeline created (unexpected!)");
}

#[test]
fn test_workaround_works() {
    workaround::test_workaround();
}
