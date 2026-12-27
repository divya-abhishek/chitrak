//! The little matrix arithmetic that moving a model needs.

/// Four columns, as in glTF.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Matrix(pub [[f64; 4]; 4]);

impl Matrix {
    pub const ONE: Matrix = Matrix([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    /// Scales first, then turns, then moves. `turn` is a quaternion of length 1.
    pub fn parts(at: [f64; 3], [x, y, z, w]: [f64; 4], s: [f64; 3]) -> Matrix {
        let column = |v: [f64; 3], s: f64| [v[0] * s, v[1] * s, v[2] * s, 0.0];
        Matrix([
            column(
                [
                    1.0 - 2.0 * (y * y + z * z),
                    2.0 * (x * y + z * w),
                    2.0 * (x * z - y * w),
                ],
                s[0],
            ),
            column(
                [
                    2.0 * (x * y - z * w),
                    1.0 - 2.0 * (x * x + z * z),
                    2.0 * (y * z + x * w),
                ],
                s[1],
            ),
            column(
                [
                    2.0 * (x * z + y * w),
                    2.0 * (y * z - x * w),
                    1.0 - 2.0 * (x * x + y * y),
                ],
                s[2],
            ),
            [at[0], at[1], at[2], 1.0],
        ])
    }

    pub fn from_f32(m: [[f32; 4]; 4]) -> Matrix {
        Matrix(m.map(|c| c.map(f64::from)))
    }

    pub fn times(&self, other: &Matrix) -> Matrix {
        Matrix(
            other
                .0
                .map(|c| std::array::from_fn(|row| (0..4).map(|k| self.0[k][row] * c[k]).sum())),
        )
    }

    pub fn point(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let m = &self.0;
        std::array::from_fn(|i| m[0][i] * x + m[1][i] * y + m[2][i] * z + m[3][i])
    }
}

/// A quaternion of length 1. One without a direction becomes "no turn".
pub fn unit(q: [f64; 4]) -> [f64; 4] {
    let long = q.iter().map(|n| n * n).sum::<f64>().sqrt();
    if long > 1e-12 {
        q.map(|n| n / long)
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// The shortest way from one turn to another, at an even speed.
pub fn between(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
    let (a, mut b) = (unit(a), unit(b));
    let mut dot: f64 = (0..4).map(|i| a[i] * b[i]).sum();
    if dot < 0.0 {
        (b, dot) = (b.map(|n| -n), -dot);
    }
    let (p, q) = if dot > 0.9995 {
        (1.0 - t, t)
    } else {
        let angle = dot.acos();
        (
            ((1.0 - t) * angle).sin() / angle.sin(),
            (t * angle).sin() / angle.sin(),
        )
    };
    unit(std::array::from_fn(|i| a[i] * p + b[i] * q))
}
