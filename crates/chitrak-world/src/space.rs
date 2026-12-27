//! Vectors and matrices.
use chitrak_model::Matrix;

pub type V3 = [f64; 3];
/// The lowest and highest x, y and z.
pub type Bounds = [V3; 2];

pub fn add(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] + b[i])
}

pub fn sub(a: V3, b: V3) -> V3 {
    std::array::from_fn(|i| a[i] - b[i])
}

pub fn mul(a: V3, s: f64) -> V3 {
    a.map(|v| v * s)
}

pub fn dot(a: V3, b: V3) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn long(a: V3) -> f64 {
    dot(a, a).sqrt()
}

/// Length 1 in the same direction, or `or` when there is no direction.
pub fn unit(a: V3, or: V3) -> V3 {
    let l = long(a);
    if l > 1e-12 { mul(a, 1.0 / l) } else { or }
}

/// Right, up and back of someone who looks along `forward` with a level head.
pub fn facing(forward: V3) -> [V3; 3] {
    let back = mul(unit(forward, [0.0, 0.0, -1.0]), -1.0);
    // Straight down, the top of the view is away from the front; straight up, towards it.
    let up = if back[1] > 0.999_999 {
        [0.0, 0.0, -1.0]
    } else if back[1] < -0.999_999 {
        [0.0, 0.0, 1.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let right = unit(cross(up, back), [1.0, 0.0, 0.0]);
    [right, cross(back, right), back]
}

/// Places first, then `roll`, `tilt`, `turn` and last the move to `at`.
pub fn placed(at: V3, turn: f64, tilt: f64, roll: f64, scale: V3) -> Matrix {
    let (ts, tc) = turn.to_radians().sin_cos();
    let (xs, xc) = tilt.to_radians().sin_cos();
    let (rs, rc) = (-roll).to_radians().sin_cos();
    let m = |c: [V3; 3], at: V3| {
        let four = |v: V3, w: f64| [v[0], v[1], v[2], w];
        Matrix([
            four(c[0], 0.0),
            four(c[1], 0.0),
            four(c[2], 0.0),
            four(at, 1.0),
        ])
    };
    let y = m([[tc, 0.0, -ts], [0.0, 1.0, 0.0], [ts, 0.0, tc]], at);
    let x = m([[1.0, 0.0, 0.0], [0.0, xc, xs], [0.0, -xs, xc]], [0.0; 3]);
    let z = m([[rc, rs, 0.0], [-rs, rc, 0.0], [0.0, 0.0, 1.0]], [0.0; 3]);
    let s = m(
        [
            [scale[0], 0.0, 0.0],
            [0.0, scale[1], 0.0],
            [0.0, 0.0, scale[2]],
        ],
        [0.0; 3],
    );
    y.times(&x).times(&z).times(&s)
}

pub fn moved(by: V3) -> Matrix {
    Matrix::parts(by, [0.0, 0.0, 0.0, 1.0], [1.0; 3])
}

/// The three columns that turn normals, and whether the matrix mirrors.
pub fn normals(m: &Matrix) -> ([V3; 3], bool) {
    let c = [0, 1, 2].map(|i| [m.0[i][0], m.0[i][1], m.0[i][2]]);
    let out = [cross(c[1], c[2]), cross(c[2], c[0]), cross(c[0], c[1])];
    (out, dot(c[0], out[0]) < 0.0)
}

pub fn corners([low, high]: Bounds) -> impl Iterator<Item = V3> {
    (0..8).map(move |i| std::array::from_fn(|k| if i >> k & 1 == 0 { low[k] } else { high[k] }))
}

pub fn grow(bounds: &mut Option<Bounds>, v: V3) {
    let [low, high] = bounds.get_or_insert([v, v]);
    for k in 0..3 {
        low[k] = low[k].min(v[k]);
        high[k] = high[k].max(v[k]);
    }
}

pub fn middle([low, high]: Bounds) -> V3 {
    mul(add(low, high), 0.5)
}

/// Four rows of four numbers times a matrix, as the GPU wants it: by columns.
pub fn clip(rows: [[f64; 4]; 4]) -> [[f32; 4]; 4] {
    std::array::from_fn(|c| std::array::from_fn(|r| rows[r][c] as f32))
}
