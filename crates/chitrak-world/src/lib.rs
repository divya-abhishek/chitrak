//! Draws the 3D part of a scene on the GPU, or on the processor with the same shaders.
//!
//! A frame is drawn many times and averaged. Each time the pixels, the lens,
//! the shutter and the lamps move a little, which gives smooth edges, depth of
//! field, motion blur and soft shadows together. The little moves are the same
//! in every frame, and a frame depends on nothing but the scene and its number.
#![forbid(unsafe_code)]

mod gpu;
mod halves;
mod samples;
mod shapes;
mod sky;
mod space;
mod stage;
mod world;

pub use gpu::{Choice, Gpu, adapters, avoid_reason};
pub use stage::{ClipFacts, InView, ModelFacts, Stage};
pub use world::World;

/// What is wrong and how to fix it. The message continues after the name of the file.
type Problem = (String, String);

/// How bright light becomes a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Agx,
    Neutral,
    None,
}

/// How many times each frame is drawn and averaged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// 4 times: quick and grainy.
    Draft,
    /// 64 times.
    Final,
}

impl Quality {
    fn samples(self) -> u32 {
        match self {
            Quality::Draft => 4,
            Quality::Final => 64,
        }
    }
}
