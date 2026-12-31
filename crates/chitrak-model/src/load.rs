use std::collections::BTreeSet;

use gltf::animation::{Interpolation, Property};
use gltf::json::Value;
use gltf::json::validation::Checked;
use gltf::material::AlphaMode;
use gltf::mesh::Mode;
use gltf::scene::Transform;
use gltf::texture::{MagFilter, WrappingMode};
use gltf::{Document, Glb, Primitive, Semantic};

use crate::data::{Check, Data, broken, file, reserve};
use crate::matrix::unit;
use crate::*;

/// Extensions that are read completely.
const KNOWN: [&str; 9] = [
    "KHR_materials_clearcoat",
    "KHR_materials_emissive_strength",
    "KHR_materials_ior",
    "KHR_materials_sheen",
    "KHR_materials_transmission",
    "KHR_materials_unlit",
    "KHR_materials_volume",
    "KHR_mesh_quantization",
    "KHR_texture_transform",
];

pub fn load(
    data: &[u8],
    read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
    room: &mut u64,
) -> Check<Model> {
    let (text, inside) = if data.starts_with(b"glTF") {
        let glb = Glb::from_slice(data).or_else(broken)?;
        (glb.json, glb.bin.map(|b| b.into_owned()))
    } else {
        (data.into(), None)
    };
    let mut root = gltf::json::Root::from_slice(&text).map_err(|e| {
        (
            format!("is not a glTF model this program can read: {e}"),
            "Use a .glb or .gltf file with version 2 of glTF".to_string(),
        )
    })?;
    // The library knows fewer extensions than this program, so they are checked here.
    if let Some(name) = root
        .extensions_required
        .iter()
        .find(|n| !KNOWN.contains(&n.as_str()))
    {
        return Err((
            format!("needs the glTF extension {name}, which this program cannot read"),
            match name.as_str() {
                "KHR_draco_mesh_compression" => {
                    "Export the model again without Draco compression".into()
                }
                "EXT_meshopt_compression" => {
                    "Export the model again without meshopt compression".into()
                }
                "KHR_texture_basisu" | "EXT_texture_webp" | "EXT_texture_avif" => {
                    "Export the model again with PNG or JPEG pictures".into()
                }
                _ => format!("Export the model again without {name}"),
            },
        ));
    }
    root.extensions_required.clear();
    let used: BTreeSet<String> = root.extensions_used.iter().cloned().collect();
    let mut missing: BTreeSet<String> = used
        .into_iter()
        .filter(|n| !KNOWN.contains(&n.as_str()))
        .collect();
    // The library does not check these itself, and would stop the whole program.
    for a in &mut root.animations {
        let all = a.channels.len();
        a.channels
            .retain(|c| matches!(c.target.path, Checked::Valid(_)));
        if a.channels.len() < all {
            missing.insert("animation of an unknown property".into());
        }
    }
    let mut channels = root.animations.iter().flat_map(|a| &a.channels);
    if channels.any(|c| c.target.node.value() >= root.nodes.len()) {
        return broken("an animation moves a part that does not exist");
    }
    if root
        .textures
        .iter()
        .any(|t| t.source.value() >= root.images.len())
    {
        return broken("it uses a picture that does not exist");
    }
    for p in root.meshes.iter_mut().flat_map(|m| &mut m.primitives) {
        let all = p.attributes.len();
        p.attributes
            .retain(|name, _| matches!(name, Checked::Valid(_)));
        if p.attributes.len() < all {
            missing.insert("vertex data with an unknown name".into());
        }
    }
    for i in &mut root.images {
        if i.buffer_view.is_none() && i.uri.is_none() {
            return broken("it uses a picture that does not exist");
        }
        // The picture itself says what it is, so the name of its type does not matter.
        let png = || gltf::json::image::MimeType("image/png".into());
        i.mime_type.get_or_insert_with(png);
    }
    let mut parts = root.meshes.iter().flat_map(|m| &m.primitives);
    if parts.any(|p| {
        let mut used = p.attributes.values().chain(&p.indices);
        used.any(|a| a.value() >= root.accessors.len())
    }) {
        return broken("it uses data that does not exist");
    }
    let document = Document::from_json(root).or_else(broken)?;

    let (nodes, order) = nodes(&document)?;
    let mut loader = Loader {
        data: Data::new(&document, inside, read, room)?,
        room,
        missing: &mut missing,
        plain: document.materials().count(),
        triangles: 0,
    };
    let mut meshes = vec![];
    for mesh in document.meshes() {
        let mut parts = vec![];
        for primitive in mesh.primitives() {
            parts.extend(loader.part(&primitive)?);
        }
        meshes.push(Mesh { parts });
    }
    let mut skins = vec![];
    for skin in document.skins() {
        let joints: Vec<usize> = skin.joints().map(|j| j.index()).collect();
        let inverse = match skin.inverse_bind_matrices() {
            Some(a) => loader.data.read(&a, loader.room, |m: [f64; 16]| {
                Matrix(std::array::from_fn(|c| {
                    std::array::from_fn(|r| m[c * 4 + r])
                }))
            })?,
            None => vec![Matrix::ONE; joints.len()],
        };
        if inverse.len() < joints.len()
            || inverse
                .iter()
                .flat_map(|m| m.0)
                .flatten()
                .any(|n| !n.is_finite())
        {
            return broken("its bones are incomplete");
        }
        skins.push(Skin { joints, inverse });
    }
    for n in &nodes {
        let Some(mesh) = n.mesh else { continue };
        let bones = n.skin.map(|s| skins[s].joints.len());
        for part in &meshes[mesh].parts {
            if let Some(bones) = bones
                && part
                    .joints
                    .iter()
                    .flatten()
                    .any(|j| usize::from(*j) >= bones)
            {
                return broken("a vertex follows a bone that does not exist");
            }
        }
    }
    let mut clips = vec![];
    for a in document.animations() {
        clips.push(loader.clip(&a, &nodes, &meshes)?);
    }
    let mut images = vec![];
    for image in document.images() {
        let bytes = match image.source() {
            gltf::image::Source::View { view, .. } => {
                reserve(view.length(), 1, loader.room)?;
                loader.data.view(&view)?.to_vec()
            }
            gltf::image::Source::Uri { uri, .. } => {
                let bytes = file(uri, read)?;
                reserve(bytes.len(), 1, loader.room)?;
                bytes
            }
        };
        images.push(bytes);
    }
    let mut materials: Vec<Material> = document
        .materials()
        .map(|m| material(&document, &m))
        .collect::<Check<_>>()?;
    materials.push(Material::plain());
    let model = Model {
        nodes,
        order,
        meshes,
        skins,
        materials,
        images,
        clips,
        missing: missing.into_iter().collect(),
    };
    match model.triangles() {
        0 => Err((
            "has nothing to show: there are no triangles in its scene".into(),
            "Check that the export included the objects you want".into(),
        )),
        // The same mesh can be shown many times.
        n => few(n).map(|()| model),
    }
}

fn few(triangles: u64) -> Check<()> {
    if triangles > MAX_TRIANGLES {
        return Err((
            format!("has {triangles} triangles, more than 10 million"),
            "Reduce the detail of the model in the program that made it".into(),
        ));
    }
    Ok(())
}

fn nodes(document: &Document) -> Check<(Vec<Node>, Vec<usize>)> {
    let channels = document.animations().flat_map(|a| a.channels());
    let moved: BTreeSet<usize> = channels.map(|c| c.target().node().index()).collect();
    let mut nodes: Vec<Node> = document
        .nodes()
        .map(|n| {
            let animated = moved.contains(&n.index());
            let rest = match n.transform() {
                Transform::Matrix { matrix } if !animated => Rest::Matrix(Matrix::from_f32(matrix)),
                other => {
                    let (at, turn, scale) = other.decomposed();
                    Rest::Parts {
                        at: at.map(f64::from),
                        turn: unit(turn.map(f64::from)),
                        scale: scale.map(f64::from),
                    }
                }
            };
            let mesh = n.mesh();
            let own = n.weights().or(mesh.as_ref().and_then(|m| m.weights()));
            let shapes = mesh
                .as_ref()
                .and_then(|m| m.primitives().map(|p| p.morph_targets().count()).max())
                .unwrap_or(0);
            let mut weights = own.unwrap_or(&[]).to_vec();
            weights.resize(shapes, 0.0);
            Node {
                name: n.name().unwrap_or("").into(),
                parent: None,
                shown: false,
                rest,
                mesh: mesh.map(|m| m.index()),
                skin: n.skin().map(|s| s.index()),
                weights,
            }
        })
        .collect();
    for n in document.nodes() {
        for child in n.children() {
            if nodes[child.index()].parent.replace(n.index()).is_some() {
                return broken("one of its parts belongs to two others");
            }
        }
    }
    let scene = document
        .default_scene()
        .or_else(|| document.scenes().next());
    let mut shown = vec![scene.is_none(); nodes.len()];
    for n in scene.iter().flat_map(|s| s.nodes()) {
        shown[n.index()] = true;
    }
    // Parents first. Parts that are never reached are inside themselves.
    let children: Vec<Vec<usize>> = document
        .nodes()
        .map(|n| n.children().map(|c| c.index()).collect())
        .collect();
    let mut level: Vec<usize> = (0..nodes.len())
        .filter(|i| nodes[*i].parent.is_none())
        .collect();
    let (mut order, mut depth) = (vec![], 0);
    while !level.is_empty() {
        depth += 1;
        if depth > MAX_DEPTH {
            return Err((
                format!("has more than {MAX_DEPTH} levels of parts inside parts"),
                "Join some of the parts in the program that made it".into(),
            ));
        }
        let mut next = vec![];
        for i in level {
            nodes[i].shown = shown[i] || nodes[i].parent.is_some_and(|p| nodes[p].shown);
            order.push(i);
            next.extend(&children[i]);
        }
        level = next;
    }
    if order.len() < nodes.len() {
        return broken("one of its parts is inside itself");
    }
    Ok((nodes, order))
}

struct Loader<'a> {
    data: Data,
    room: &'a mut u64,
    missing: &'a mut BTreeSet<String>,
    /// The number of the material for parts without one.
    plain: usize,
    triangles: u64,
}

impl Loader<'_> {
    fn part(&mut self, p: &Primitive) -> Check<Option<Part>> {
        let Some(places) = p.get(&Semantic::Positions) else {
            return Ok(None);
        };
        if matches!(
            p.mode(),
            Mode::Points | Mode::Lines | Mode::LineLoop | Mode::LineStrip
        ) {
            self.missing.insert("points and lines".into());
            return Ok(None);
        }
        let count = p.indices().map_or(places.count(), |i| i.count()) as u64;
        self.triangles += if p.mode() == Mode::Triangles {
            count / 3
        } else {
            count.saturating_sub(2)
        };
        few(self.triangles)?;
        let positions = self.data.floats::<3>(&places, self.room)?;
        let corners: Vec<u32> = match p.indices() {
            Some(i) => self.data.read(&i, self.room, |[n]: [f64; 1]| n as u32)?,
            None => {
                reserve(positions.len(), 4, self.room)?;
                (0..positions.len() as u32).collect()
            }
        };
        if corners.iter().any(|c| *c as usize >= positions.len()) {
            return broken("a triangle has a corner that does not exist");
        }
        let corners = match p.mode() {
            Mode::TriangleStrip | Mode::TriangleFan => {
                reserve(corners.len().saturating_mul(3), 4, self.room)?;
                let fan = p.mode() == Mode::TriangleFan;
                (2..corners.len())
                    .flat_map(|i| match (fan, i % 2) {
                        (true, _) => [corners[0], corners[i - 1], corners[i]],
                        (false, 0) => [corners[i - 2], corners[i - 1], corners[i]],
                        (false, _) => [corners[i - 1], corners[i - 2], corners[i]],
                    })
                    .collect()
            }
            _ => {
                let mut corners = corners;
                corners.truncate(corners.len() / 3 * 3);
                corners
            }
        };
        let mut part = Part {
            material: p.material().index().unwrap_or(self.plain),
            normals: self.extra::<3>(p, Semantic::Normals)?,
            tangents: self.extra::<4>(p, Semantic::Tangents)?,
            places: [
                self.extra::<2>(p, Semantic::TexCoords(0))?,
                self.extra::<2>(p, Semantic::TexCoords(1))?,
            ],
            weights: self.extra::<4>(p, Semantic::Weights(0))?,
            corners,
            ..Default::default()
        };
        if let Some(a) = p.get(&Semantic::Colors(0)) {
            part.colors = if a.dimensions().multiplicity() == 3 {
                let rgb = self.data.floats::<3>(&a, self.room)?;
                reserve(rgb.len(), 16, self.room)?;
                rgb.into_iter().map(|[r, g, b]| [r, g, b, 1.0]).collect()
            } else {
                self.data.floats::<4>(&a, self.room)?
            };
        }
        if let Some(a) = p.get(&Semantic::Joints(0)) {
            part.joints = self
                .data
                .read(&a, self.room, |j: [f64; 4]| j.map(|n| n as u16))?;
        }
        if p.get(&Semantic::Joints(1)).is_some() {
            self.missing
                .insert("more than 4 bones for one vertex".into());
        }
        for w in &mut part.weights {
            let sum: f32 = w.iter().sum();
            *w = if sum > 1e-6 {
                w.map(|n| n / sum)
            } else {
                [1.0, 0.0, 0.0, 0.0]
            };
        }
        for target in p.morph_targets() {
            let mut read = |a: Option<gltf::Accessor>| match a {
                Some(a) => self.data.floats::<3>(&a, self.room),
                None => Ok(vec![]),
            };
            part.morphs.push(Morph {
                positions: read(target.positions())?,
                normals: read(target.normals())?,
                tangents: read(target.tangents())?,
            });
        }
        let n = positions.len();
        part.positions = positions;
        let whole = |len: usize| len == 0 || len == n;
        if ![
            part.normals.len(),
            part.tangents.len(),
            part.places[0].len(),
            part.places[1].len(),
            part.colors.len(),
            part.joints.len(),
            part.weights.len(),
        ]
        .into_iter()
        .chain(
            part.morphs
                .iter()
                .flat_map(|m| [m.positions.len(), m.normals.len(), m.tangents.len()]),
        )
        .all(whole)
        {
            return broken("some of its vertices are incomplete");
        }
        if part.normals.is_empty() {
            self.flat(&mut part)?;
        }
        Ok(Some(part))
    }

    fn extra<const N: usize>(&mut self, p: &Primitive, what: Semantic) -> Check<Vec<[f32; N]>> {
        match p.get(&what) {
            Some(a) => self.data.floats(&a, self.room),
            None => Ok(vec![]),
        }
    }

    /// glTF asks for flat sides where a file has no normals, so no two triangles share a corner.
    fn flat(&mut self, part: &mut Part) -> Check<()> {
        fn apart<T: Copy>(all: &mut Vec<T>, corners: &[u32]) {
            if !all.is_empty() {
                *all = corners.iter().map(|c| all[*c as usize]).collect();
            }
        }
        reserve(part.corners.len(), 128 + part.morphs.len() * 36, self.room)?;
        let corners = std::mem::take(&mut part.corners);
        apart(&mut part.positions, &corners);
        apart(&mut part.places[0], &corners);
        apart(&mut part.places[1], &corners);
        apart(&mut part.colors, &corners);
        apart(&mut part.joints, &corners);
        apart(&mut part.weights, &corners);
        for m in &mut part.morphs {
            apart(&mut m.positions, &corners);
            m.normals.clear();
            m.tangents.clear();
        }
        // Tangents mean nothing without the normals they belong to.
        part.tangents.clear();
        for three in part.positions.as_chunks::<3>().0 {
            let [a, b, c] = three.map(|p| p.map(f64::from));
            let (u, v): ([f64; 3], [f64; 3]) = (
                std::array::from_fn(|i| b[i] - a[i]),
                std::array::from_fn(|i| c[i] - a[i]),
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let long = n.iter().map(|n| n * n).sum::<f64>().sqrt();
            let n = if long > 0.0 {
                n.map(|n| (n / long) as f32)
            } else {
                [0.0, 0.0, 1.0]
            };
            part.normals.extend([n; 3]);
        }
        part.corners = (0..corners.len() as u32).collect();
        Ok(())
    }

    fn clip(&mut self, a: &gltf::Animation, nodes: &[Node], meshes: &[Mesh]) -> Check<Clip> {
        let mut tracks = vec![];
        for channel in a.channels() {
            let (sampler, target) = (channel.sampler(), channel.target());
            let node = target.node().index();
            let shapes = nodes[node]
                .mesh
                .and_then(|m| meshes[m].parts.iter().map(|p| p.morphs.len()).max())
                .unwrap_or(0);
            let (moves, width) = match target.property() {
                Property::Translation => (Moves::At, 3),
                Property::Rotation => (Moves::Turn, 4),
                Property::Scale => (Moves::Scale, 3),
                Property::MorphTargetWeights => (Moves::Weights, shapes),
            };
            let between = match sampler.interpolation() {
                Interpolation::Step => Between::Step,
                Interpolation::Linear => Between::Linear,
                Interpolation::CubicSpline => Between::Cubic,
            };
            let times: Vec<f32> = self.data.floats::<1>(&sampler.input(), self.room)?.concat();
            let out = sampler.output();
            let values: Vec<f32> = match moves {
                Moves::Weights => self.data.floats::<1>(&out, self.room)?.concat(),
                Moves::Turn => self.data.floats::<4>(&out, self.room)?.concat(),
                _ => self.data.floats::<3>(&out, self.room)?.concat(),
            };
            if times.is_empty() || times[0] < 0.0 || times.windows(2).any(|t| t[1] <= t[0]) {
                return broken("the times of an animation do not go forward");
            }
            let need = times.len() * width * if between == Between::Cubic { 3 } else { 1 };
            if values.len() < need {
                return broken("an animation is incomplete");
            }
            if width > 0 {
                tracks.push(Track {
                    node,
                    moves,
                    between,
                    times,
                    values,
                    width,
                });
            }
        }
        let last = tracks.iter().filter_map(|t| t.times.last());
        Ok(Clip {
            name: a
                .name()
                .map_or_else(|| format!("{}", a.index() + 1), str::to_string),
            seconds: f64::from(last.fold(0.0f32, |a, b| a.max(*b))),
            tracks,
        })
    }
}

impl Material {
    pub fn plain() -> Material {
        Material {
            name: String::new(),
            color: [1.0; 4],
            metal: 1.0,
            rough: 1.0,
            glow: [0.0; 3],
            color_picture: None,
            metal_rough_picture: None,
            glow_picture: None,
            normal_picture: None,
            normal_scale: 1.0,
            shade_picture: None,
            shade_strength: 1.0,
            cover: Cover::Opaque,
            both_sides: false,
            unlit: false,
            clear: 0.0,
            clear_picture: None,
            bend: 1.5,
            thick: 0.0,
            thick_picture: None,
            absorb: [0.0; 3],
            coat: 0.0,
            coat_rough: 0.0,
            coat_picture: None,
            coat_rough_picture: None,
            coat_normal_picture: None,
            coat_normal_scale: 1.0,
            sheen: [0.0; 3],
            sheen_rough: 0.0,
            sheen_picture: None,
            sheen_rough_picture: None,
        }
    }
}

/// One number of an extension, between 0 and `most`.
fn factor(v: Option<&Value>, or: f32, most: f64) -> f32 {
    v.and_then(Value::as_f64)
        .map_or(or, |n| n.clamp(0.0, most) as f32)
}

fn material(document: &Document, m: &gltf::Material) -> Check<Material> {
    let (coat, sheen) = (
        m.extension_value("KHR_materials_clearcoat"),
        m.extension_value("KHR_materials_sheen"),
    );
    let (clear, volume) = (
        m.extension_value("KHR_materials_transmission"),
        m.extension_value("KHR_materials_volume"),
    );
    let bend = m
        .extension_value("KHR_materials_ior")
        .and_then(|e| e.get("ior")?.as_f64())
        .map_or(1.5, |n| match n {
            // The standard: 0 stands for a perfect mirror.
            0.0 => 1e6,
            n => n.clamp(1.0, 1e6) as f32,
        });
    // The colour that is left after this distance.
    let reach = volume
        .and_then(|v| v.get("attenuationDistance")?.as_f64())
        .filter(|d| *d > 0.0)
        .map_or(f32::INFINITY, |d| d.clamp(1e-6, 1e30) as f32);
    let inside = |e: Option<&Value>, name: &str| -> Check<Option<Texture>> {
        let Some(info) = e.and_then(|e| e.get(name)) else {
            return Ok(None);
        };
        let number = |name| info.get(name).and_then(Value::as_u64);
        let found = number("index").and_then(|i| document.textures().nth(usize::try_from(i).ok()?));
        let Some(found) = found else {
            return broken("it uses a picture that does not exist");
        };
        let moved = info
            .get("extensions")
            .and_then(|e| e.get("KHR_texture_transform"));
        let set = number("texCoord").unwrap_or(0).min(1) as u32;
        Ok(Some(texture(&found, set, moved)))
    };
    let pbr = m.pbr_metallic_roughness();
    let strength = m
        .extension_value("KHR_materials_emissive_strength")
        .and_then(|e| e.get("emissiveStrength")?.as_f64())
        .map_or(1.0, |s| s.clamp(0.0, 1e6) as f32);
    let info = |i: Option<gltf::texture::Info>| {
        i.map(|i| {
            texture(
                &i.texture(),
                i.tex_coord(),
                i.extension_value("KHR_texture_transform"),
            )
        })
    };
    Ok(Material {
        name: m.name().unwrap_or("").into(),
        color: pbr.base_color_factor(),
        metal: pbr.metallic_factor(),
        rough: pbr.roughness_factor(),
        glow: m.emissive_factor().map(|g| g * strength),
        color_picture: info(pbr.base_color_texture()),
        metal_rough_picture: info(pbr.metallic_roughness_texture()),
        glow_picture: info(m.emissive_texture()),
        normal_scale: m.normal_texture().map_or(1.0, |t| t.scale()),
        normal_picture: m.normal_texture().map(|t| {
            texture(
                &t.texture(),
                t.tex_coord(),
                t.extension_value("KHR_texture_transform"),
            )
        }),
        shade_strength: m.occlusion_texture().map_or(1.0, |t| t.strength()),
        shade_picture: m.occlusion_texture().map(|t| {
            texture(
                &t.texture(),
                t.tex_coord(),
                t.extension_value("KHR_texture_transform"),
            )
        }),
        cover: match m.alpha_mode() {
            AlphaMode::Opaque => Cover::Opaque,
            AlphaMode::Mask => Cover::Mask(m.alpha_cutoff().unwrap_or(0.5)),
            AlphaMode::Blend => Cover::Blend,
        },
        both_sides: m.double_sided(),
        unlit: m.extension_value("KHR_materials_unlit").is_some(),
        clear: factor(clear.and_then(|c| c.get("transmissionFactor")), 0.0, 1.0),
        clear_picture: inside(clear, "transmissionTexture")?,
        bend,
        thick: factor(volume.and_then(|v| v.get("thicknessFactor")), 0.0, 1e6),
        thick_picture: inside(volume, "thicknessTexture")?,
        absorb: [0, 1, 2].map(|i| {
            let left = volume.and_then(|v| v.get("attenuationColor")?.get(i));
            -factor(left, 1.0, 1.0).max(1e-6).ln() / reach
        }),
        coat: factor(coat.and_then(|c| c.get("clearcoatFactor")), 0.0, 1.0),
        coat_rough: factor(
            coat.and_then(|c| c.get("clearcoatRoughnessFactor")),
            0.0,
            1.0,
        ),
        coat_picture: inside(coat, "clearcoatTexture")?,
        coat_rough_picture: inside(coat, "clearcoatRoughnessTexture")?,
        coat_normal_picture: inside(coat, "clearcoatNormalTexture")?,
        coat_normal_scale: factor(
            coat.and_then(|c| c.get("clearcoatNormalTexture")?.get("scale")),
            1.0,
            100.0,
        ),
        sheen: [0, 1, 2].map(|i| {
            let color = sheen.and_then(|s| s.get("sheenColorFactor")?.get(i));
            factor(color, 0.0, 1.0)
        }),
        sheen_rough: factor(sheen.and_then(|s| s.get("sheenRoughnessFactor")), 0.0, 1.0),
        sheen_picture: inside(sheen, "sheenColorTexture")?,
        sheen_rough_picture: inside(sheen, "sheenRoughnessTexture")?,
    })
}

fn texture(t: &gltf::Texture, set: u32, moved: Option<&Value>) -> Texture {
    let number = |v: Option<&Value>, or: f32| {
        v.and_then(Value::as_f64)
            .filter(|n| n.abs() < 1e6)
            .map_or(or, |n| n as f32)
    };
    let two = |name: &str, or: f32| {
        let v = moved.and_then(|m| m.get(name));
        [0, 1].map(|i| number(v.and_then(|v| v.get(i)), or))
    };
    let edge = |w| match w {
        WrappingMode::Repeat => Edge::Repeat,
        WrappingMode::MirroredRepeat => Edge::Mirror,
        WrappingMode::ClampToEdge => Edge::Clamp,
    };
    let own = moved.and_then(|m| m.get("texCoord")?.as_u64());
    Texture {
        image: t.source().index(),
        set: own.unwrap_or(u64::from(set)).min(1) as usize,
        edges: [edge(t.sampler().wrap_s()), edge(t.sampler().wrap_t())],
        pixels: t.sampler().mag_filter() == Some(MagFilter::Nearest),
        offset: two("offset", 0.0),
        turn: number(moved.and_then(|m| m.get("rotation")), 0.0),
        scale: two("scale", 1.0),
    }
}
