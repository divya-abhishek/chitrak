//! Loads glTF models: shapes, materials, bones and animations. Model files come
//! from strangers, so every size is checked before memory is taken.
#![forbid(unsafe_code)]

mod data;
mod load;
mod matrix;
mod pose;

pub use matrix::Matrix;
pub use pose::{Placed, Pose};

/// What is wrong and how to fix it. The message continues after the name of the file.
pub type Problem = (String, String);

pub const MAX_TRIANGLES: u64 = 10_000_000;
/// Parts inside parts, from the brief.
pub const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone)]
pub struct Model {
    pub nodes: Vec<Node>,
    /// Every node, parents before children.
    order: Vec<usize>,
    pub meshes: Vec<Mesh>,
    pub skins: Vec<Skin>,
    /// The last one is glTF's plain material for parts without their own.
    pub materials: Vec<Material>,
    /// The PNG or JPEG files inside the model.
    pub images: Vec<Vec<u8>>,
    pub clips: Vec<Clip>,
    /// Extensions and features the file uses that are not drawn, in order of the alphabet.
    pub missing: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    /// Whether the scene of the file shows it.
    pub shown: bool,
    pub rest: Rest,
    pub mesh: Option<usize>,
    pub skin: Option<usize>,
    /// How far each morph shape is applied when no animation says otherwise.
    pub weights: Vec<f32>,
}

/// Where a node is without animation.
#[derive(Debug, Clone, Copy)]
pub enum Rest {
    Parts {
        at: [f64; 3],
        /// Quaternion: x, y, z, w.
        turn: [f64; 4],
        scale: [f64; 3],
    },
    Matrix(Matrix),
}

#[derive(Debug, Clone)]
pub struct Mesh {
    pub parts: Vec<Part>,
}

/// Triangles with one material.
#[derive(Debug, Clone, Default)]
pub struct Part {
    pub material: usize,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// Empty when the file has none.
    pub tangents: Vec<[f32; 4]>,
    /// Two sets of texture places, each empty when the file has none.
    pub places: [Vec<[f32; 2]>; 2],
    pub colors: Vec<[f32; 4]>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub corners: Vec<u32>,
    pub morphs: Vec<Morph>,
}

/// How far each vertex moves for one morph shape.
#[derive(Debug, Clone, Default)]
pub struct Morph {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub tangents: Vec<[f32; 3]>,
}

#[derive(Debug, Clone)]
pub struct Skin {
    pub joints: Vec<usize>,
    pub inverse: Vec<Matrix>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cover {
    Opaque,
    /// Holes where the opacity is below this.
    Mask(f32),
    Blend,
}

#[derive(Debug, Clone)]
pub struct Material {
    pub name: String,
    pub color: [f32; 4],
    pub metal: f32,
    pub rough: f32,
    pub glow: [f32; 3],
    pub color_picture: Option<Texture>,
    pub metal_rough_picture: Option<Texture>,
    pub glow_picture: Option<Texture>,
    pub normal_picture: Option<Texture>,
    pub normal_scale: f32,
    pub shade_picture: Option<Texture>,
    pub shade_strength: f32,
    pub cover: Cover,
    pub both_sides: bool,
    pub unlit: bool,
    /// A clear varnish over the material.
    /// How much light goes through it, as through glass.
    pub clear: f32,
    pub clear_picture: Option<Texture>,
    /// How much it bends light, 1.5 for glass.
    pub bend: f32,
    /// Its depth in the units of the mesh, or 0 for something as thin as a window.
    pub thick: f32,
    pub thick_picture: Option<Texture>,
    /// How fast each colour fades in it, per metre.
    pub absorb: [f32; 3],
    pub coat: f32,
    pub coat_rough: f32,
    pub coat_picture: Option<Texture>,
    pub coat_rough_picture: Option<Texture>,
    pub coat_normal_picture: Option<Texture>,
    pub coat_normal_scale: f32,
    /// The soft shine of cloth.
    pub sheen: [f32; 3],
    pub sheen_rough: f32,
    pub sheen_picture: Option<Texture>,
    pub sheen_rough_picture: Option<Texture>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Edge {
    Repeat,
    Mirror,
    Clamp,
}

#[derive(Debug, Clone, Copy)]
pub struct Texture {
    pub image: usize,
    /// Which set of texture places it uses: 0 or 1.
    pub set: usize,
    pub edges: [Edge; 2],
    /// Show hard pixels instead of smooth ones when enlarged.
    pub pixels: bool,
    pub offset: [f32; 2],
    pub turn: f32,
    pub scale: [f32; 2],
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub name: String,
    pub seconds: f64,
    pub(crate) tracks: Vec<Track>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Moves {
    At,
    Turn,
    Scale,
    Weights,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Between {
    Step,
    Linear,
    Cubic,
}

#[derive(Debug, Clone)]
pub(crate) struct Track {
    pub node: usize,
    pub moves: Moves,
    pub between: Between,
    pub times: Vec<f32>,
    /// `width` numbers for each time; for `Cubic` three times as many.
    pub values: Vec<f32>,
    pub width: usize,
}

impl Model {
    /// Reads a .glb or .gltf file. `read` opens files named inside it, relative
    /// to it. `room` is how many bytes may still be unpacked.
    pub fn new(
        data: &[u8],
        read: &dyn Fn(&str) -> Result<Vec<u8>, String>,
        room: &mut u64,
    ) -> Result<Model, Problem> {
        load::load(data, read, room)
    }

    /// The number of triangles in one frame.
    pub fn triangles(&self) -> u64 {
        let shown = self.nodes.iter().filter(|n| n.shown);
        let meshes = shown.filter_map(|n| self.meshes.get(n.mesh?));
        meshes
            .flat_map(|m| &m.parts)
            .map(|p| p.corners.len() as u64 / 3)
            .sum()
    }

    pub fn clip(&self, name: &str) -> Result<usize, Problem> {
        self.clips
            .iter()
            .position(|c| c.name == name)
            .ok_or_else(|| {
                let names: Vec<_> = self.clips.iter().map(|c| c.name.as_str()).collect();
                (
                    format!("has no animation called {name}"),
                    if names.is_empty() {
                        "Remove clip: this model has no animation".into()
                    } else {
                        format!("Use one of: {}", names.join(", "))
                    },
                )
            })
    }
}
