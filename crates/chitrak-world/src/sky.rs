//! Light from all around: Radiance .hdr files, and the built-in studio.
use crate::Problem;

/// Red, green, blue and an unused number per pixel, the top row first. The left
/// edge is towards -X, the middle towards +X, and +Z halfway from there to the right, as in Blender.
pub struct Sky {
    pub size: [u32; 2],
    pub pixels: Vec<[f32; 4]>,
}

fn broken(what: &str) -> Problem {
    (
        format!("cannot be opened: {what}"),
        "Use a Radiance .hdr file that opens in other programs".into(),
    )
}

impl Sky {
    pub fn read(data: &[u8], room: &mut u64) -> Result<Sky, Problem> {
        let mut rest = data;
        let mut line = || -> Option<&[u8]> {
            let end = rest.iter().take(4096).position(|b| *b == b'\n')?;
            let line = &rest[..end];
            rest = &rest[end + 1..];
            Some(line.strip_suffix(b"\r").unwrap_or(line))
        };
        if !line().is_some_and(|l| l.starts_with(b"#?")) {
            return Err(broken("it is not a Radiance .hdr picture"));
        }
        loop {
            match line() {
                Some(b"") => break,
                Some(l) if l.starts_with(b"FORMAT=") && l != b"FORMAT=32-bit_rle_rgbe" => {
                    return Err(broken("its colours are not RGB"));
                }
                Some(_) => {}
                None => return Err(broken("it is incomplete")),
            }
        }
        let size = line().and_then(|l| {
            let words: Vec<_> = std::str::from_utf8(l).ok()?.split_whitespace().collect();
            match words[..] {
                ["-Y", h, "+X", w] => Some([w.parse::<u32>().ok()?, h.parse::<u32>().ok()?]),
                _ => None,
            }
        });
        let [w, h] = size.ok_or_else(|| broken("its size cannot be read"))?;
        if w == 0 || h == 0 || w > 16_384 || h > 16_384 {
            return Err((
                format!("is {w}x{h} pixels"),
                "Use a sky with sides up to 16384 pixels".into(),
            ));
        }
        *room = room
            .checked_sub(u64::from(w) * u64::from(h) * 16)
            .ok_or_else(|| {
                (
                    "does not fit: the pictures of this scene need more than 2 GB".to_string(),
                    "Use fewer or smaller pictures".to_string(),
                )
            })?;
        let short = || broken("it is incomplete");
        // Every row takes at least a few bytes, so an empty file cannot claim a big picture.
        if rest.len() < h as usize * 4 {
            return Err(short());
        }
        let mut pixels = Vec::with_capacity(w as usize * h as usize);
        let mut row = vec![[0u8; 4]; w as usize];
        for _ in 0..h {
            rest = read_row(rest, &mut row).ok_or_else(short)?;
            pixels.extend(
                row.iter()
                    .map(|[r, g, b, e]| {
                        let scale = if *e == 0 {
                            0.0
                        } else {
                            f32::from(*e).mul_add(1.0, -136.0).exp2()
                        };
                        [r, g, b].map(|c| f32::from(*c) * scale)
                    })
                    .map(|[r, g, b]| [r, g, b, 1.0]),
            );
        }
        Ok(Sky {
            size: [w, h],
            pixels,
        })
    }

    /// A soft grey room with a large light at the front right, a tall one at
    /// the left and a faint one above.
    pub fn studio() -> Sky {
        let [w, h] = [512u32, 256];
        // Direction in degrees, half the width and height in degrees, brightness.
        const LIGHTS: [([f32; 2], [f32; 2], f32); 3] = [
            ([42.0, 42.0], [30.0, 22.0], 6.0),
            ([-75.0, 25.0], [14.0, 34.0], 3.5),
            ([180.0, 60.0], [40.0, 16.0], 2.0),
        ];
        let mut pixels = Vec::with_capacity((w * h) as usize);
        for y in 0..h {
            let up = 90.0 - (y as f32 + 0.5) / h as f32 * 180.0;
            for x in 0..w {
                let round = (x as f32 + 0.5) / w as f32 * 360.0;
                // The angle from the front, to the right.
                let side = 270.0 - round;
                let mut light = 0.42 + 0.22 * (up / 90.0);
                for ([a, e], [half_w, half_h], bright) in LIGHTS {
                    let da = (side - a + 540.0).rem_euclid(360.0) - 180.0;
                    let soft = |d: f32, half: f32| {
                        let t = ((half + 4.0 - d.abs()) / 8.0).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    };
                    light +=
                        bright * soft(da * up.to_radians().cos(), half_w) * soft(up - e, half_h);
                }
                pixels.push([light, light, light, 1.0]);
            }
        }
        Sky {
            size: [w, h],
            pixels,
        }
    }
}

fn read_row<'a>(data: &'a [u8], row: &mut [[u8; 4]]) -> Option<&'a [u8]> {
    let w = row.len();
    if (8..32_768).contains(&w)
        && data.len() >= 4
        && data[..2] == [2, 2]
        && usize::from(data[2]) << 8 | usize::from(data[3]) == w
    {
        let mut data = &data[4..];
        for channel in 0..4 {
            let mut x = 0;
            while x < w {
                let (n, after) = data.split_first()?;
                let n = usize::from(*n);
                let run = n > 128;
                let n = if run { n - 128 } else { n };
                if n == 0 || x + n > w || after.len() < if run { 1 } else { n } {
                    return None;
                }
                for (i, p) in row[x..x + n].iter_mut().enumerate() {
                    p[channel] = after[if run { 0 } else { i }];
                }
                x += n;
                data = &after[if run { 1 } else { n }..];
            }
        }
        return Some(data);
    }
    let (mut data, mut x, mut shift) = (data, 0, 0);
    while x < w {
        let (p, after) = data.split_first_chunk::<4>()?;
        data = after;
        if p[..3] == [1, 1, 1] {
            // The old way to repeat the pixel before.
            let n = usize::from(p[3]).checked_shl(shift)?;
            if x == 0 || x + n > w {
                return None;
            }
            let before = row[x - 1];
            row[x..x + n].fill(before);
            x += n;
            shift = (shift + 8).min(24);
        } else {
            row[x] = *p;
            x += 1;
            shift = 0;
        }
    }
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skies_are_read_in_all_three_ways_of_packing() {
        let head =
            |w: u32| format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X {w}\n").into_bytes();
        let read = |data: Vec<u8>| Sky::read(&data, &mut (1 << 30)).map(|s| s.pixels);
        let one = [1.0, 0.5, 0.0, 1.0];
        let mut flat = head(2);
        flat.extend([128, 64, 0, 129, 128, 64, 0, 129]);
        assert_eq!(read(flat).unwrap(), [one; 2]);
        let mut old = head(3);
        old.extend([128, 64, 0, 129, 1, 1, 1, 2]);
        assert_eq!(read(old).unwrap(), [one; 3]);
        let mut new = head(8);
        new.extend([
            2, 2, 0, 8, 136, 128, 136, 64, 8, 0, 0, 0, 0, 0, 0, 0, 0, 136, 129,
        ]);
        assert_eq!(read(new.clone()).unwrap(), [one; 8]);
        for cut in 0..new.len() {
            assert!(read(new[..cut].to_vec()).is_err(), "{cut} bytes");
        }
    }

    #[test]
    fn damaged_skies_never_crash() {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../suites/assets/light/studio_small_08_1k.hdr"
        );
        let whole = std::fs::read(file).unwrap();
        let text = whole.windows(3).position(|w| w == b"+X ").unwrap();
        // The same picture, but only 8 rows of it, to try many damages quickly.
        let mut small = whole[..12_000].to_vec();
        let old = whole[..text].windows(3).rposition(|w| w == b"512").unwrap();
        small[old..old + 3].copy_from_slice(b"003");
        assert!(Sky::read(&small, &mut (1 << 30)).is_ok());
        let mut n = 1u32;
        let mut random = |below: usize| {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (n >> 8) as usize % below
        };
        for _ in 0..3000 {
            let mut bad = small.clone();
            for _ in 0..=random(4) {
                let at = if random(2) == 0 {
                    random(120)
                } else {
                    random(bad.len())
                };
                bad[at] = random(256) as u8;
            }
            bad.truncate(bad.len() - random(3) * random(4000));
            let _ = Sky::read(&bad, &mut (1 << 28));
        }
    }
}
