//! Opens a GPU and builds the fixed set of shaders. No scene adds another one.
use std::sync::{Arc, Mutex, PoisonError};

use wgpu::{BindingResource as Res, TextureFormat as F, TextureUsages as U};

use crate::Tone;

/// The number that identifies Intel as the maker of a GPU.
const INTEL: u32 = 0x8086;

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

/// Which device draws.
#[derive(Debug, Clone, PartialEq)]
pub enum Choice {
    /// The fastest kind there is.
    Auto,
    /// The processor, with the same shaders.
    Cpu,
    /// The device whose name contains this.
    Named(String),
}

/// An open device with its shaders.
#[derive(Clone)]
pub struct Gpu {
    pub(crate) device: wgpu::Device,
    pub(crate) queue: wgpu::Queue,
    errors: Arc<Mutex<Vec<String>>>,
    pub(crate) pipes: Arc<Pipes>,
    name: String,
    software: bool,
}

pub(crate) struct Pipes {
    pub frame: wgpu::BindGroupLayout,
    pub cast: wgpu::BindGroupLayout,
    pub material: wgpu::BindGroupLayout,
    pub behind: wgpu::BindGroupLayout,
    pub first: wgpu::RenderPipeline,
    pub first_holes: wgpu::RenderPipeline,
    pub world: wgpu::RenderPipeline,
    pub glass_first: wgpu::RenderPipeline,
    pub glass: wgpu::RenderPipeline,
    pub open: wgpu::RenderPipeline,
    pub sky: wgpu::RenderPipeline,
    pub shadow: wgpu::RenderPipeline,
    pub shadow_holes: wgpu::RenderPipeline,
    pub add: wgpu::RenderPipeline,
    pub tone: wgpu::RenderPipeline,
    pub half: [wgpu::RenderPipeline; 3],
    pub to_cube: wgpu::RenderPipeline,
    pub blurred: wgpu::RenderPipeline,
    pub gathered: wgpu::RenderPipeline,
    pub reflected: wgpu::RenderPipeline,
}

pub(crate) const LIGHT: F = F::Rgba16Float;
pub(crate) const SUM: F = F::Rgba32Float;
pub(crate) const DEPTH: F = F::Depth32Float;
/// The formats that smaller copies are made of.
pub(crate) const HALVED: [F; 3] = [F::Rgba8UnormSrgb, F::Rgba8Unorm, LIGHT];

impl Gpu {
    pub fn open(choice: &Choice) -> Result<Gpu, String> {
        let mut all = adapters();
        all.retain(|a| avoid_reason(a.get_info().vendor, a.get_info().backend).is_none());
        all.sort_by_key(|a| {
            let info = a.get_info();
            let kind = match info.device_type {
                wgpu::DeviceType::DiscreteGpu => 0,
                wgpu::DeviceType::IntegratedGpu => 1,
                wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Other => 2,
                wgpu::DeviceType::Cpu => 3,
            };
            (kind, info.backend == wgpu::Backend::Dx12)
        });
        let is_cpu = |a: &wgpu::Adapter| a.get_info().device_type == wgpu::DeviceType::Cpu;
        let found = all.iter().find(|a| match choice {
            Choice::Auto => true,
            Choice::Cpu => is_cpu(a),
            Choice::Named(n) => a.get_info().name.to_lowercase().contains(&n.to_lowercase()),
        });
        let Some(adapter) = found else {
            let mut names: Vec<_> = all.iter().map(|a| a.get_info().name).collect();
            names.dedup();
            return Err(match choice {
                _ if names.is_empty() => {
                    "no graphics device was found, not even a software one".into()
                }
                Choice::Named(n) => format!("no device is called {n}, only: {}", names.join(", ")),
                _ => "this computer has no software graphics device".into(),
            });
        };
        let info = adapter.get_info();
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("world"),
            required_limits: adapter.limits(),
            ..Default::default()
        }))
        .map_err(|e| format!("{} cannot be opened: {e}", info.name))?;
        let errors = Arc::new(Mutex::new(Vec::new()));
        let sink = errors.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            let text = match &e {
                wgpu::Error::OutOfMemory { .. } => "out of memory".to_string(),
                _ => e.to_string(),
            };
            sink.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(text);
        }));
        let pipes = Arc::new(Pipes::new(&device));
        let gpu = Gpu {
            software: is_cpu(adapter),
            name: info.name,
            device,
            queue,
            errors,
            pipes,
        };
        gpu.ok()?;
        Ok(gpu)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether the processor does the work.
    pub fn is_software(&self) -> bool {
        self.software
    }

    /// The first thing that went wrong since the device was opened.
    pub(crate) fn ok(&self) -> Result<(), String> {
        let list = self.errors.lock().unwrap_or_else(PoisonError::into_inner);
        list.first().map_or(Ok(()), |e| Err(e.clone()))
    }

    /// Hands over what is ready, so that no single job keeps a slow device busy for long.
    /// Windows restarts devices that do not answer.
    pub(crate) fn send(&self, encoder: &mut wgpu::CommandEncoder) {
        let ready = std::mem::replace(encoder, self.encoder());
        self.queue.submit([ready.finish()]);
    }

    pub(crate) fn wait(&self) -> Result<(), String> {
        let waited = self.device.poll(wgpu::PollType::wait_indefinitely());
        self.ok()?;
        waited.map_err(|e| format!("the GPU did not finish: {e}"))?;
        Ok(())
    }

    pub(crate) fn buffer(&self, size: usize, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            // Empty buffers are not allowed.
            size: size.next_multiple_of(4).max(16) as u64,
            usage: usage | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub(crate) fn filled<T: bytemuck::NoUninit>(
        &self,
        data: &[T],
        usage: wgpu::BufferUsages,
    ) -> wgpu::Buffer {
        let bytes: &[u8] = bytemuck::cast_slice(data);
        let buffer = self.buffer(bytes.len(), usage);
        self.queue.write_buffer(&buffer, 0, bytes);
        buffer
    }

    pub(crate) fn texture(
        &self,
        [width, height]: [u32; 2],
        layers: u32,
        mips: u32,
        format: F,
        usage: U,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: layers,
            },
            mip_level_count: mips,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    }

    pub(crate) fn upload(&self, texture: &wgpu::Texture, bytes_per_pixel: u32, data: &[u8]) {
        let size = texture.size();
        self.queue.write_texture(
            texture.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.width * bytes_per_pixel),
                rows_per_image: None,
            },
            size,
        );
    }

    /// One layer and one mip of a texture.
    pub(crate) fn slice(&self, t: &wgpu::Texture, layer: u32, mip: u32) -> wgpu::TextureView {
        t.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: layer,
            array_layer_count: Some(1),
            base_mip_level: mip,
            mip_level_count: Some(1),
            ..Default::default()
        })
    }

    pub(crate) fn group(
        &self,
        layout: &wgpu::BindGroupLayout,
        entries: &[(u32, Res)],
    ) -> wgpu::BindGroup {
        let entries: Vec<_> = entries
            .iter()
            .map(|(binding, resource)| wgpu::BindGroupEntry {
                binding: *binding,
                resource: resource.clone(),
            })
            .collect();
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout,
            entries: &entries,
        })
    }

    pub(crate) fn encoder(&self) -> wgpu::CommandEncoder {
        self.device.create_command_encoder(&Default::default())
    }

    /// Covers the whole target with one of the pipelines that need no vertices.
    pub(crate) fn cover(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        pipeline: &wgpu::RenderPipeline,
        entries: &[(u32, Res)],
    ) {
        let group = self.group(&pipeline.get_bind_group_layout(0), entries);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// For skies and tables. Slanted views make some cards mix two sizes less exactly.
    pub(crate) fn smooth(&self) -> wgpu::Sampler {
        self.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        })
    }

    pub(crate) fn sampler(&self, edges: [wgpu::AddressMode; 2], pixels: bool) -> wgpu::Sampler {
        use wgpu::{FilterMode, MipmapFilterMode};
        self.device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: edges[0],
            address_mode_v: edges[1],
            mag_filter: if pixels {
                FilterMode::Nearest
            } else {
                FilterMode::Linear
            },
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            // Hard pixels and sharp slanted views cannot be combined.
            anisotropy_clamp: if pixels { 1 } else { 16 },
            ..Default::default()
        })
    }

    /// Fills the smaller copies of every layer, each from the one before.
    pub(crate) fn halve(&self, encoder: &mut wgpu::CommandEncoder, t: &wgpu::Texture) {
        let Some(i) = HALVED.iter().position(|f| *f == t.format()) else {
            return;
        };
        let smooth = self.smooth();
        for layer in 0..t.depth_or_array_layers() {
            for mip in 1..t.mip_level_count() {
                let from = self.slice(t, layer, mip - 1);
                self.cover(
                    encoder,
                    &self.slice(t, layer, mip),
                    &self.pipes.half[i],
                    &[(1, Res::Sampler(&smooth)), (2, Res::TextureView(&from))],
                );
            }
        }
    }

    /// The pixels of a texture, without gaps between the rows.
    pub(crate) fn read(&self, t: &wgpu::Texture, bytes_per_pixel: u32) -> Result<Vec<u8>, String> {
        let (w, h) = (t.width(), t.height());
        let row = w * bytes_per_pixel;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.buffer(padded as usize * h as usize, wgpu::BufferUsages::MAP_READ);
        let mut encoder = self.encoder();
        encoder.copy_texture_to_buffer(
            t.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            t.size(),
        );
        self.queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.wait()?;
        let view = slice
            .get_mapped_range()
            .map_err(|e| format!("cannot read the picture: {e}"))?;
        let rows = view.chunks(padded as usize).take(h as usize);
        Ok(rows.flat_map(|r| &r[..row as usize]).copied().collect())
    }

    /// Turns summed light into sRGB, premultiplied with the opacity. With glass, `open` is how
    /// much of the background is seen through it, and the colour of that background.
    pub(crate) fn finish(
        &self,
        light: &wgpu::Texture,
        open: Option<(&wgpu::Texture, [f32; 3])>,
        samples: u32,
        exposure: f64,
        tone: Tone,
    ) -> Result<Vec<u8>, String> {
        let which = match tone {
            Tone::Agx => 0.0,
            Tone::Neutral => 1.0,
            Tone::None => 2.0,
        };
        let [r, g, b] = open.map_or([0.0; 3], |o| o.1);
        let glass = f32::from(open.is_some());
        let numbers = [samples as f32, exposure as f32, which, 0.0, r, g, b, glass];
        let numbers = self.filled(&numbers, wgpu::BufferUsages::UNIFORM);
        let size = [light.width(), light.height()];
        let out = self.texture(
            size,
            1,
            1,
            F::Rgba8Unorm,
            U::RENDER_ATTACHMENT | U::COPY_SRC,
        );
        let mut encoder = self.encoder();
        self.cover(
            &mut encoder,
            &self.slice(&out, 0, 0),
            &self.pipes.tone,
            &[
                (0, numbers.as_entire_binding()),
                (1, Res::TextureView(&self.slice(light, 0, 0))),
                (
                    2,
                    Res::TextureView(&self.slice(open.map_or(light, |o| o.0), 0, 0)),
                ),
            ],
        );
        self.queue.submit([encoder.finish()]);
        self.read(&out, 4)
    }

    /// Tone mapping by itself: light that is premultiplied with its cover, to sRGB.
    pub fn tone(
        &self,
        size: [u32; 2],
        light: &[[f32; 4]],
        exposure: f64,
        tone: Tone,
    ) -> Result<Vec<u8>, String> {
        let t = self.texture(size, 1, 1, SUM, U::TEXTURE_BINDING | U::COPY_DST);
        self.upload(&t, 16, bytemuck::cast_slice(light));
        self.finish(&t, None, 1, exposure, tone)
    }
}

/// Bytes for each vertex in its two buffers: what moves, and what stays.
pub(crate) const MOVES: u64 = 40;
pub(crate) const STAYS: u64 = 32;

impl Pipes {
    fn new(d: &wgpu::Device) -> Pipes {
        use wgpu::{BindingType as B, ShaderStages as S};
        let layout = |entries: &[(u32, S, B)]| {
            let entries: Vec<_> = entries
                .iter()
                .map(|(binding, visibility, ty)| wgpu::BindGroupLayoutEntry {
                    binding: *binding,
                    visibility: *visibility,
                    ty: *ty,
                    count: None,
                })
                .collect();
            d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &entries,
            })
        };
        let buffer = |uniform: bool, moving: bool| B::Buffer {
            ty: if uniform {
                wgpu::BufferBindingType::Uniform
            } else {
                wgpu::BufferBindingType::Storage { read_only: true }
            },
            has_dynamic_offset: moving,
            min_binding_size: None,
        };
        let picture = |dimension, depth: bool| B::Texture {
            sample_type: if depth {
                wgpu::TextureSampleType::Depth
            } else {
                wgpu::TextureSampleType::Float { filterable: true }
            },
            view_dimension: dimension,
            multisampled: false,
        };
        use wgpu::TextureViewDimension as Dim;
        let smooth = B::Sampler(wgpu::SamplerBindingType::Filtering);
        let both = S::VERTEX_FRAGMENT;
        let frame = layout(&[
            (0, both, buffer(true, false)),
            (1, both, buffer(false, false)),
            (2, S::FRAGMENT, buffer(false, false)),
            (3, S::FRAGMENT, buffer(false, false)),
            (4, S::FRAGMENT, picture(Dim::D2Array, true)),
            (
                5,
                S::FRAGMENT,
                B::Sampler(wgpu::SamplerBindingType::Comparison),
            ),
            (6, S::FRAGMENT, picture(Dim::Cube, false)),
            (7, S::FRAGMENT, picture(Dim::Cube, false)),
            (8, S::FRAGMENT, picture(Dim::D2, false)),
            (9, S::FRAGMENT, smooth),
            (11, S::FRAGMENT, buffer(false, false)),
            (12, S::FRAGMENT, picture(Dim::D2Array, true)),
            (13, S::FRAGMENT, picture(Dim::Cube, false)),
        ]);
        let cast = layout(&[
            (1, both, buffer(false, false)),
            (10, both, buffer(true, true)),
        ]);
        let entries: Vec<_> = (0..24)
            .map(|i| {
                let ty = if i < 12 {
                    picture(Dim::D2, false)
                } else {
                    smooth
                };
                (i, S::FRAGMENT, ty)
            })
            .collect();
        let material = layout(&entries);
        let behind = layout(&[
            (0, S::FRAGMENT, picture(Dim::D2, false)),
            (1, S::FRAGMENT, picture(Dim::D2, false)),
            (2, S::FRAGMENT, picture(Dim::D2, true)),
            (3, S::FRAGMENT, picture(Dim::D2, true)),
            (4, S::FRAGMENT, picture(Dim::D2, true)),
        ]);

        let world = d.create_shader_module(wgpu::include_wgsl!("world.wgsl"));
        let tone = d.create_shader_module(wgpu::include_wgsl!("tone.wgsl"));
        let prepare = d.create_shader_module(wgpu::include_wgsl!("prepare.wgsl"));
        use wgpu::VertexFormat::{Float32x3, Float32x4};
        let attribute = |format, offset, shader_location| wgpu::VertexAttribute {
            format,
            offset,
            shader_location,
        };
        let moves = [
            attribute(Float32x3, 0, 0),
            attribute(Float32x3, 12, 1),
            attribute(Float32x4, 24, 2),
        ];
        let stays = [attribute(Float32x4, 0, 3), attribute(Float32x4, 16, 4)];
        let number = [attribute(wgpu::VertexFormat::Uint32, 0, 5)];
        let vertices = |array_stride, attributes, step_mode| {
            Some(wgpu::VertexBufferLayout {
                array_stride,
                step_mode,
                attributes,
            })
        };
        use wgpu::VertexStepMode::{Instance, Vertex};
        let still = [attribute(Float32x3, 0, 6)];
        let vertices = [
            vertices(MOVES, &moves, Vertex),
            vertices(STAYS, &stays, Vertex),
            vertices(4, &number, Instance),
            vertices(MOVES, &still, Vertex),
        ];
        let depth = wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            // Near is 1 and far is 0, which keeps far things exact.
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: Default::default(),
            bias: Default::default(),
        };
        let pipe = |module: &wgpu::ShaderModule,
                    layout: Option<&[Option<&wgpu::BindGroupLayout>]>,
                    vertex: &str,
                    fragment: Option<&str>,
                    solid: bool,
                    target: Option<F>,
                    with_depth: bool| {
            let layout = layout.map(|groups| {
                d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: None,
                    bind_group_layouts: groups,
                    immediate_size: 0,
                })
            });
            let targets = [target, target].map(|t| t.map(wgpu::ColorTargetState::from));
            // Glass also draws how much of the background it lets through.
            let targets = if fragment == Some("fs_glass") {
                &targets[..]
            } else {
                &targets[..usize::from(target.is_some())]
            };
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: fragment.or(Some(vertex)),
                layout: layout.as_ref(),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vertex),
                    compilation_options: Default::default(),
                    buffers: if solid { &vertices } else { &[] },
                },
                primitive: wgpu::PrimitiveState {
                    // Only the first pass over solid things leaves this to the GPU.
                    cull_mode: (vertex == "vs" && fragment.is_none()).then_some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: with_depth.then(|| {
                    let mut depth = depth.clone();
                    // The depth is known by then. Not writing it lets drivers skip hidden
                    // surfaces before they are lit, which the software one needs most.
                    depth.depth_write_enabled =
                        Some(!matches!(fragment, Some("fs" | "fs_glass" | "fs_sky")));
                    if fragment == Some("fs_glass") {
                        // Each layer is drawn alone, not what is nearer.
                        depth.depth_compare = Some(wgpu::CompareFunction::Equal);
                    }
                    depth
                }),
                multisample: Default::default(),
                fragment: fragment.map(|entry| wgpu::FragmentState {
                    module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let simple = |module, entry, target| {
            pipe(module, None, "vs", Some(entry), false, Some(target), false)
        };
        let drawn = [Some(&frame), Some(&material)];
        let casts = [Some(&cast), Some(&material)];
        let glass = [Some(&frame), Some(&material), Some(&behind)];
        // Drivers take long to translate shaders, so each has a thread of its own.
        fn done<T>(job: std::thread::ScopedJoinHandle<'_, T>) -> T {
            job.join().unwrap_or_else(|e| std::panic::resume_unwind(e))
        }
        std::thread::scope(|s| {
            let first_job = s.spawn(|| pipe(&world, Some(&drawn), "vs", None, true, None, true));
            let first_holes_job = s.spawn(|| {
                pipe(
                    &world,
                    Some(&drawn),
                    "vs",
                    Some("fs_first"),
                    true,
                    None,
                    true,
                )
            });
            let world_job = s.spawn(|| {
                pipe(
                    &world,
                    Some(&drawn),
                    "vs",
                    Some("fs"),
                    true,
                    Some(LIGHT),
                    true,
                )
            });
            let glass_first_job = s.spawn(|| {
                pipe(
                    &world,
                    Some(&glass),
                    "vs",
                    Some("fs_glass_first"),
                    true,
                    None,
                    true,
                )
            });
            let glass_job = s.spawn(|| {
                pipe(
                    &world,
                    Some(&glass),
                    "vs",
                    Some("fs_glass"),
                    true,
                    Some(LIGHT),
                    true,
                )
            });
            let open_job = s.spawn(|| {
                pipe(
                    &world,
                    None,
                    "vs_add",
                    Some("fs_open"),
                    false,
                    Some(LIGHT),
                    false,
                )
            });
            let sky_job = s.spawn(|| {
                pipe(
                    &world,
                    Some(&drawn[..1]),
                    "vs_sky",
                    Some("fs_sky"),
                    false,
                    Some(LIGHT),
                    true,
                )
            });
            let shadow_job =
                s.spawn(|| pipe(&world, Some(&casts), "vs_shadow", None, true, None, true));
            let shadow_holes_job = s.spawn(|| {
                pipe(
                    &world,
                    Some(&casts),
                    "vs_shadow",
                    Some("fs_shadow"),
                    true,
                    None,
                    true,
                )
            });
            let add_job = s.spawn(|| {
                pipe(
                    &world,
                    None,
                    "vs_add",
                    Some("fs_add"),
                    false,
                    Some(SUM),
                    false,
                )
            });
            let tone_job = s.spawn(|| simple(&tone, "fs", F::Rgba8Unorm));
            let half_job = s.spawn(|| HALVED.map(|f| simple(&prepare, "half_size", f)));
            let to_cube_job = s.spawn(|| simple(&prepare, "to_cube", LIGHT));
            let blurred_job = s.spawn(|| simple(&prepare, "blurred", LIGHT));
            let gathered_job = s.spawn(|| simple(&prepare, "gathered", LIGHT));
            let reflected_job = s.spawn(|| simple(&prepare, "reflected", LIGHT));
            Pipes {
                first: done(first_job),
                first_holes: done(first_holes_job),
                world: done(world_job),
                glass_first: done(glass_first_job),
                glass: done(glass_job),
                open: done(open_job),
                sky: done(sky_job),
                shadow: done(shadow_job),
                shadow_holes: done(shadow_holes_job),
                add: done(add_job),
                tone: done(tone_job),
                half: done(half_job),
                to_cube: done(to_cube_job),
                blurred: done(blurred_job),
                gathered: done(gathered_job),
                reflected: done(reflected_job),
                frame: frame.clone(),
                cast: cast.clone(),
                material: material.clone(),
                behind: behind.clone(),
            }
        })
    }
}
