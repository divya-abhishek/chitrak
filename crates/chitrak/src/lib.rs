#![forbid(unsafe_code)]
//! Renders scene files with 2D graphics and 3D models to images and video.

/// The command name. Change it here and in the Cargo manifests.
pub const APP: &str = "chitrak";

pub mod batch;
pub mod check;
pub mod device_report;
pub mod doctor;
pub mod gpu;
mod http;
pub mod inspect;
pub mod mcp;
pub mod render;
mod report;
pub mod site;
mod table;
pub mod templates;
