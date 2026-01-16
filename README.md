# wgpu/RADV Driver Crash Reproduction

This is a minimal reproduction case for a segmentation fault in the RADV Vulkan driver when compiling a specific WGSL compute shader.

## Environment

- **OS**: Fedora Linux 42 (kernel 6.16.9)
- **GPU**: AMD (using RADV driver)
- **wgpu**: 23.0
- **Rust**: stable

## Crash Details

**Backtrace**:
```
Thread 2 received signal SIGSEGV, Segmentation fault.
0x00007fffe1efd94e in radv_shader_spirv_to_nir () from /usr/lib64/libvulkan_radeon.so

#0  radv_shader_spirv_to_nir () from /usr/lib64/libvulkan_radeon.so
#1  radv_compile_cs () from /usr/lib64/libvulkan_radeon.so
#2  radv_compute_pipeline_compile () from /usr/lib64/libvulkan_radeon.so
#3  radv_compute_pipeline_create () from /usr/lib64/libvulkan_radeon.so
#4  radv_CreateComputePipelines () from /usr/lib64/libvulkan_radeon.so
```

The crash occurs during `create_compute_pipeline()` when the driver attempts to convert SPIR-V to NIR (the intermediate representation).

## Suspected Issue

The shader contains a function that returns a large array (`array<u32, 10>`) and performs these operations:

1. Populates array elements in a loop
2. Reads from array elements it just wrote to
3. Modifies those same elements again

Specifically in `simple_prg()`:
```wgsl
result[8u] = result[0] & 1u;  // Read result[0]
result[9u] = result[4] & 1u;  // Read result[4]

result[0] = result[0] & 0xFFFFFFFEu;  // Modify result[0] again
result[4] = result[4] & 0xFFFFFFFEu;  // Modify result[4] again
```

This pattern may trigger an optimization or code generation bug in the RADV driver's SPIR-V to NIR converter.

## How to Reproduce

```bash
cd /tmp/wgpu_crash_repro
cargo run
```

Expected: Segmentation fault during pipeline creation
Actual on other drivers: May work fine (driver-specific bug)

## Workaround

The crash can be avoided by:
1. Using smaller return types
2. Avoiding read-modify-write patterns on the same array element
3. Using local variables instead of array indexing for intermediate values
4. Testing with a different Vulkan driver (e.g., NVIDIA, Intel)

## System Information

Run `vulkaninfo` to get detailed Vulkan driver information.
