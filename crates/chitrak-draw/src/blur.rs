//! A Gaussian blur calculated in floating point.
//!
//! vello_cpu's own blur works in steps of 8 bits, which made large blurs a few
//! levels too bright and wide.
use vello_cpu::Pixmap;

/// How many Gaussian widths away a blur can still be seen: beyond this, less
/// than a quarter of one 8-bit level is left.
pub const REACH: f64 = 3.2;

/// Large blurs are drawn this many times smaller. Nothing is lost, because the
/// blur hides everything that a smaller picture cannot show.
pub fn shrink(sigma: f64) -> u16 {
    (sigma / 4.0).floor().clamp(1.0, 50_000.0) as u16
}

/// Blurs `small`, which is `by` times smaller than the screen, and returns `width` x `height`
/// pixels of it at full size, leaving out `margin` pixels at the left and top.
pub fn blur(small: &Pixmap, by: u16, sigma: f64, margin: f64, [width, height]: [u16; 2]) -> Pixmap {
    let k = f64::from(by);
    // Shrinking and enlarging blur a little by themselves: a box of k pixels and a triangle of 2k.
    let own = if by > 1 {
        k * k / 12.0 + k * k / 6.0
    } else {
        0.0
    };
    let sigma = (sigma * sigma - own).max(0.0).sqrt() / k;
    let weights = weights(sigma);
    let (w, h) = (usize::from(small.width()), usize::from(small.height()));
    let source: Vec<[f32; 4]> = small
        .data_as_u8_slice()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| p.map(f32::from))
        .collect();
    // Each pass turns rows into columns, so two passes blur both ways and turn the picture back.
    let across = pass(&source, w, h, &weights);
    let both = pass(&across, h, w, &weights);

    let mut out = Pixmap::new(width, height);
    let columns: Vec<_> = (0..width)
        .map(|x| place(f64::from(x) + margin, k, w))
        .collect();
    let mut row = vec![[0.0f32; 4]; w];
    for (y, line) in out
        .data_as_u8_slice_mut()
        .chunks_exact_mut(usize::from(width) * 4)
        .enumerate()
    {
        let (y1, y2, t) = place(y as f64 + margin, k, h);
        for (x, v) in row.iter_mut().enumerate() {
            *v = mix(both[y1 * w + x], both[y2 * w + x], t);
        }
        for (pixel, (x1, x2, t)) in line.as_chunks_mut::<4>().0.iter_mut().zip(&columns) {
            *pixel = mix(row[*x1], row[*x2], *t).map(|v| (v + 0.5) as u8);
        }
    }
    out.set_may_have_transparency(true);
    out
}

/// The two pixels of the small picture around a pixel of the large one, and the mix of them.
fn place(x: f64, k: f64, len: usize) -> (usize, usize, f32) {
    let at = ((x + 0.5) / k - 0.5).clamp(0.0, (len - 1) as f64);
    (
        at as usize,
        (at as usize + 1).min(len - 1),
        at.fract() as f32,
    )
}

fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// One half of the curve, from the middle outwards.
fn weights(sigma: f64) -> Vec<f32> {
    if sigma < 0.05 {
        return vec![1.0];
    }
    let half: Vec<f64> = (0..=(sigma * REACH).ceil() as usize)
        .map(|i| (-((i * i) as f64) / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum = half[0] + 2.0 * half[1..].iter().sum::<f64>();
    half.iter().map(|v| (v / sum) as f32).collect()
}

fn pass(from: &[[f32; 4]], w: usize, h: usize, weights: &[f32]) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; from.len()];
    for (y, row) in from.chunks_exact(w).enumerate() {
        if row.iter().all(|p| p[3] == 0.0) {
            continue;
        }
        for x in 0..w {
            let mut sum = row[x].map(|v| v * weights[0]);
            for (i, weight) in weights.iter().enumerate().skip(1) {
                let left = x.checked_sub(i).map_or([0.0; 4], |x| row[x]);
                let right = row.get(x + i).copied().unwrap_or_default();
                for c in 0..4 {
                    sum[c] += (left[c] + right[c]) * weight;
                }
            }
            out[x * h + y] = sum;
        }
    }
    out
}
