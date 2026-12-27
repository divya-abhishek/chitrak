//! Finds GPUs and draws the test pictures that `doctor` relies on.

use std::sync::{Arc, Mutex};

/// Side of the square test picture, in pixels.
pub const TEST_SIZE: u32 = 512;

/// The number that identifies Intel as the maker of a GPU.
const INTEL: u32 = 0x8086;

/// Rays per side of the ray query test grid.
const RAYS: u32 = 64;

/// Every adapter this machine offers, software drivers included.
pub fn adapters() -> Vec<wgpu::Adapter> {
    let backends = wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL;
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    pollster::block_on(wgpu::Instance::new(desc).enumerate_adapters(backends))
}

/// Why this program does not use a device path, or `None` if it does.
///
/// Intel's Vulkan driver 31.0.101.2115 crashed 10 of 12 runs on Windows, while
/// Direct3D 12 on the same chip never did. Many computers keep old drivers, so
/// the rule covers every version.
pub fn avoid_reason(vendor: u32, backend: wgpu::Backend) -> Option<&'static str> {
    (cfg!(windows) && vendor == INTEL && backend == wgpu::Backend::Vulkan)
        .then_some("Intel's Vulkan driver can crash, so Direct3D 12 is used for this GPU")
}

/// An open device that collects errors instead of crashing the program.
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    errors: Arc<Mutex<Vec<String>>>,
}

impl Gpu {
    fn open(adapter: &wgpu::Adapter, ray_query: bool) -> Result<Self, String> {
        let (features, experimental) = if ray_query {
            (
                wgpu::Features::EXPERIMENTAL_RAY_QUERY,
                chitrak_experimental::enabled(),
            )
        } else {
            (
                wgpu::Features::empty(),
                wgpu::ExperimentalFeatures::disabled(),
            )
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("doctor"),
            required_features: features,
            required_limits: adapter.limits(),
            experimental_features: experimental,
            ..Default::default()
        }))
        .map_err(|e| format!("cannot open the device: {e}"))?;
        let errors = Arc::new(Mutex::new(Vec::new()));
        let sink = errors.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            if let Ok(mut list) = sink.lock() {
                list.push(e.to_string());
            }
        }));
        Ok(Self {
            device,
            queue,
            errors,
        })
    }

    fn buffer(&self, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        })
    }

    /// Submits the work, waits for it and returns the contents of `from`.
    fn finish(
        &self,
        encoder: wgpu::CommandEncoder,
        from: &wgpu::Buffer,
    ) -> Result<Vec<u8>, String> {
        self.queue.submit([encoder.finish()]);
        let slice = from.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let waited = self.device.poll(wgpu::PollType::wait_indefinitely());
        if let Ok(list) = self.errors.lock()
            && let Some(first) = list.first()
        {
            return Err(first.clone());
        }
        waited.map_err(|e| format!("the GPU did not finish: {e}"))?;
        let view = slice
            .get_mapped_range()
            .map_err(|e| format!("cannot read the result: {e}"))?;
        Ok(view.to_vec())
    }
}

/// Draws the test picture and returns tightly packed RGBA rows.
pub fn draw_test_picture(adapter: &wgpu::Adapter) -> Result<Vec<u8>, String> {
    let gpu = Gpu::open(adapter, false)?;
    let d = &gpu.device;
    let shader = d.create_shader_module(wgpu::include_wgsl!("test_picture.wgsl"));
    let texture = |label, size, format, usage| {
        d.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    };
    use wgpu::{TextureFormat as F, TextureUsages as U};
    let colour = texture(
        "colour",
        TEST_SIZE,
        F::Rgba8Unorm,
        U::RENDER_ATTACHMENT | U::COPY_SRC,
    );
    let depth = texture("depth", TEST_SIZE, F::Depth32Float, U::RENDER_ATTACHMENT);
    let pattern = texture(
        "pattern",
        8,
        F::Rgba8Unorm,
        U::TEXTURE_BINDING | U::COPY_DST,
    );
    let texels: Vec<u8> = (0..64u32)
        .flat_map(|i| {
            [
                (i * 37 % 256) as u8,
                (i * 91 % 256) as u8,
                (i * 151 % 256) as u8,
                255,
            ]
        })
        .collect();
    gpu.queue.write_texture(
        pattern.as_image_copy(),
        &texels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(32),
            rows_per_image: None,
        },
        pattern.size(),
    );
    let sampler = d.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let pipeline = |vs, fs| {
        d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: F::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(F::Rgba8Unorm.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let back = pipeline("vs_back", "fs_back");
    let solid = pipeline("vs_solid", "fs_solid");
    let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &back.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &pattern.create_view(&Default::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    // 512 px x 4 bytes is a multiple of the required 256-byte row alignment.
    let row = TEST_SIZE * 4;
    let out = gpu.buffer(
        u64::from(row * TEST_SIZE),
        wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    );
    let mut enc = d.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &colour.create_view(&Default::default()),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations::default(),
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth.create_view(&Default::default()),
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&back);
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
        pass.set_pipeline(&solid);
        pass.draw(0..6, 0..1);
    }
    enc.copy_texture_to_buffer(
        colour.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &out,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            },
        },
        colour.size(),
    );
    gpu.finish(enc, &out)
}

/// Does the adapter say it has hardware ray query?
pub fn offers_ray_query(adapter: &wgpu::Adapter) -> bool {
    adapter
        .features()
        .contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
}

/// Fires a grid of rays at one slanted triangle and compares every hit with
/// the formula. An error describes the first thing that went wrong.
pub fn check_ray_query(adapter: &wgpu::Adapter) -> Result<(), String> {
    use wgpu::BufferUsages as B;
    let gpu = Gpu::open(adapter, true)?;
    let d = &gpu.device;
    // The triangle lies in the plane z = 2 + x / 2.
    let corners: [[f32; 3]; 3] = [[-0.8, -0.8, 1.6], [0.8, -0.8, 2.4], [0.0, 0.8, 2.0]];
    let vertices = gpu.buffer(36, B::BLAS_INPUT | B::COPY_DST);
    gpu.queue
        .write_buffer(&vertices, 0, bytemuck::cast_slice(&corners));
    let size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: 3,
        index_format: None,
        index_count: None,
        flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let flags = wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE;
    let update_mode = wgpu::AccelerationStructureUpdateMode::Build;
    let blas = d.create_blas(
        &wgpu::CreateBlasDescriptor {
            label: None,
            flags,
            update_mode,
        },
        wgpu::BlasGeometrySizeDescriptors::Triangles {
            descriptors: vec![size.clone()],
        },
    );
    let mut tlas = d.create_tlas(&wgpu::CreateTlasDescriptor {
        label: None,
        max_instances: 1,
        flags,
        update_mode,
    });
    let identity = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    if let Some(slot) = tlas.get_mut_single(0) {
        *slot = Some(wgpu::TlasInstance::new(&blas, identity, 0, 0xff));
    }
    let shader = d.create_shader_module(wgpu::include_wgsl!("ray_query.wgsl"));
    let pipeline = d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("ray query"),
        layout: None,
        module: &shader,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let bytes = u64::from(RAYS * RAYS * 8);
    let hits = gpu.buffer(bytes, B::STORAGE | B::COPY_SRC);
    let out = gpu.buffer(bytes, B::COPY_DST | B::MAP_READ);
    let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: tlas.as_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: hits.as_entire_binding(),
            },
        ],
    });
    let mut enc = d.create_command_encoder(&Default::default());
    enc.build_acceleration_structures(
        [&wgpu::BlasBuildEntry {
            blas: &blas,
            geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                size: &size,
                vertex_buffer: &vertices,
                first_vertex: 0,
                vertex_stride: 12,
                index_buffer: None,
                first_index: None,
                transform_buffer: None,
                transform_buffer_offset: None,
            }]),
        }],
        [&tlas],
    );
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups(RAYS / 8, RAYS / 8, 1);
    }
    enc.copy_buffer_to_buffer(&hits, 0, &out, 0, bytes);
    let data = gpu.finish(enc, &out)?;
    let answers: &[[f32; 2]] =
        bytemuck::try_cast_slice(&data).map_err(|e| format!("unexpected result layout: {e}"))?;
    compare_with_formula(answers)
}

fn compare_with_formula(answers: &[[f32; 2]]) -> Result<(), String> {
    for (i, [hit, t]) in answers.iter().enumerate() {
        let at = |v: u32| (v as f32 + 0.5) / RAYS as f32 * 2.0 - 1.0;
        let (x, y) = (at(i as u32 % RAYS), at(i as u32 / RAYS));
        // Distance inside the nearest edge: negative means outside.
        let inside = (y + 0.8).min(0.8 - 2.0 * x.abs() - y);
        if inside.abs() < 1e-3 {
            continue; // on the edge, either answer is right
        }
        if (*hit != 0.0) != (inside > 0.0) {
            return Err(format!(
                "ray at ({x:.3}, {y:.3}) reported hit = {}",
                *hit != 0.0
            ));
        }
        let want = 3.0 + x / 2.0;
        if inside > 0.0 && (t - want).abs() > 1e-4 {
            return Err(format!(
                "ray at ({x:.3}, {y:.3}): distance {t}, expected {want}"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn perfect() -> Vec<[f32; 2]> {
        (0..RAYS * RAYS)
            .map(|i| {
                let at = |v: u32| (v as f32 + 0.5) / RAYS as f32 * 2.0 - 1.0;
                let (x, y) = (at(i % RAYS), at(i / RAYS));
                let hit = y > -0.8 && y < 0.8 - 2.0 * x.abs();
                [
                    f32::from(u8::from(hit)),
                    if hit { 3.0 + x / 2.0 } else { 0.0 },
                ]
            })
            .collect()
    }

    #[test]
    fn avoids_only_intel_vulkan_on_windows() {
        use wgpu::Backend::{Dx12, Metal, Vulkan};
        const NVIDIA: u32 = 0x10DE;
        const AMD: u32 = 0x1002;
        assert_eq!(avoid_reason(INTEL, Vulkan).is_some(), cfg!(windows));
        for (vendor, backend) in [
            (INTEL, Dx12),
            (NVIDIA, Vulkan),
            (AMD, Vulkan),
            (0x106B, Metal),
        ] {
            assert_eq!(avoid_reason(vendor, backend), None);
        }
    }

    #[test]
    fn formula_accepts_right_and_rejects_wrong_hits() {
        assert_eq!(compare_with_formula(&perfect()), Ok(()));
        let centre = (RAYS / 2 * RAYS + RAYS / 2) as usize;
        let mut missing = perfect();
        missing[centre][0] = 0.0;
        assert!(compare_with_formula(&missing).is_err());
        let mut far = perfect();
        far[centre][1] += 0.01;
        assert!(compare_with_formula(&far).is_err());
    }
}
