//! H.264 video through the operating system's own encoder.

use std::path::Path;

/// Size and exact frame rate of a video.
#[derive(Clone, Copy, Debug)]
pub struct VideoSpec {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    pub bitrate: u32,
}

/// Writes `frames` RGBA pictures, produced one at a time by `picture`, to an MP4.
pub fn encode_h264(
    _path: &Path,
    _spec: VideoSpec,
    _frames: u32,
    _picture: &mut dyn FnMut(u32) -> Vec<u8>,
) -> Result<(), String> {
    Err("not built yet".into())
}
