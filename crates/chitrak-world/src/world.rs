//! Keeps a stage on the GPU and draws its frames.
use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use chitrak_draw::{Card, Solid};
use chitrak_model::{Cover, Edge, Material, Matrix, Part, Texture};
use chitrak_scene::{Error, Scene};
use wgpu::{BindingResource as Res, BufferUsages as B, TextureUsages as U};

use crate::gpu::{DEPTH, HALVED, LIGHT, SUM};
use crate::samples::{disc, pair};
use crate::sky::Ray;
use crate::space::{self, Bounds, V3, add, corners, cross, dot, grow, mul, sub};
use crate::stage::{Camera, Lamp, Light, Loaded, Shape, Shot, Thing};
use crate::{Gpu, Quality, Stage};

const PICTURES: usize = 12;
/// Memory for shadows: the size of one is chosen so that all fit.
const SHADOW_BYTES: u64 = 256 << 20;
/// Blurred copies of the sky, from a mirror to matt.
const SKY_LEVELS: u32 = 8;
/// Directions of the sky that one subframe looks at, as in the shader.
const SKY_RAYS: usize = 4;
/// The side of a shadow picture of the sky. The many directions blur its pixels.
const SKY_SIDE: u32 = 512;
/// Layers of glass behind each other that are drawn, Draft and Final.
const GLASS_LAYERS: [usize; 2] = [2, 4];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameData {
    clip: [[f32; 4]; 4],
    eye: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    back: [f32; 4],
    sky: [f32; 4],
    n: [f32; 4],
    sample: [f32; 4],
    ground: [f32; 4],
    rays: [f32; 4],
}

/// How a surface looks, as in the shader.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Surface {
    color: [f32; 4],
    glow: [f32; 4],
    surface: [f32; 4],
    coat: [f32; 4],
    sheen: [f32; 4],
    kind: [f32; 4],
    clear: [f32; 4],
    absorb: [f32; 4],
    places: [[[f32; 4]; 2]; PICTURES],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawData {
    model: [[f32; 4]; 4],
    still: [[f32; 4]; 4],
    normal: [[f32; 4]; 3],
    surface: Surface,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightData {
    at: [f32; 4],
    toward: [f32; 4],
    power: [f32; 4],
    shape: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RayData {
    clip: [[f32; 4]; 4],
    toward: [f32; 4],
    light: [f32; 4],
}

/// What moves of a vertex: place, normal, tangent.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Moves {
    at: [f32; 3],
    normal: [f32; 3],
    tangent: [f32; 4],
}

/// One part of a model, or a built-in shape, on the GPU.
struct Mesh {
    moves: wgpu::Buffer,
    stays: wgpu::Buffer,
    corners: wgpu::Buffer,
    count: u32,
    bounds: Bounds,
    material: usize,
}

struct Paint {
    surface: Surface,
    group: wgpu::BindGroup,
}

struct OnGpu {
    /// For each mesh its parts.
    meshes: Vec<Vec<Mesh>>,
    paints: Vec<Paint>,
}

/// A text or flat image as it looks in one frame.
struct Title {
    key: Vec<u64>,
    /// Nothing when there is nothing to see, as with a text of size 0.
    drawn: Option<(Mesh, Paint)>,
}

/// What drawing glass needs besides. Only worlds with glass have it.
struct Glass {
    /// The depth of each layer. The first is in front of everything, the last behind.
    depths: Vec<wgpu::TextureView>,
    /// For each layer, what lies behind it.
    groups: Vec<wgpu::BindGroup>,
    /// How much of the background is still seen, in this subframe.
    open: wgpu::TextureView,
    behind_light: wgpu::TextureView,
    behind_open: wgpu::TextureView,
    sums: [wgpu::Texture; 2],
}

/// A stage on a GPU, for pictures of one size.
pub struct World {
    gpu: Gpu,
    stage: Stage,
    size: [u32; 2],
    samples: u32,
    shapes: [Mesh; 3],
    plain: Paint,
    models: HashMap<String, OnGpu>,
    /// Texts and flat images, by object.
    titles: HashMap<usize, Title>,
    /// Vertices of parts that bones or morph shapes move, by object, node and part.
    moving: Buffers,
    /// The same at the middle of the frame, for the shadows of the sky.
    still: Buffers,
    draws: wgpu::Buffer,
    still_draws: wgpu::Buffer,
    /// 0, 1, 2 and so on, for the shader to know which thing it draws.
    numbers: wgpu::Buffer,
    frame: wgpu::Buffer,
    lights: wgpu::Buffer,
    shadow_clips: wgpu::Buffer,
    casts: wgpu::Buffer,
    shadows: Vec<wgpu::TextureView>,
    /// The directions of the sky that throw shadows, one picture each.
    rays: Vec<Ray>,
    ray_data: wgpu::Buffer,
    sky_shadows: Vec<wgpu::TextureView>,
    sky_casts: wgpu::Buffer,
    sky_cast_group: wgpu::BindGroup,
    /// What the shadows of the sky were drawn for: they stay while nothing moves.
    sky_drawn: Option<(Vec<u8>, u64)>,
    shadow_side: u32,
    frame_group: wgpu::BindGroup,
    cast_group: wgpu::BindGroup,
    light: wgpu::TextureView,
    depth: wgpu::TextureView,
    sums: [wgpu::Texture; 2],
    glass: Option<Glass>,
}

type Buffers = HashMap<(usize, usize, usize), wgpu::Buffer>;
type AllBounds = HashMap<(usize, usize, usize), Bounds>;

/// One call that draws triangles.
struct Call<'a> {
    mesh: &'a Mesh,
    moves: &'a wgpu::Buffer,
    /// The same at the middle of the frame.
    still: &'a wgpu::Buffer,
    paint: &'a Paint,
    holes: bool,
    glass: bool,
    /// Mirrored, or seen from both sides: the GPU cannot tell its back.
    odd: bool,
}

/// The view of a lamp for one shadow picture.
struct ShadowView {
    clip: [[f32; 4]; 4],
    /// Size of a pixel at distance 1, or anywhere for a sun.
    pixel: f64,
}

impl World {
    /// Loads the 3D part of a scene onto the GPU.
    pub fn new(
        scene: &Scene,
        gpu: &Gpu,
        load: &dyn Fn(&str) -> Result<Vec<u8>, String>,
        size: [u32; 2],
        quality: Quality,
    ) -> Result<World, Vec<Error>> {
        let general = |message: String| vec![Error::new(0, message, "Add a world to the scene")];
        let stage = Stage::load(scene, load)?.ok_or_else(|| general("there is no 3D".into()))?;
        World::from_stage(stage, gpu, size, quality).map_err(general)
    }

    pub fn from_stage(
        mut stage: Stage,
        gpu: &Gpu,
        size: [u32; 2],
        quality: Quality,
    ) -> Result<World, String> {
        let most = gpu.device.limits().max_texture_dimension_2d;
        if size[0].max(size[1]) > most {
            return Err(format!(
                "{} draws 3D pictures up to {most} pixels wide, not {}x{}",
                gpu.name(),
                size[0],
                size[1]
            ));
        }
        // The software driver copies pictures very slowly (about 45 MB in a second on machine A),
        // so that large ones would take most of the time of a draft.
        let most = match quality {
            Quality::Draft if gpu.is_software() => 1024,
            _ => u32::MAX,
        };
        let white = Pictures::new(gpu, vec![], most);
        let shapes = [
            crate::shapes::cube(),
            crate::shapes::sphere(),
            crate::shapes::floor(),
        ]
        .map(|p| mesh(gpu, &p));
        let plain = white.paint(gpu, &Material::plain());
        let mut models = HashMap::new();
        for (name, Loaded { model, images }) in &mut stage.models {
            let pictures = Pictures::new(gpu, std::mem::take(images), most);
            model.images.clear();
            let meshes = model.meshes.iter();
            let meshes = meshes.map(|m| m.parts.iter().map(|p| mesh(gpu, p)).collect());
            let on_gpu = OnGpu {
                meshes: meshes.collect(),
                paints: pictures.all(gpu, &model.materials),
            };
            models.insert(name.clone(), on_gpu);
            gpu.wait()?;
        }
        let sky = stage.sky.take();
        let floor = stage.shapes().contains(&Shape::Ground);
        let per_frame = match quality {
            Quality::Draft => 16,
            Quality::Final => 128,
        };
        let rays = sky.as_ref().map_or(vec![], |s| s.rays(per_frame, floor));
        let (shine, matt) = sky_cubes(gpu, sky);

        let every = stage.shapes();
        let calls: usize = every
            .iter()
            .map(|s| match s {
                Shape::Model(name) => {
                    let m = &models[*name];
                    let nodes = stage.models[*name].model.nodes.iter().filter(|n| n.shown);
                    nodes
                        .filter_map(|n| Some(m.meshes.get(n.mesh?)?.len()))
                        .sum()
                }
                _ => 1,
            })
            .sum();
        let layers = stage.shadows().max(1);
        let shadow_side = [4096u32, 2048, 1024, 512]
            .into_iter()
            .find(|s| u64::from(*s).pow(2) * 4 * layers as u64 <= SHADOW_BYTES)
            .unwrap_or(512);
        let shadow_side = if gpu.is_software() {
            shadow_side.min(1024)
        } else {
            shadow_side
        };

        let draws = gpu.buffer(calls * size_of::<DrawData>(), B::STORAGE);
        let numbers: Vec<u32> = (0..calls.max(1) as u32).collect();
        let numbers = gpu.filled(&numbers, B::VERTEX);
        let frame = gpu.buffer(size_of::<FrameData>(), B::UNIFORM);
        let lights = gpu.buffer(
            crate::stage::MAX_LIGHTS * size_of::<LightData>(),
            B::STORAGE,
        );
        let shadow_clips = gpu.buffer(layers * 64, B::STORAGE);
        let casts = gpu.buffer(layers * CAST, B::UNIFORM);
        let ray_data = gpu.buffer(rays.len().max(1) * size_of::<RayData>(), B::STORAGE);
        let still_draws = gpu.buffer(calls * size_of::<DrawData>(), B::STORAGE);
        let sky_casts = gpu.buffer(rays.len().max(1) * CAST, B::UNIFORM);
        let matt_sum = ray_cube(gpu, &rays);
        let sky_side = if rays.is_empty() { 1 } else { SKY_SIDE };
        let sky_shadow = gpu.texture(
            [sky_side; 2],
            per_frame,
            1,
            DEPTH,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
        );
        let shadow = gpu.texture(
            [shadow_side; 2],
            layers as u32,
            1,
            DEPTH,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
        );
        let compare = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::GreaterEqual),
            ..Default::default()
        });
        let [all_shadows, all_sky_shadows] = [&shadow, &sky_shadow].map(|t| {
            t.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        });
        let table = gpu.texture(
            [128; 2],
            1,
            1,
            LIGHT,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
        );
        let table = gpu.slice(&table, 0, 0);
        let mut encoder = gpu.encoder();
        gpu.cover(&mut encoder, &table, &gpu.pipes.reflected, &[]);
        gpu.queue.submit([encoder.finish()]);
        let smooth = gpu.smooth();
        let frame_group = gpu.group(
            &gpu.pipes.frame,
            &[
                (0, frame.as_entire_binding()),
                (1, draws.as_entire_binding()),
                (2, lights.as_entire_binding()),
                (3, shadow_clips.as_entire_binding()),
                (4, Res::TextureView(&all_shadows)),
                (5, Res::Sampler(&compare)),
                (6, Res::TextureView(&shine)),
                (7, Res::TextureView(&matt)),
                (8, Res::TextureView(&table)),
                (9, Res::Sampler(&smooth)),
                (11, ray_data.as_entire_binding()),
                (12, Res::TextureView(&all_sky_shadows)),
                (13, Res::TextureView(&matt_sum)),
            ],
        );
        let [cast_group, sky_cast_group] =
            [(&draws, &casts), (&still_draws, &sky_casts)].map(|(draws, casts)| {
                let one = Res::Buffer(wgpu::BufferBinding {
                    buffer: casts,
                    offset: 0,
                    size: std::num::NonZeroU64::new(80),
                });
                gpu.group(
                    &gpu.pipes.cast,
                    &[(1, draws.as_entire_binding()), (10, one)],
                )
            });
        let target = |format| {
            gpu.texture(
                size,
                1,
                1,
                format,
                U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC,
            )
        };
        let light = gpu.slice(&target(LIGHT), 0, 0);
        let depth = gpu.texture(size, 1, 1, DEPTH, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING);
        let depth = gpu.slice(&depth, 0, 0);
        let loaded = stage.models.values();
        let has_glass = loaded
            .flat_map(|m| &m.model.materials)
            .any(|m| m.clear > 0.0);
        let glasses = GLASS_LAYERS[usize::from(quality == Quality::Final)];
        let glass = has_glass.then(|| Glass::new(gpu, size, glasses, &depth));
        let world = World {
            shadows: (0..layers as u32)
                .map(|i| gpu.slice(&shadow, i, 0))
                .collect(),
            light,
            depth,
            glass,
            sums: [target(SUM), target(SUM)],
            gpu: gpu.clone(),
            samples: quality.samples(),
            moving: HashMap::new(),
            still: HashMap::new(),
            still_draws,
            stage,
            sky_shadows: (0..rays.len() as u32)
                .map(|i| gpu.slice(&sky_shadow, i, 0))
                .collect(),
            sky_casts,
            sky_cast_group,
            sky_drawn: None,
            rays,
            ray_data,
            size,
            shapes,
            plain,
            models,
            titles: HashMap::new(),
            draws,
            numbers,
            frame,
            lights,
            shadow_clips,
            casts,
            shadow_side,
            frame_group,
            cast_group,
        };
        world.gpu.wait()?;
        Ok(world)
    }

    /// The frame as sRGB, premultiplied with how much of each pixel is covered.
    pub fn draw(&mut self, frame: u32) -> Result<Vec<u8>, String> {
        let camera = self.stage.shot(frame, 0.0).camera;
        let sum = self.sum(frame)?;
        let open = self.glass.as_ref();
        let open = open.map(|g| (&g.sums[sum], self.stage.background));
        let (exposure, tone) = (camera.exposure, camera.tone);
        self.gpu
            .finish(&self.sums[sum], open, self.samples, exposure, tone)
    }

    /// The light of the frame before exposure and tone, and the cover, both premultiplied.
    pub fn linear(&mut self, frame: u32) -> Result<Vec<[f32; 4]>, String> {
        let sum = self.sum(frame)?;
        let bytes = self.gpu.read(&self.sums[sum], 16)?;
        let numbers = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b));
        let numbers: Vec<f32> = numbers.map(|v| v / self.samples as f32).collect();
        Ok(numbers.as_chunks::<4>().0.to_vec())
    }

    /// Adds up all subframes and tells which of the two sums has the result.
    fn sum(&mut self, frame: u32) -> Result<usize, String> {
        let mut encoder = self.gpu.encoder();
        clear(&mut encoder, &self.gpu.slice(&self.sums[0], 0, 0), None);
        if let Some(glass) = &self.glass {
            clear(&mut encoder, &self.gpu.slice(&glass.sums[0], 0, 0), None);
        }
        self.gpu.queue.submit([encoder.finish()]);
        self.write_titles(frame)?;
        let sky = self.sky_pictures(frame)?;
        for i in 0..self.samples {
            self.subframe(frame, i, sky)?;
            // One submission at a time keeps every one short and the memory small.
            if i % 4 == 3 {
                self.gpu.wait()?;
            }
        }
        self.gpu.ok()?;
        Ok(self.samples as usize % 2)
    }

    /// Makes every text and flat image that looks different from the frame before.
    fn write_titles(&mut self, frame: u32) -> Result<(), String> {
        let shot = self.stage.shot(frame, 0.0);
        for thing in &shot.things {
            let Some(key) = self.stage.card_key(thing) else {
                continue;
            };
            if self.titles.get(&thing.id).is_some_and(|t| t.key == key) {
                continue;
            }
            let drawn = if thing.shape == Shape::Solid {
                let body = self.stage.solid(thing);
                body.map(|body| letters(&self.gpu, body))
            } else {
                let most = if self.samples > 4 { 4096 } else { 2048 };
                let card = self.stage.card(thing, most);
                card.map(|card| title(&self.gpu, card))
            };
            self.titles.insert(thing.id, Title { key, drawn });
            self.sky_drawn = None;
            self.gpu.wait()?;
        }
        Ok(())
    }

    fn subframe(&mut self, frame: u32, i: u32, sky: bool) -> Result<(), String> {
        let gpu = &self.gpu;
        let shot = self.stage.shot(frame, pair(i, 0)[0] - 0.5);
        let middle = self.stage.shot(frame, 0.0);
        let moved = bend(gpu, &self.stage, &shot, &mut self.moving);
        let (mut calls, mut data) = (vec![], vec![]);
        let mut casting = vec![];
        for thing in &shot.things {
            let still = middle.things.iter().find(|t| t.id == thing.id);
            let still = still.unwrap_or(thing);
            let from = (&self.moving, &moved);
            self.calls(thing, still, from, &mut calls, &mut data, &mut casting);
        }
        gpu.queue
            .write_buffer(&self.draws, 0, bytemuck::cast_slice(&data));

        let see_through = pair(i, 1)[0] as f32;
        let (mut lights, mut views): (Vec<LightData>, Vec<ShadowView>) = (vec![], vec![]);
        for light in &shot.lights {
            let (mut data, mine) = lamp(light, i, self.samples, &casting, self.shadow_side);
            data.shape[1] = views.len() as f32;
            data.shape[2] = mine.len() as f32;
            data.shape[3] = mine.first().map_or(0.0, |v| v.pixel as f32);
            lights.push(data);
            views.extend(mine);
        }
        views.truncate(self.shadows.len());
        gpu.queue
            .write_buffer(&self.lights, 0, bytemuck::cast_slice(&lights));
        let clips: Vec<_> = views.iter().map(|v| v.clip).collect();
        gpu.queue
            .write_buffer(&self.shadow_clips, 0, bytemuck::cast_slice(&clips));
        let casts = casts(clips.iter().map(|c| (*c, see_through)));
        gpu.queue
            .write_buffer(&self.casts, 0, bytemuck::cast_slice(&casts));
        let data = self.view(&shot, i, lights.len(), sky, see_through);
        gpu.queue
            .write_buffer(&self.frame, 0, bytemuck::bytes_of(&data));

        let mut encoder = gpu.encoder();
        for (k, picture) in self.shadows.iter().take(views.len()).enumerate() {
            let mut pass = clear(&mut encoder, None, Some(picture));
            pass.set_bind_group(0, &self.cast_group, &[(k * CAST) as u32]);
            pass.set_vertex_buffer(2, self.numbers.slice(..));
            draw(
                &mut pass,
                &calls,
                &gpu.pipes.shadow,
                &gpu.pipes.shadow_holes,
            );
        }
        // The depth comes first, so that only what is seen gets lit.
        {
            let mut pass = clear(&mut encoder, None, Some(&self.depth));
            pass.set_bind_group(0, &self.frame_group, &[]);
            pass.set_vertex_buffer(2, self.numbers.slice(..));
            for (i, call) in calls.iter().enumerate().filter(|(_, c)| !c.glass) {
                let careful = call.holes || call.odd;
                pass.set_pipeline(if careful {
                    &gpu.pipes.first_holes
                } else {
                    &gpu.pipes.first
                });
                triangles(&mut pass, i, call);
            }
        }
        {
            let mut pass = clear(&mut encoder, &self.light, Some(&self.depth));
            pass.set_bind_group(0, &self.frame_group, &[]);
            pass.set_vertex_buffer(2, self.numbers.slice(..));
            pass.set_pipeline(&gpu.pipes.world);
            for (i, call) in calls.iter().enumerate().filter(|(_, c)| !c.glass) {
                triangles(&mut pass, i, call);
            }
            if shot.sky_seen {
                pass.set_pipeline(&gpu.pipes.sky);
                pass.draw(0..3, 0..1);
            }
        }
        if let Some(glass) = &self.glass {
            let numbers = &self.numbers;
            gpu.send(&mut encoder);
            glass.draw(
                gpu,
                &mut encoder,
                &calls,
                &self.light,
                &self.frame_group,
                numbers,
            );
        }
        let [from, to] = [i as usize % 2, (i as usize + 1) % 2];
        if let Some(Glass { sums, open, .. }) = &self.glass {
            gpu.cover(
                &mut encoder,
                &gpu.slice(&sums[to], 0, 0),
                &gpu.pipes.add,
                &[
                    (0, Res::TextureView(&gpu.slice(&sums[from], 0, 0))),
                    (1, Res::TextureView(open)),
                ],
            );
        }
        gpu.cover(
            &mut encoder,
            &gpu.slice(&self.sums[to], 0, 0),
            &gpu.pipes.add,
            &[
                (0, Res::TextureView(&gpu.slice(&self.sums[from], 0, 0))),
                (1, Res::TextureView(&self.light)),
            ],
        );
        gpu.queue.submit([encoder.finish()]);
        Ok(())
    }

    /// Draws what the sky cannot reach, from every direction, at the middle of the frame.
    /// Tells whether there is anything in its way.
    fn sky_pictures(&mut self, frame: u32) -> Result<bool, String> {
        if self.rays.is_empty() {
            return Ok(false);
        }
        let gpu = &self.gpu;
        let shot = self.stage.shot(frame, 0.0);
        let moved = bend(gpu, &self.stage, &shot, &mut self.still);
        let (mut calls, mut data, mut casting) = (vec![], vec![], vec![]);
        for thing in &shot.things {
            let from = (&self.still, &moved);
            self.calls(thing, thing, from, &mut calls, &mut data, &mut casting);
        }
        if casting.is_empty() {
            return Ok(false);
        }
        let data: &[u8] = bytemuck::cast_slice(&data);
        let turn = shot.sky_turn.to_bits();
        let drawn = |(d, t): &(Vec<u8>, u64)| d == data && *t == turn;
        if moved.is_empty() && self.sky_drawn.as_ref().is_some_and(drawn) {
            return Ok(true);
        }
        gpu.queue.write_buffer(&self.still_draws, 0, data);
        let ground = shot.things.iter().any(|t| t.shape == Shape::Ground);
        let (sin, cos) = shot.sky_turn.to_radians().sin_cos();
        let (mut rays, mut views) = (vec![], vec![]);
        for (k, r) in self.rays.iter().enumerate() {
            let [x, y, z] = r.toward;
            let toward = [cos * x + sin * z, y, cos * z - sin * x];
            // From below there is only the ground to see.
            let view = if ground && y <= 0.0 {
                None
            } else {
                sun_view(toward, &casting, SKY_SIDE, pair(k as u32, 5)).pop()
            };
            let (clip, pixel) = view.map_or(([[0.0; 4]; 4], 0.0), |v| (v.clip, v.pixel));
            if pixel > 0.0 {
                views.push((k, clip));
            }
            let [x, y, z] = toward.map(|v| v as f32);
            rays.push(RayData {
                clip,
                toward: [x, y, z, pixel as f32],
                light: [r.light[0], r.light[1], r.light[2], r.part].map(|v| v as f32),
            });
        }
        gpu.queue
            .write_buffer(&self.ray_data, 0, bytemuck::cast_slice(&rays));
        let casts = casts(
            views
                .iter()
                .map(|(k, clip)| (*clip, pair(*k as u32, 6)[0] as f32)),
        );
        gpu.queue
            .write_buffer(&self.sky_casts, 0, bytemuck::cast_slice(&casts));
        // A few at a time keep every submission short.
        for (n, some) in views.chunks(16).enumerate() {
            let mut encoder = gpu.encoder();
            for (i, (k, _)) in some.iter().enumerate() {
                let mut pass = clear(&mut encoder, None, Some(&self.sky_shadows[*k]));
                let at = ((n * 16 + i) * CAST) as u32;
                pass.set_bind_group(0, &self.sky_cast_group, &[at]);
                pass.set_vertex_buffer(2, self.numbers.slice(..));
                draw(
                    &mut pass,
                    &calls,
                    &gpu.pipes.shadow,
                    &gpu.pipes.shadow_holes,
                );
            }
            gpu.queue.submit([encoder.finish()]);
            gpu.wait()?;
        }
        self.sky_drawn = Some((data.to_vec(), turn));
        Ok(true)
    }

    /// The triangles of one thing, and the corners of what throws its shadows.
    fn calls<'a>(
        &'a self,
        thing: &Thing,
        still: &Thing,
        (moving, moved): (&'a Buffers, &AllBounds),
        calls: &mut Vec<Call<'a>>,
        data: &mut Vec<DrawData>,
        casting: &mut Vec<V3>,
    ) {
        let mut add = |matrix: &Matrix, still: &Matrix, bounds: Bounds, mut surface: Surface| {
            // A floor throws no shadow on what stands on it, and would waste the shadow picture.
            if thing.shape != Shape::Ground {
                casting.extend(corners(bounds).map(|c| matrix.point(c)));
            }
            let (normal, mirrored) = space::normals(matrix);
            let sign = if mirrored { -1.0 } else { 1.0 };
            surface.kind[2] = f32::from(mirrored);
            surface.kind[3] = data.len() as f32 % 64.0;
            let odd = mirrored || surface.kind[1] > 0.5;
            data.push(DrawData {
                model: matrix.0.map(|c| c.map(|v| v as f32)),
                still: still.0.map(|c| c.map(|v| v as f32)),
                normal: normal.map(|c| {
                    let c = space::unit(mul(c, sign), c).map(|v| v * space::long(c));
                    [c[0] as f32, c[1] as f32, c[2] as f32, 0.0]
                }),
                surface,
            });
            odd
        };
        if thing.shape == Shape::Card {
            let title = self.titles.get(&thing.id).and_then(|t| t.drawn.as_ref());
            let Some((mesh, paint)) = title else { return };
            let mut surface = paint.surface;
            surface.color = thing.color;
            let odd = add(&thing.matrix, &still.matrix, mesh.bounds, surface);
            calls.push(Call {
                mesh,
                moves: &mesh.moves,
                still: &mesh.moves,
                paint,
                holes: true,
                glass: false,
                odd,
            });
            return;
        }
        let Shape::Model(name) = thing.shape else {
            let title = self.titles.get(&thing.id).and_then(|t| t.drawn.as_ref());
            let mesh = match thing.shape {
                Shape::Solid => match title {
                    Some((mesh, _)) => mesh,
                    None => return,
                },
                Shape::Box => &self.shapes[0],
                Shape::Sphere => &self.shapes[1],
                _ => &self.shapes[2],
            };
            let mut surface = self.plain.surface;
            surface.color = thing.color;
            surface.surface[..2].copy_from_slice(&[thing.metal, thing.rough]);
            let holes = thing.color[3] < 1.0;
            surface.kind[0] = if holes { 2.0 } else { 0.0 };
            let odd = add(&thing.matrix, &still.matrix, mesh.bounds, surface);
            calls.push(Call {
                mesh,
                moves: &mesh.moves,
                still: &mesh.moves,
                paint: &self.plain,
                holes,
                glass: false,
                odd,
            });
            return;
        };
        let (on_gpu, Some(pose)) = (&self.models[name], &thing.pose) else {
            return;
        };
        let model = &self.stage.models[name].model;
        for (node, n) in model.nodes.iter().enumerate().filter(|(_, n)| n.shown) {
            let Some(mesh) = n.mesh else { continue };
            let own = thing.matrix.times(&pose.nodes[node]);
            let still_pose = still.pose.as_ref().unwrap_or(pose);
            let still_own = still.matrix.times(&still_pose.nodes[node]);
            for (k, mesh) in on_gpu.meshes[mesh].iter().enumerate() {
                let key = (thing.id, node, k);
                let bent = moved.get(&key).zip(moving.get(&key));
                let (moves, bounds) = match bent {
                    Some((bounds, buffer)) => (buffer, *bounds),
                    None => (&mesh.moves, mesh.bounds),
                };
                // Bones already place the vertices in the model.
                let boned = bent.is_some() && n.skin.is_some();
                let paint = &on_gpu.paints[mesh.material];
                let odd = add(
                    if boned { &thing.matrix } else { &own },
                    if boned { &still.matrix } else { &still_own },
                    bounds,
                    paint.surface,
                );
                let glass = paint.surface.clear[0] > 0.0;
                let holes = paint.surface.kind[0] > 0.0 || glass;
                calls.push(Call {
                    mesh,
                    moves,
                    still: self
                        .still
                        .get(&key)
                        .filter(|_| bent.is_some())
                        .unwrap_or(moves),
                    paint,
                    holes,
                    glass,
                    odd,
                });
            }
        }
    }

    fn view(&self, shot: &Shot, i: u32, lights: usize, rays: bool, see_through: f32) -> FrameData {
        let Camera {
            at,
            axes: [right, up, back],
            half,
            flat,
            ..
        } = shot.camera;
        let [w, h] = self.size.map(f64::from);
        let lens = disc(pair(i, 2)).map(|v| v * shot.camera.lens_radius);
        let eye = add(at, add(mul(right, lens[0]), mul(up, lens[1])));
        let pixel = pair(i, 3).map(|v| 2.0 * v - 1.0);
        let near = 0.01;
        // Seen from any point of the lens, what is in focus stays where it is.
        let row = |axis: V3, half: f64, lens: f64, pixel: f64| {
            let focus = shot.camera.focus;
            let depth = [-back[0], -back[1], -back[2], dot(back, eye)];
            let side = [axis[0], axis[1], axis[2], -dot(axis, eye)];
            let mut row: [f64; 4] =
                std::array::from_fn(|k| (side[k] + depth[k] * lens / focus) / half);
            if flat {
                row[3] += pixel;
            } else {
                row = std::array::from_fn(|k| row[k] + depth[k] * pixel);
            }
            row
        };
        let depth = [-back[0], -back[1], -back[2], dot(back, eye)];
        let last = if flat { [0.0, 0.0, 0.0, 1.0] } else { depth };
        let deep = if flat {
            // Far enough for everything, on both sides of the camera's place.
            let far = 1e4;
            let mut row = depth.map(|v| -v / far);
            row[3] += 1.0;
            row
        } else {
            [0.0, 0.0, 0.0, near]
        };
        let clip = [
            row(right, half[0], lens[0], pixel[0] / w),
            row(up, half[1], lens[1], pixel[1] / h),
            deep,
            last,
        ];
        let four = |v: V3, w: f64| [v[0] as f32, v[1] as f32, v[2] as f32, w as f32];
        let (sin, cos) = shot.sky_turn.to_radians().sin_cos();
        FrameData {
            clip: space::clip(clip),
            eye: four(eye, f64::from(u8::from(flat))),
            right: four(right, if flat { 0.0 } else { half[0] }),
            up: four(up, if flat { 0.0 } else { half[1] }),
            back: four(back, 0.0),
            sky: [
                sin as f32,
                cos as f32,
                shot.sky_power as f32,
                f32::from(shot.sky_seen),
            ],
            n: [
                lights as f32,
                SKY_LEVELS as f32,
                // More subframes smooth finer details, so pictures may be sharper.
                if self.samples > 4 { -1.5 } else { -0.5 },
                0.0,
            ],
            sample: [see_through, w as f32, h as f32, i as f32],
            ground: shot
                .things
                .iter()
                .find(|t| t.shape == Shape::Ground)
                .map_or([0.0; 4], |t| {
                    let [r, g, b, a] = t.color;
                    let matt = a * (1.0 - t.metal);
                    [r * matt, g * matt, b * matt, t.matrix.0[3][1] as f32]
                }),
            rays: [
                f32::from(rays),
                // Every subframe takes the next few directions, and starts again after the last.
                (i as usize * SKY_RAYS % self.rays.len().max(1)) as f32,
                f32::from(shot.things.iter().any(|t| t.shape == Shape::Ground)),
                0.0,
            ],
        }
    }
}

impl Glass {
    fn new(gpu: &Gpu, size: [u32; 2], layers: usize, solid: &wgpu::TextureView) -> Glass {
        let usage = U::RENDER_ATTACHMENT | U::TEXTURE_BINDING;
        let new = |format, more| gpu.slice(&gpu.texture(size, 1, 1, format, usage | more), 0, 0);
        let depths: Vec<_> = (0..layers + 2).map(|_| new(DEPTH, U::empty())).collect();
        let mut encoder = gpu.encoder();
        for (view, depth) in [(&depths[0], 1.0), (&depths[layers + 1], 0.0)] {
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(depth),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
        }
        gpu.queue.submit([encoder.finish()]);
        let behind_light = new(LIGHT, U::COPY_DST);
        let behind_open = new(LIGHT, U::COPY_DST);
        let groups = (1..=layers).map(|k| {
            gpu.group(
                &gpu.pipes.behind,
                &[
                    (0, Res::TextureView(&behind_light)),
                    (1, Res::TextureView(&behind_open)),
                    (2, Res::TextureView(solid)),
                    (3, Res::TextureView(&depths[k - 1])),
                    (4, Res::TextureView(&depths[k + 1])),
                ],
            )
        });
        Glass {
            groups: groups.collect(),
            open: new(LIGHT, U::COPY_SRC),
            behind_light,
            behind_open,
            sums: [0, 1].map(|_| gpu.texture(size, 1, 1, SUM, usage)),
            depths,
        }
    }

    /// Draws all glass over the solid things in `light`.
    fn draw(
        &self,
        gpu: &Gpu,
        encoder: &mut wgpu::CommandEncoder,
        calls: &[Call],
        light: &wgpu::TextureView,
        frame: &wgpu::BindGroup,
        numbers: &wgpu::Buffer,
    ) {
        gpu.cover(
            encoder,
            &self.open,
            &gpu.pipes.open,
            &[(1, Res::TextureView(light))],
        );
        let glass = || calls.iter().enumerate().filter(|(_, c)| c.glass);
        if glass().next().is_none() {
            return;
        }
        let all = |pass: &mut wgpu::RenderPass, group: &wgpu::BindGroup| {
            pass.set_bind_group(0, frame, &[]);
            pass.set_bind_group(2, group, &[]);
            pass.set_vertex_buffer(2, numbers.slice(..));
            for (i, call) in glass() {
                triangles(pass, i, call);
            }
        };
        // From front to back: which glass is the first, the second and so on.
        for (k, group) in self.groups.iter().enumerate() {
            let mut pass = clear(encoder, None, Some(&self.depths[k + 1]));
            pass.set_pipeline(&gpu.pipes.glass_first);
            all(&mut pass, group);
        }
        gpu.send(encoder);
        // From back to front, each over what is behind it.
        for (k, group) in self.groups.iter().enumerate().rev() {
            for (from, to) in [(light, &self.behind_light), (&self.open, &self.behind_open)] {
                let (from, to) = (from.texture(), to.texture());
                encoder.copy_texture_to_texture(
                    from.as_image_copy(),
                    to.as_image_copy(),
                    from.size(),
                );
            }
            let over = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[over(light), over(&self.open)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depths[k + 1],
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&gpu.pipes.glass);
            all(&mut pass, group);
            drop(pass);
            gpu.send(encoder);
        }
    }
}

/// The vertices that bones and morph shapes move, into buffers of their own.
fn bend(gpu: &Gpu, stage: &Stage, shot: &Shot, buffers: &mut Buffers) -> AllBounds {
    let mut moved = AllBounds::new();
    for thing in &shot.things {
        let (Shape::Model(name), Some(pose)) = (thing.shape, &thing.pose) else {
            continue;
        };
        let model = &stage.models[name].model;
        for (node, n) in model.nodes.iter().enumerate().filter(|(_, n)| n.shown) {
            let Some(mesh) = n.mesh else { continue };
            let bones = model.bones(pose, node);
            for (k, part) in model.meshes[mesh].parts.iter().enumerate() {
                if !moves(part, &bones) {
                    continue;
                }
                let (vertices, bounds) = shaped(part, &bones, &pose.weights[node]);
                let key = (thing.id, node, k);
                let buffer = buffers
                    .entry(key)
                    .or_insert_with(|| gpu.buffer(vertices.len() * size_of::<Moves>(), B::VERTEX));
                gpu.queue
                    .write_buffer(buffer, 0, bytemuck::cast_slice(&vertices));
                moved.insert(key, bounds);
            }
        }
    }
    moved
}

/// Views and their subframe numbers, as the shader reads them.
fn casts(views: impl Iterator<Item = ([[f32; 4]; 4], f32)>) -> Vec<f32> {
    let mut all = vec![];
    for (clip, sample) in views {
        all.extend_from_slice(clip.as_flattened());
        all.push(sample);
        all.resize(all.len().next_multiple_of(CAST / 4), 0.0);
    }
    all
}

/// Each view of a lamp starts at a multiple of this many bytes.
const CAST: usize = 256;

/// A pass onto empty pictures. With both, the depth stays as an earlier pass left it.
fn clear<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    color: impl Into<Option<&'e wgpu::TextureView>>,
    depth: Option<&wgpu::TextureView>,
) -> wgpu::RenderPass<'e> {
    let color = color.into().map(|view| wgpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: wgpu::Operations {
            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            store: wgpu::StoreOp::Store,
        },
    });
    let colors = [color];
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: if colors[0].is_some() { &colors } else { &[] },
        depth_stencil_attachment: depth.map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations {
                load: if colors[0].is_some() {
                    wgpu::LoadOp::Load
                } else {
                    wgpu::LoadOp::Clear(0.0)
                },
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

fn draw(
    pass: &mut wgpu::RenderPass,
    calls: &[Call],
    solid: &wgpu::RenderPipeline,
    holes: &wgpu::RenderPipeline,
) {
    for (i, call) in calls.iter().enumerate() {
        pass.set_pipeline(if call.holes { holes } else { solid });
        triangles(pass, i, call);
    }
}

fn triangles(pass: &mut wgpu::RenderPass, i: usize, call: &Call) {
    pass.set_bind_group(1, &call.paint.group, &[]);
    pass.set_vertex_buffer(0, call.moves.slice(..));
    pass.set_vertex_buffer(1, call.mesh.stays.slice(..));
    pass.set_vertex_buffer(3, call.still.slice(..));
    pass.set_index_buffer(call.mesh.corners.slice(..), wgpu::IndexFormat::Uint32);
    pass.draw_indexed(0..call.mesh.count, 0, i as u32..i as u32 + 1);
}

/// One point on the lamp, and the views that its shadows need.
fn lamp(
    light: &Light,
    i: u32,
    samples: u32,
    casting: &[V3],
    side: u32,
) -> (LightData, Vec<ShadowView>) {
    let id = light.id as u32 * 2 + 8;
    let (p, extra) = (pair(i, id), pair(i, id + 1));
    let [right, up, _] = space::facing(light.forward);
    // The distance between neighbouring samples.
    let step = 1.0 / f64::from(samples).sqrt();
    let four = |v: V3, w: f64| [v[0] as f32, v[1] as f32, v[2] as f32, w as f32];
    let done = |at: V3, kind: f64, cone: f64, soft: f64, width: f64| LightData {
        at: four(at, kind),
        toward: four(light.forward, cone),
        power: four(light.power, soft),
        shape: [(width * step) as f32, 0.0, 0.0, 0.0],
    };
    let (at, kind, cone, soft, width) = match light.lamp {
        Lamp::Sun(wide) => {
            let [x, y] = disc(p).map(|v| v * (wide / 2.0).tan());
            let towards = add(light.at, add(mul(right, x), mul(up, y)));
            let towards = space::unit(towards, light.at);
            let views = sun_view(towards, casting, side, extra);
            return (done(towards, 0.0, 0.0, 0.0, wide), views);
        }
        Lamp::Area([w, h]) => {
            let at = add(mul(right, (p[0] - 0.5) * w), mul(up, (p[1] - 0.5) * h));
            (add(light.at, at), 3.0, 0.0, 0.0, w.max(h))
        }
        Lamp::Point | Lamp::Spot(..) => {
            // Evenly in a ball that looks as bright all over as a disc from any side.
            let z = 1.0 - 2.0 * p[0];
            let (s, c) = (p[1] * std::f64::consts::TAU).sin_cos();
            let ring = (1.0 - z * z).sqrt();
            let far = light.radius * 1.118 * extra[0].cbrt();
            let at = add(light.at, mul([ring * c, ring * s, z], far));
            match light.lamp {
                Lamp::Spot(cone, soft) => (at, 2.0, cone, soft, light.radius * 2.0),
                _ => (at, 1.0, 0.0, 0.0, light.radius * 2.0),
            }
        }
    };
    (
        done(at, kind, cone, soft, width),
        lamp_views(at, casting, side, extra),
    )
}

/// Everything that throws a shadow, seen from the sun.
fn sun_view(towards: V3, casting: &[V3], side: u32, jitter: [f64; 2]) -> Vec<ShadowView> {
    let [right, up, back] = space::facing(mul(towards, -1.0));
    let mut seen = None;
    for p in casting {
        grow(&mut seen, [dot(*p, right), dot(*p, up), dot(*p, back)]);
    }
    let Some([low, high]) = seen else {
        return vec![];
    };
    let wide = (high[0] - low[0]).max(high[1] - low[1]).max(1e-4);
    // The edge of the picture has room to move by one of its pixels.
    let half = wide / 2.0 * (1.0 + 6.0 / f64::from(side));
    let pixel = 2.0 * half / f64::from(side);
    let row = |axis: V3, k: usize| {
        let middle = (low[k] + high[k]) / 2.0 + (jitter[k] - 0.5) * pixel;
        [
            axis[0] / half,
            axis[1] / half,
            axis[2] / half,
            -middle / half,
        ]
    };
    let deep = (high[2] - low[2]).max(1e-4) * 1.02;
    let from = low[2] - deep * 0.01;
    let clip = [
        row(right, 0),
        row(up, 1),
        [back[0] / deep, back[1] / deep, back[2] / deep, -from / deep],
        [0.0, 0.0, 0.0, 1.0],
    ];
    vec![ShadowView {
        clip: space::clip(clip),
        pixel,
    }]
}

/// One view towards everything that throws a shadow, or six when it is all around.
fn lamp_views(at: V3, casting: &[V3], side: u32, jitter: [f64; 2]) -> Vec<ShadowView> {
    let mut all = None;
    casting.iter().for_each(|p| grow(&mut all, *p));
    let Some(all) = all else { return vec![] };
    let axes = space::facing(sub(space::middle(all), at));
    let mut seen: Option<Bounds> = None;
    let mut near = f64::MAX;
    for p in casting {
        let p = sub(*p, at);
        let deep = -dot(p, axes[2]);
        near = near.min(deep);
        if deep > 1e-6 {
            grow(
                &mut seen,
                [dot(p, axes[0]) / deep, dot(p, axes[1]) / deep, 0.0],
            );
        }
    }
    let view = |[right, up, back]: [V3; 3], [low, high]: Bounds, near: f64| {
        let wide = (high[0] - low[0]).max(high[1] - low[1]).max(1e-6);
        let half = wide / 2.0 * (1.0 + 6.0 / f64::from(side));
        let pixel = 2.0 * half / f64::from(side);
        let depth = [-back[0], -back[1], -back[2], dot(back, at)];
        let row = |axis: V3, k: usize| {
            let middle = (low[k] + high[k]) / 2.0 + (jitter[k] - 0.5) * pixel;
            let s = [axis[0], axis[1], axis[2], -dot(axis, at)];
            std::array::from_fn(|i| (s[i] - middle * depth[i]) / half)
        };
        ShadowView {
            clip: space::clip([row(right, 0), row(up, 1), [0.0, 0.0, 0.0, near], depth]),
            pixel,
        }
    };
    if let Some(b) = seen
        && near > 1e-3
        && b[0][0].min(b[0][1]) > -2.0
        && b[1][0].max(b[1][1]) < 2.0
    {
        return vec![view(axes, b, near * 0.5)];
    }
    let sides = [
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.0, 0.0, -1.0],
    ];
    let square = [[-1.0, -1.0, 0.0], [1.0, 1.0, 0.0]];
    sides.map(|s| view(space::facing(s), square, 0.002)).into()
}

fn moves(part: &Part, bones: &[Matrix]) -> bool {
    !part.morphs.is_empty() || (!bones.is_empty() && !part.joints.is_empty())
}

fn vertices(part: &Part) -> Vec<Moves> {
    let vertex = |i: usize| Moves {
        at: part.positions[i],
        normal: part.normals.get(i).copied().unwrap_or([0.0, 1.0, 0.0]),
        tangent: part
            .tangents
            .get(i)
            .copied()
            .unwrap_or([0.0, 0.0, 0.0, 1.0]),
    };
    (0..part.positions.len()).map(vertex).collect()
}

fn around(vertices: &[Moves]) -> Bounds {
    let mut bounds = None;
    vertices
        .iter()
        .for_each(|v| grow(&mut bounds, v.at.map(f64::from)));
    bounds.unwrap_or_default()
}

/// The vertices of a part after its morph shapes and bones.
fn shaped(part: &Part, bones: &[Matrix], weights: &[f32]) -> (Vec<Moves>, Bounds) {
    let mut all = vertices(part);
    for (morph, w) in part.morphs.iter().zip(weights).filter(|(_, w)| **w != 0.0) {
        let mix = |to: &mut [f32], by: &[f32; 3]| {
            to.iter_mut().zip(by).for_each(|(t, b)| *t += b * w);
        };
        for (v, by) in all.iter_mut().zip(&morph.positions) {
            mix(&mut v.at, by);
        }
        for (v, by) in all.iter_mut().zip(&morph.normals) {
            mix(&mut v.normal, by);
        }
        for (v, by) in all.iter_mut().zip(&morph.tangents) {
            mix(&mut v.tangent[..3], by);
        }
    }
    if !bones.is_empty() {
        let bones: Vec<[[f32; 4]; 4]> = bones
            .iter()
            .map(|b| b.0.map(|c| c.map(|v| v as f32)))
            .collect();
        for ((v, joints), weights) in all.iter_mut().zip(&part.joints).zip(&part.weights) {
            let mut m = [[0f32; 3]; 4];
            for (j, w) in joints.iter().zip(weights).filter(|(_, w)| **w != 0.0) {
                for (to, from) in m.iter_mut().zip(&bones[usize::from(*j)]) {
                    (0..3).for_each(|k| to[k] += from[k] * w);
                }
            }
            let turn = |[x, y, z]: [f32; 3]| -> [f32; 3] {
                std::array::from_fn(|k| m[0][k] * x + m[1][k] * y + m[2][k] * z)
            };
            let at = turn(v.at);
            v.at = std::array::from_fn(|k| at[k] + m[3][k]);
            let c = [0, 1, 2].map(|i| m[i].map(f64::from));
            let n = v.normal.map(f64::from);
            // Normals turn with the surfaces, also where bones stretch them.
            let n = add(
                add(mul(cross(c[1], c[2]), n[0]), mul(cross(c[2], c[0]), n[1])),
                mul(cross(c[0], c[1]), n[2]),
            );
            v.normal = space::unit(n, [0.0, 1.0, 0.0]).map(|v| v as f32);
            let t = turn([v.tangent[0], v.tangent[1], v.tangent[2]]);
            v.tangent[..3].copy_from_slice(&t);
        }
    }
    let bounds = around(&all);
    (all, bounds)
}

fn mesh(gpu: &Gpu, part: &Part) -> Mesh {
    let moves = vertices(part);
    let stays: Vec<[f32; 8]> = (0..part.positions.len())
        .map(|i| {
            let [a, b] = [0, 1].map(|s| part.places[s].get(i).copied().unwrap_or_default());
            let c = part.colors.get(i).copied().unwrap_or([1.0; 4]);
            [a[0], a[1], b[0], b[1], c[0], c[1], c[2], c[3]]
        })
        .collect();
    Mesh {
        bounds: around(&moves),
        moves: gpu.filled(&moves, B::VERTEX),
        stays: gpu.filled(&stays, B::VERTEX),
        corners: gpu.filled(&part.corners, B::INDEX),
        count: part.corners.len() as u32,
        material: part.material,
    }
}

/// Solid letters on the GPU.
fn letters(gpu: &Gpu, body: Solid) -> (Mesh, Paint) {
    let part = Part {
        positions: body.positions,
        normals: body.normals,
        corners: body.corners,
        ..Part::default()
    };
    let paint = Pictures::new(gpu, vec![], u32::MAX).paint(gpu, &Material::plain());
    (mesh(gpu, &part), paint)
}

/// A card on the GPU: two triangles with its picture.
fn title(gpu: &Gpu, card: Card) -> (Mesh, Paint) {
    let [x0, y0, x1, y1] = card.edges.map(|v| v as f32);
    let part = Part {
        positions: vec![[x0, y0, 0.0], [x1, y0, 0.0], [x1, y1, 0.0], [x0, y1, 0.0]],
        normals: vec![[0.0, 0.0, 1.0]; 4],
        places: [vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]], vec![]],
        corners: vec![0, 1, 2, 0, 2, 3],
        ..Part::default()
    };
    let material = Material {
        color_picture: Some(Texture {
            image: 0,
            set: 0,
            edges: [Edge::Clamp; 2],
            pixels: false,
            offset: [0.0; 2],
            turn: 0.0,
            scale: [1.0; 2],
        }),
        cover: Cover::Blend,
        both_sides: true,
        unlit: true,
        ..Material::plain()
    };
    let mut paint =
        Pictures::new(gpu, vec![(card.size, card.pixels)], u32::MAX).paint(gpu, &material);
    // The light in the picture is already multiplied with its opacity.
    paint.surface.glow[3] = 2.0;
    (mesh(gpu, &part), paint)
}

/// The pictures of a model on the GPU, each as colours, as numbers, or both.
struct Pictures {
    /// The longest side a picture may keep on the software device.
    most: u32,
    images: Vec<([u32; 2], Vec<u8>)>,
    white: wgpu::TextureView,
}

impl Pictures {
    fn new(gpu: &Gpu, images: Vec<([u32; 2], Vec<u8>)>, most: u32) -> Pictures {
        let white = gpu.texture([1, 1], 1, 1, HALVED[1], U::TEXTURE_BINDING | U::COPY_DST);
        gpu.upload(&white, 4, &[255; 4]);
        Pictures {
            images,
            most,
            white: gpu.slice(&white, 0, 0),
        }
    }

    fn paint(&self, gpu: &Gpu, material: &Material) -> Paint {
        self.all(gpu, std::slice::from_ref(material)).remove(0)
    }

    fn all(&self, gpu: &Gpu, materials: &[Material]) -> Vec<Paint> {
        let mut views: HashMap<(usize, bool), wgpu::TextureView> = HashMap::new();
        let mut samplers: HashMap<(u8, u8, bool), wgpu::Sampler> = HashMap::new();
        materials
            .iter()
            .map(|m| {
                let slots = slots(m);
                for (t, colors) in slots
                    .iter()
                    .filter_map(|(t, c)| t.as_ref().map(|t| (t, *c)))
                {
                    let new = || self.load(gpu, t.image, colors);
                    views.entry((t.image, colors)).or_insert_with(new);
                }
                let key = |t: &Option<Texture>| {
                    let edge = |e| match e {
                        Edge::Repeat => 0,
                        Edge::Mirror => 1,
                        Edge::Clamp => 2,
                    };
                    // The white picture that stands for a missing one is the same everywhere.
                    t.map_or((0, 0, true), |t| {
                        (edge(t.edges[0]), edge(t.edges[1]), t.pixels)
                    })
                };
                for (t, _) in &slots {
                    let (u, v, pixels) = key(t);
                    let mode = |e| match e {
                        0 => wgpu::AddressMode::Repeat,
                        1 => wgpu::AddressMode::MirrorRepeat,
                        _ => wgpu::AddressMode::ClampToEdge,
                    };
                    let new = || gpu.sampler([mode(u), mode(v)], pixels);
                    samplers.entry((u, v, pixels)).or_insert_with(new);
                }
                let mut entries = vec![];
                for (i, (t, colors)) in slots.iter().enumerate() {
                    let view = t.and_then(|t| views.get(&(t.image, *colors)));
                    let view = view.unwrap_or(&self.white);
                    entries.push((i as u32, Res::TextureView(view)));
                    entries.push((PICTURES as u32 + i as u32, Res::Sampler(&samplers[&key(t)])));
                }
                Paint {
                    surface: surface(m, &slots),
                    group: gpu.group(&gpu.pipes.material, &entries),
                }
            })
            .collect()
    }

    fn load(&self, gpu: &Gpu, image: usize, colors: bool) -> wgpu::TextureView {
        let Some((size, pixels)) = self.images.get(image) else {
            return self.white.clone();
        };
        let usage = U::TEXTURE_BINDING | U::COPY_DST | U::RENDER_ATTACHMENT;
        let format = HALVED[usize::from(!colors)];
        if gpu.is_software() {
            return crate::halves::texture(gpu, *size, pixels, self.most, format, usage);
        }
        let mips = size[0].max(size[1]).ilog2() + 1;
        let t = gpu.texture(*size, 1, mips, format, usage);
        gpu.upload(&t, 4, pixels);
        let mut encoder = gpu.encoder();
        gpu.halve(&mut encoder, &t);
        gpu.queue.submit([encoder.finish()]);
        t.create_view(&Default::default())
    }
}

/// The pictures of a material in the order of the shader, and whether they hold colours.
fn slots(m: &Material) -> [(Option<Texture>, bool); PICTURES] {
    [
        (m.color_picture, true),
        (m.metal_rough_picture, false),
        (m.normal_picture, false),
        (m.glow_picture, true),
        (m.shade_picture, false),
        (m.coat_picture, false),
        (m.coat_rough_picture, false),
        (m.coat_normal_picture, false),
        (m.sheen_picture, true),
        (m.sheen_rough_picture, false),
        (m.clear_picture, false),
        (m.thick_picture, false),
    ]
}

fn surface(m: &Material, slots: &[(Option<Texture>, bool); PICTURES]) -> Surface {
    let (kind, cut) = match m.cover {
        Cover::Opaque => (0.0, 0.0),
        Cover::Mask(cut) => (1.0, cut),
        Cover::Blend => (2.0, 0.0),
    };
    let three = |c: [f32; 3], w| [c[0], c[1], c[2], w];
    Surface {
        color: m.color,
        glow: three(m.glow, f32::from(m.unlit)),
        surface: [m.metal, m.rough, m.normal_scale, m.shade_strength],
        coat: [m.coat, m.coat_rough, m.coat_normal_scale, cut],
        sheen: three(m.sheen, m.sheen_rough),
        kind: [kind, f32::from(m.both_sides), 0.0, 0.0],
        clear: [
            m.clear,
            m.thick,
            ((m.bend - 1.0) / (m.bend + 1.0)).powi(2),
            m.bend,
        ],
        absorb: three(m.absorb, 0.0),
        places: slots.map(|(t, _)| match t {
            None => [[1.0, 0.0, 0.0, 1.0], [0.0; 4]],
            Some(t) => {
                let (s, c) = t.turn.sin_cos();
                let [x, y] = t.scale;
                [
                    [c * x, s * y, -s * x, c * y],
                    [t.offset[0], t.offset[1], t.set as f32, 1.0],
                ]
            }
        }),
    }
}

/// What all directions of the sky weigh for every normal.
fn ray_cube(gpu: &Gpu, rays: &[Ray]) -> wgpu::TextureView {
    let four = |r: &Ray| {
        let ([x, y, z], [a, b, c]) = (r.toward, r.light);
        [x, y, z, 0.0, a, b, c, r.part].map(|v| v as f32)
    };
    let data: Vec<[f32; 8]> = if rays.is_empty() {
        vec![[0.0; 8]]
    } else {
        rays.iter().map(four).collect()
    };
    let subframe = SKY_RAYS as f32 / data.len() as f32;
    let data = gpu.filled(&data, B::STORAGE);
    let usage = U::RENDER_ATTACHMENT | U::TEXTURE_BINDING;
    let t = gpu.texture([32; 2], 6, 1, LIGHT, usage);
    let mut encoder = gpu.encoder();
    for face in 0..6 {
        let job = gpu.filled(&[face as f32, subframe, 0.0, 0.0], B::UNIFORM);
        gpu.cover(
            &mut encoder,
            &gpu.slice(&t, face, 0),
            &gpu.pipes.gathered,
            &[(0, job.as_entire_binding()), (4, data.as_entire_binding())],
        );
    }
    gpu.queue.submit([encoder.finish()]);
    t.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::Cube),
        ..Default::default()
    })
}

/// The sky for shine, blurred more in every smaller copy, and the sky for matt surfaces.
fn sky_cubes(gpu: &Gpu, sky: Option<crate::sky::Sky>) -> (wgpu::TextureView, wgpu::TextureView) {
    let cube = |side: u32, mips: u32| {
        gpu.texture(
            [side; 2],
            6,
            mips,
            LIGHT,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
        )
    };
    let view = |t: &wgpu::Texture| {
        t.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::Cube),
            ..Default::default()
        })
    };
    let Some(sky) = sky else {
        // New textures are black.
        return (view(&cube(1, 1)), view(&cube(1, 1)));
    };
    let flat = gpu.texture(sky.size, 1, 1, SUM, U::TEXTURE_BINDING | U::COPY_DST);
    gpu.upload(&flat, 16, bytemuck::cast_slice(&sky.pixels));
    let flat = gpu.slice(&flat, 0, 0);
    // Below 512, the copies for rough surfaces would have too few pixels.
    let side = sky.size[1].next_power_of_two().clamp(512, 1024);
    let sharp = cube(side, side.ilog2() + 1);
    let smooth = gpu.smooth();
    let mut encoder = gpu.encoder();
    for face in 0..6 {
        let job = gpu.filled(&[face as f32, 0.0, side as f32, 0.0], B::UNIFORM);
        gpu.cover(
            &mut encoder,
            &gpu.slice(&sharp, face, 0),
            &gpu.pipes.to_cube,
            &[(0, job.as_entire_binding()), (2, Res::TextureView(&flat))],
        );
    }
    gpu.halve(&mut encoder, &sharp);
    gpu.queue.submit([encoder.finish()]);
    let from = view(&sharp);
    let (shine, matt) = (cube(side, SKY_LEVELS), cube(32, 1));
    for (t, is_matt) in [(&shine, 0.0), (&matt, 1.0)] {
        for mip in 0..t.mip_level_count() {
            let mut encoder = gpu.encoder();
            for face in 0..6 {
                let rough = mip as f32 / (SKY_LEVELS - 1) as f32;
                let job = gpu.filled(&[face as f32, rough, side as f32, is_matt], B::UNIFORM);
                gpu.cover(
                    &mut encoder,
                    &gpu.slice(t, face, mip),
                    &gpu.pipes.blurred,
                    &[
                        (0, job.as_entire_binding()),
                        (1, Res::Sampler(&smooth)),
                        (3, Res::TextureView(&from)),
                    ],
                );
            }
            // One submission for each copy keeps them short on slow devices.
            gpu.queue.submit([encoder.finish()]);
        }
    }
    (view(&shine), view(&matt))
}
