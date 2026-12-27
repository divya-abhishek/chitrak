//! H.264 video through the operating system's own encoder.
//!
//! This crate may use `unsafe`, because system encoders are C interfaces.

use std::path::Path;

pub mod mp4;
#[cfg(windows)]
mod windows_mf;

/// The quality of finished videos.
pub const QUALITY: u32 = 70;

/// Size and exact frame rate of a video.
#[derive(Clone, Copy, Debug)]
pub struct VideoSpec {
    pub width: u32,
    pub height: u32,
    pub fps_num: u32,
    pub fps_den: u32,
    /// From 1 to 100. The file grows with the detail in the pictures, and the
    /// quality stays the same.
    pub quality: u32,
}

/// Writes `frames` RGBA pictures, produced one at a time by `picture`, to an MP4.
pub fn encode_h264(
    path: &Path,
    spec: VideoSpec,
    frames: u32,
    picture: &mut dyn FnMut(u32) -> Vec<u8>,
) -> Result<(), String> {
    let width = spec.width.max(1) as usize;
    encode_nv12(path, spec, frames, &mut |n| Ok(to_nv12(&picture(n), width)))
}

/// Like `encode_h264`, for pictures that `to_nv12` has already converted.
pub fn encode_nv12(
    path: &Path,
    spec: VideoSpec,
    frames: u32,
    picture: &mut dyn FnMut(u32) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let VideoSpec {
        width,
        height,
        fps_num,
        fps_den,
        ..
    } = spec;
    if width == 0 || height == 0 || width % 2 != 0 || height % 2 != 0 {
        return Err(format!(
            "H.264 video needs an even width and height, not {width}x{height}"
        ));
    }
    if fps_num == 0 || fps_den == 0 {
        return Err("the frame rate must be above zero".into());
    }
    let mut nv12 = |n| {
        let data = picture(n)?;
        let want = width as usize * height as usize * 3 / 2;
        if data.len() == want {
            Ok(data)
        } else {
            Err(format!(
                "frame {n} has {} bytes, expected {want}",
                data.len()
            ))
        }
    };
    #[cfg(windows)]
    return windows_mf::encode(path, spec, frames, &mut nv12);
    #[cfg(not(windows))]
    {
        let _ = (path, frames, &mut nv12);
        Err("H.264 output is not built for this operating system yet".into())
    }
}

/// Full-range RGBA to limited-range BT.709 NV12: brightness for every pixel,
/// then colour averaged over each 2x2 block. Width and height must be even.
pub fn to_nv12(rgba: &[u8], width: usize) -> Vec<u8> {
    let height = rgba.len() / 4 / width;
    let luma =
        |p: &[u8]| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]);
    let mut out = Vec::with_capacity(width * height * 3 / 2);
    out.extend(
        rgba.as_chunks::<4>()
            .0
            .iter()
            .map(|p| (16.5 + luma(p) * 219.0 / 255.0) as u8),
    );
    for y in (0..height).step_by(2) {
        for x in (0..width).step_by(2) {
            let (mut cb, mut cr) = (0.0, 0.0);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let p = &rgba[((y + dy) * width + x + dx) * 4..][..3];
                cb += (f32::from(p[2]) - luma(p)) / 1.8556;
                cr += (f32::from(p[0]) - luma(p)) / 1.5748;
            }
            out.push((128.5 + cb / 4.0 * 224.0 / 255.0) as u8);
            out.push((128.5 + cr / 4.0 * 224.0 / 255.0) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::to_nv12;

    #[test]
    fn known_bt709_values() {
        let flat = |c: [u8; 3]| to_nv12(&[c[0], c[1], c[2], 255].repeat(4), 2);
        assert_eq!(flat([255, 255, 255]), [235, 235, 235, 235, 128, 128]);
        assert_eq!(flat([0, 0, 0]), [16, 16, 16, 16, 128, 128]);
        assert_eq!(flat([255, 0, 0]), [63, 63, 63, 63, 102, 240]);
    }
}
