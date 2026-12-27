//! Evenly spread points between 0 and 1, the same for every frame.
//!
//! Sobol points with Owen scrambling, one independent pair per use, after
//! Brent Burley, "Practical Hash-based Owen Scrambling" (JCGT 2020).

fn scramble(x: u32, seed: u32) -> u32 {
    let mut x = x.reverse_bits().wrapping_add(seed);
    for k in [0x6c50_b47c, 0xb82f_1e52, 0xc7af_e638, 0x8d22_f6e6u32] {
        x ^= x.wrapping_mul(k);
    }
    x.reverse_bits()
}

fn hash(x: u32) -> u32 {
    let x = (x ^ (x >> 16)).wrapping_mul(0x7feb_352d);
    let x = (x ^ (x >> 15)).wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// Point `i` of the set number `use_`.
pub fn pair(i: u32, use_: u32) -> [f64; 2] {
    let seed = hash(use_ + 1);
    let mut i = scramble(i, seed);
    let x = i.reverse_bits();
    let (mut y, mut v) = (0, 1u32 << 31);
    while i != 0 {
        if i & 1 == 1 {
            y ^= v;
        }
        i >>= 1;
        v ^= v >> 1;
    }
    [scramble(x, hash(seed)), scramble(y, hash(seed ^ 0x55))]
        .map(|n| (f64::from(n) + 0.5) / 4_294_967_296.0)
}

/// A point in a disc of radius 1.
pub fn disc([a, b]: [f64; 2]) -> [f64; 2] {
    // Shirley and Chiu's mapping keeps neighbours together.
    let (x, y) = (2.0 * a - 1.0, 2.0 * b - 1.0);
    if x == 0.0 && y == 0.0 {
        return [0.0; 2];
    }
    let quarter = std::f64::consts::FRAC_PI_4;
    let (r, angle) = if x.abs() > y.abs() {
        (x, quarter * y / x)
    } else {
        (y, 2.0 * quarter - quarter * x / y)
    };
    [r * angle.cos(), r * angle.sin()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixty_four_points_fill_every_square_and_strip_once() {
        for use_ in 0..20 {
            let points: Vec<_> = (0..64).map(|i| pair(i, use_)).collect();
            for [w, h] in [[8, 8], [64, 1], [1, 64], [16, 4]] {
                let mut seen = vec![0; 64];
                for [x, y] in &points {
                    let cell = |v: f64, n: usize| (v * n as f64) as usize;
                    seen[cell(*y, h) * w + cell(*x, w)] += 1;
                }
                assert!(
                    seen.iter().all(|n| *n == 1),
                    "use {use_}, {w}x{h}: {seen:?}"
                );
            }
        }
    }
}
