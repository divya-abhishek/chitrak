//! Boxes, spheres and floors of size 1 around the zero point.
use chitrak_model::Part;

pub fn cube() -> Part {
    let mut p = Part::default();
    for axis in 0..3 {
        for side in [-1.0f32, 1.0] {
            let first = p.positions.len() as u32;
            for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                let mut at = [0.0; 3];
                at[axis] = side / 2.0;
                at[(axis + 1) % 3] = a * side;
                at[(axis + 2) % 3] = b;
                let mut normal = [0.0; 3];
                normal[axis] = side;
                p.positions.push(at);
                p.normals.push(normal);
            }
            p.corners.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
        }
    }
    p
}

pub fn sphere() -> Part {
    const ROUND: u32 = 192;
    const TALL: u32 = 96;
    let mut p = Part::default();
    for y in 0..=TALL {
        let (ring, up) = (f64::from(y) / f64::from(TALL) * std::f64::consts::PI).sin_cos();
        for x in 0..=ROUND {
            let (s, c) =
                (f64::from(x % ROUND) / f64::from(ROUND) * std::f64::consts::TAU).sin_cos();
            let n = [(ring * s) as f32, up as f32, (ring * c) as f32];
            p.positions.push(n.map(|v| v / 2.0));
            p.normals.push(n);
        }
    }
    for y in 0..TALL {
        for x in 0..ROUND {
            let a = y * (ROUND + 1) + x;
            let b = a + ROUND + 1;
            if y > 0 {
                p.corners.extend([a, b + 1, a + 1]);
            }
            if y < TALL - 1 {
                p.corners.extend([a, b, b + 1]);
            }
        }
    }
    p
}

pub fn floor() -> Part {
    Part {
        positions: vec![
            [-0.5, 0.0, 0.5],
            [0.5, 0.0, 0.5],
            [0.5, 0.0, -0.5],
            [-0.5, 0.0, -0.5],
        ],
        normals: vec![[0.0, 1.0, 0.0]; 4],
        corners: vec![0, 1, 2, 0, 2, 3],
        ..Part::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_triangle_shows_its_front_to_the_outside() {
        for p in [cube(), sphere(), floor()] {
            for t in p.corners.as_chunks::<3>().0 {
                let [a, b, c] = t.map(|i| p.positions[i as usize].map(f64::from));
                let (u, v) = (crate::space::sub(b, a), crate::space::sub(c, a));
                let face = crate::space::cross(u, v);
                let n = p.normals[t[0] as usize].map(f64::from);
                assert!(crate::space::dot(face, n) > 0.0, "{a:?} {b:?} {c:?}");
            }
        }
    }
}
