#![forbid(unsafe_code)]
//! Renders scene files with 2D graphics and 3D models to images and video.

/// The command name. Change it here and in the Cargo manifests.
pub const APP: &str = "chitrak";

pub mod check;
pub mod doctor;
pub mod gpu;
mod http;
pub mod render;
pub mod site;
pub mod templates;
