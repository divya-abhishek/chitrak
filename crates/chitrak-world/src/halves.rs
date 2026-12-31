//! Smaller copies of pictures, made by the processor without a graphics driver.
use std::borrow::Cow;
use std::sync::OnceLock;

use crate::Gpu;

/// Steps of the table from light back to sRGB.
const STEPS: usize = 1 << 14;

/// A picture with 4 bytes per pixel and all its smaller copies, for the software device.
/// It is halved until no side is longer than `most`.
pub(crate) fn texture(
    gpu: &Gpu,
    [w, h]: [u32; 2],
    pixels: &[u8],
    most: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    let colors = format.is_srgb();
    let (mut size, mut from) = within([w as usize, h as usize], pixels, most as usize, colors);
    let [width, height] = size.map(|v| v as u32);
    let mips = width.max(height).ilog2() + 1;
    let t = gpu.texture([width, height], 1, mips, format, usage);
    for mip in 0..mips {
        if mip > 0 {
            let (next, small) = half(size, &from, colors);
            (size, from) = (next, small.into());
        }
        let [width, height] = size.map(|v| v as u32);
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                mip_level: mip,
                ..t.as_image_copy()
            },
            &from,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }
    t.create_view(&Default::default())
}

/// The picture, halved until no side is longer than `most`.
fn within(
    mut size: [usize; 2],
    pixels: &[u8],
    most: usize,
    colors: bool,
) -> ([usize; 2], Cow<'_, [u8]>) {
    let mut from = Cow::Borrowed(pixels);
    while size[0].max(size[1]) > most {
        let (next, small) = half(size, &from, colors);
        (size, from) = (next, small.into());
    }
    (size, from)
}

/// Half as wide and high. Colours are mixed as light, opacity and other numbers as they are.
fn half([w, h]: [usize; 2], from: &[u8], colors: bool) -> ([usize; 2], Vec<u8>) {
    static TABLES: OnceLock<([f32; 256], Vec<u8>)> = OnceLock::new();
    let (light, srgb) = TABLES.get_or_init(|| {
        let light = std::array::from_fn(|i| {
            let v = i as f32 / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        });
        let back = |i| {
            let v = i as f32 / STEPS as f32;
            let v = if v <= 0.0031308 {
                v * 12.92
            } else {
                1.055 * v.powf(1.0 / 2.4) - 0.055
            };
            (v * 255.0).round() as u8
        };
        (light, (0..=STEPS).map(back).collect())
    });
    let next = [(w / 2).max(1), (h / 2).max(1)];
    let mut out = vec![0; next[0] * next[1] * 4];
    // Which two pixels one side of a new pixel mixes, and how much of the second.
    let two = |i: usize, new: usize, old: usize| {
        let at = ((i as f32 + 0.5) * old as f32 / new as f32 - 0.5).max(0.0);
        let first = (at as usize).min(old - 1);
        (first, (first + 1).min(old - 1), at - first as f32)
    };
    let row = |y: usize, out: &mut [u8]| {
        let (y0, y1, fy) = two(y, next[1], h);
        for (x, out) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x0, x1, fx) = two(x, next[0], w);
            for (k, out) in out.iter_mut().enumerate() {
                let linear = colors && k < 3;
                let one = |x: usize, y: usize| {
                    let v = from[(y * w + x) * 4 + k];
                    if linear {
                        light[usize::from(v)]
                    } else {
                        f32::from(v)
                    }
                };
                let mix = |a: f32, b: f32, f: f32| a + (b - a) * f;
                let v = mix(
                    mix(one(x0, y0), one(x1, y0), fx),
                    mix(one(x0, y1), one(x1, y1), fx),
                    fy,
                );
                *out = if linear {
                    srgb[(v * STEPS as f32).round() as usize]
                } else {
                    v.round() as u8
                };
            }
        }
    };
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let some = next[1].div_ceil(threads).max(16);
    std::thread::scope(|s| {
        for (i, rows) in out.chunks_mut(some * next[0] * 4).enumerate() {
            let row = &row;
            s.spawn(move || {
                for (y, out) in rows.chunks_mut(next[0] * 4).enumerate() {
                    row(i * some + y, out);
                }
            });
        }
    });
    (next, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_mix_as_light_and_numbers_as_they_are() {
        // Black and white, side by side, with opacity 0 and 100.
        let two = [0, 0, 0, 0, 255, 255, 255, 100];
        assert_eq!(half([2, 1], &two, true), ([1, 1], vec![188, 188, 188, 50]));
        assert_eq!(half([2, 1], &two, false), ([1, 1], vec![128, 128, 128, 50]));
        // Three pixels become one: the middle one, as a graphics card samples it.
        let three = [10, 0, 0, 255, 90, 0, 0, 255, 200, 0, 0, 255];
        assert_eq!(half([3, 1], &three, false), ([1, 1], vec![90, 0, 0, 255]));
        let grey = [119; 64 * 40 * 4];
        assert_eq!(
            half([64, 40], &grey, true),
            ([32, 20], vec![119; 32 * 20 * 4])
        );
    }

    #[test]
    fn only_pictures_over_the_limit_shrink() {
        let grey = [119; 64 * 40 * 4];
        assert_eq!(within([64, 40], &grey, 64, true).0, [64, 40]);
        assert_eq!(within([64, 40], &grey, 63, true).0, [32, 20]);
        assert_eq!(within([64, 40], &grey, 16, true).0, [16, 10]);
    }
}
