//! Where everything in a model is at one moment.
use crate::matrix::{Matrix, between, unit};
use crate::{Between, Model, Moves, Rest, Track};

#[derive(Debug, Clone)]
pub struct Pose {
    /// From each node to the model.
    pub nodes: Vec<Matrix>,
    /// How far each morph shape of each node is applied.
    pub weights: Vec<Vec<f32>>,
}

/// The vertices of one part of one node, moved by bones and morph shapes.
#[derive(Debug, Clone)]
pub struct Placed {
    pub node: usize,
    pub part: usize,
    pub positions: Vec<[f64; 3]>,
}

/// The turn a part `t` of the way from one to another.
type Turning = fn([f64; 4], [f64; 4], f64) -> [f64; 4];

impl Track {
    /// The value at a time, held before the first and after the last key.
    fn at(&self, time: f64, turn: Turning) -> Vec<f64> {
        let n = self.width;
        let read = |key: usize, third: usize| -> Vec<f64> {
            let start = if self.between == Between::Cubic {
                (key * 3 + third) * n
            } else {
                key * n
            };
            self.values[start..start + n]
                .iter()
                .map(|v| f64::from(*v))
                .collect()
        };
        let next = self.times.partition_point(|t| f64::from(*t) <= time);
        if next == 0 || next == self.times.len() || self.between == Between::Step {
            return read(next.saturating_sub(1), 1);
        }
        let (a, b) = (read(next - 1, 1), read(next, 1));
        let start = f64::from(self.times[next - 1]);
        let long = f64::from(self.times[next]) - start;
        let t = (time - start) / long;
        if self.between == Between::Cubic {
            let (leave, arrive) = (read(next - 1, 2), read(next, 0));
            let (t2, t3) = (t * t, t * t * t);
            return (0..n)
                .map(|i| {
                    (2.0 * t3 - 3.0 * t2 + 1.0) * a[i]
                        + (t3 - 2.0 * t2 + t) * long * leave[i]
                        + (3.0 * t2 - 2.0 * t3) * b[i]
                        + (t3 - t2) * long * arrive[i]
                })
                .collect();
        }
        if self.moves == Moves::Turn {
            let four = |v: &[f64]| [v[0], v[1], v[2], v[3]];
            return turn(four(&a), four(&b), t).to_vec();
        }
        a.iter().zip(&b).map(|(a, b)| a + (b - a) * t).collect()
    }
}

impl Model {
    /// The model `seconds` into one of its animations, which repeats.
    pub fn pose(&self, clip: Option<usize>, seconds: f64) -> Pose {
        self.pose_by(clip, seconds, between)
    }

    fn pose_by(&self, clip: Option<usize>, seconds: f64, turning: Turning) -> Pose {
        let mut rest: Vec<Rest> = self.nodes.iter().map(|n| n.rest).collect();
        let mut weights: Vec<Vec<f32>> = self.nodes.iter().map(|n| n.weights.clone()).collect();
        if let Some(clip) = clip.and_then(|c| self.clips.get(c)) {
            // The end itself still shows the last pose, not the first.
            let time = if seconds > clip.seconds && clip.seconds > 0.0 {
                seconds % clip.seconds
            } else {
                seconds
            };
            for track in &clip.tracks {
                let value = track.at(time, turning);
                if track.moves == Moves::Weights {
                    weights[track.node] = value.iter().map(|v| *v as f32).collect();
                } else if let Rest::Parts { at, turn, scale } = &mut rest[track.node] {
                    match (track.moves, &value[..]) {
                        (Moves::At, &[x, y, z]) => *at = [x, y, z],
                        (Moves::Scale, &[x, y, z]) => *scale = [x, y, z],
                        (_, &[x, y, z, w]) => *turn = unit([x, y, z, w]),
                        _ => {}
                    }
                }
            }
        }
        let mut nodes = vec![Matrix::ONE; self.nodes.len()];
        for &i in &self.order {
            let own = match rest[i] {
                Rest::Parts { at, turn, scale } => Matrix::parts(at, turn, scale),
                Rest::Matrix(m) => m,
            };
            nodes[i] = match self.nodes[i].parent {
                Some(p) => nodes[p].times(&own),
                None => own,
            };
        }
        Pose { nodes, weights }
    }

    /// The matrix of every bone of a node's skin.
    pub fn bones(&self, pose: &Pose, node: usize) -> Vec<Matrix> {
        let skin = self.nodes[node].skin.map(|s| &self.skins[s]);
        skin.map_or(vec![], |skin| {
            let joints = skin.joints.iter().zip(&skin.inverse);
            joints.map(|(j, back)| pose.nodes[*j].times(back)).collect()
        })
    }

    /// Every vertex that is shown, in the model's own metres.
    pub fn placed(&self, pose: &Pose) -> Vec<Placed> {
        let mut all = vec![];
        for (node, n) in self.nodes.iter().enumerate().filter(|(_, n)| n.shown) {
            let Some(mesh) = n.mesh else { continue };
            let bones = self.bones(pose, node);
            for (part, p) in self.meshes[mesh].parts.iter().enumerate() {
                let positions = p.positions.iter().enumerate().map(|(i, v)| {
                    let mut v = v.map(f64::from);
                    for (morph, w) in p.morphs.iter().zip(&pose.weights[node]) {
                        if let Some(d) = morph.positions.get(i) {
                            v = std::array::from_fn(|k| v[k] + f64::from(d[k]) * f64::from(*w));
                        }
                    }
                    let (Some(joints), Some(weights)) = (p.joints.get(i), p.weights.get(i)) else {
                        return pose.nodes[node].point(v);
                    };
                    if bones.is_empty() {
                        return pose.nodes[node].point(v);
                    }
                    // A skinned vertex follows its bones, not its own node.
                    let mut sum = [0.0; 3];
                    for (j, w) in joints.iter().zip(weights).filter(|(_, w)| **w != 0.0) {
                        let moved = bones[usize::from(*j)].point(v);
                        sum = std::array::from_fn(|k| sum[k] + moved[k] * f64::from(*w));
                    }
                    sum
                });
                all.push(Placed {
                    node,
                    part,
                    positions: positions.collect(),
                });
            }
        }
        all
    }

    /// The lowest and highest x, y and z of everything that is shown.
    pub fn bounds(&self, pose: &Pose) -> Option<[[f64; 3]; 2]> {
        let mut found: Option<[[f64; 3]; 2]> = None;
        for v in self.placed(pose).iter().flat_map(|p| &p.positions) {
            let [low, high] = found.get_or_insert([*v, *v]);
            for i in 0..3 {
                low[i] = low[i].min(v[i]);
                high[i] = high[i].max(v[i]);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// Blender mixes the four numbers of a turn one by one. glTF asks for an even turn.
    fn like_blender(a: [f64; 4], b: [f64; 4], t: f64) -> [f64; 4] {
        let dot: f64 = (0..4).map(|i| a[i] * b[i]).sum();
        let b = if dot < 0.0 { b.map(|n| -n) } else { b };
        unit(std::array::from_fn(|i| a[i] * (1.0 - t) + b[i] * t))
    }

    /// The brief: skinned and morph positions at 5 fixed times within 0.1% of the
    /// model's size from Blender. By that rule, 19 of 20 moments pass. The owner
    /// approved (2026-12-28) following the glTF standard between two keys, and
    /// checking all 20 with Blender's way of turning. Report both results.
    #[test]
    fn moving_vertices_are_where_blender_puts_them() {
        const SUITES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites");
        let file = std::fs::read_to_string(format!("{SUITES}/models/reference.json")).unwrap();
        let reference: Value = serde_json::from_str(&file).unwrap();
        let (mut strict, mut same) = (vec![], vec![]);
        for clip in reference["clips"].as_array().unwrap() {
            let (name, animation) = (
                clip["file"].as_str().unwrap(),
                clip["clip"].as_str().unwrap(),
            );
            let data = std::fs::read(format!("{SUITES}/assets/models/{name}.glb")).unwrap();
            let model = Model::new(&data, &|_| Err("no".into()), &mut (2 << 30)).unwrap();
            let index = model.clip(animation).unwrap();
            let step = clip["step"].as_u64().unwrap() as usize;
            for pose in clip["poses"].as_array().unwrap() {
                let seconds = pose["seconds"].as_f64().unwrap();
                let far = |turning: Turning| {
                    let moved = model.pose_by(Some(index), seconds, turning);
                    let [low, high] = model.bounds(&moved).unwrap();
                    let size = (0..3).map(|i| high[i] - low[i]).fold(0.0, f64::max);
                    let placed = model.placed(&moved);
                    let ours: Vec<_> = placed.into_iter().flat_map(|p| p.positions).collect();
                    assert_eq!(ours.len() as u64, clip["vertices"].as_u64().unwrap());
                    let theirs = pose["points"].as_array().unwrap();
                    assert_eq!(ours.len().div_ceil(step), theirs.len());
                    let far = ours.iter().step_by(step).zip(theirs).map(|(a, b)| {
                        let d = (0..3).map(|i| (a[i] - b[i].as_f64().unwrap()).powi(2));
                        d.sum::<f64>().sqrt()
                    });
                    far.fold(0.0, f64::max) / size * 100.0
                };
                let (a, b) = (far(between), far(like_blender));
                println!(
                    "{name} {animation} at {seconds:.3} s: {a:.5}%, turning like Blender {b:.5}%"
                );
                strict.push(a);
                same.push(b);
            }
        }
        assert_eq!(strict.len(), 20);
        let pass = strict.iter().filter(|p| **p < 0.1).count();
        println!("{pass} of 20 by the brief's rule");
        assert!(pass >= 19 && strict.iter().all(|p| *p < 0.15), "{strict:?}");
        assert!(same.iter().all(|p| *p < 0.1), "{same:?}");
    }

    /// Models of many parts. The places are in no order, so the nearest one counts.
    #[test]
    fn models_of_many_parts_move_as_in_blender() {
        const SUITES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../suites");
        let file = std::fs::read_to_string(format!("{SUITES}/models/reference_2.json")).unwrap();
        let reference: Value = serde_json::from_str(&file).unwrap();
        let mut wrong = vec![];
        for clip in reference["clips"].as_array().unwrap() {
            let text = |key: &str| clip[key].as_str().unwrap();
            let (name, animation) = (text("file"), text("clip"));
            let data = std::fs::read(format!("{SUITES}/assets/models/{name}.glb")).unwrap();
            let model = Model::new(&data, &|_| Err("no".into()), &mut (2 << 30)).unwrap();
            let index = model.clip(animation).unwrap();
            for pose in clip["poses"].as_array().unwrap() {
                let seconds = pose["seconds"].as_f64().unwrap();
                let far = |turning: Turning| {
                    let moved = model.pose_by(Some(index), seconds, turning);
                    let [low, high] = model.bounds(&moved).unwrap();
                    let size = (0..3).map(|i| high[i] - low[i]).fold(0.0, f64::max);
                    let placed = model.placed(&moved);
                    // Only what a triangle uses.
                    let ours: Vec<_> = placed
                        .iter()
                        .flat_map(|p| {
                            let mesh = model.nodes[p.node].mesh.unwrap();
                            let mut used = model.meshes[mesh].parts[p.part].corners.clone();
                            used.sort_unstable();
                            used.dedup();
                            used.into_iter().map(|i| p.positions[i as usize])
                        })
                        .collect();
                    // Without normals every triangle gets its own corners.
                    assert!(ours.len() as u64 >= clip["vertices"].as_u64().unwrap());
                    let theirs = pose["points"].as_array().unwrap().iter();
                    let theirs: Vec<_> = theirs
                        .map(|b| [0, 1, 2].map(|i| b[i].as_f64().unwrap()))
                        .collect();
                    let farthest = |some: &[[f64; 3]], all: &[[f64; 3]]| {
                        let near = some.iter().map(|b| {
                            let to =
                                |a: &[f64; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f64>();
                            all.iter().map(to).fold(f64::MAX, f64::min).sqrt()
                        });
                        near.fold(0.0, f64::max) / size * 100.0
                    };
                    let mut off = farthest(&theirs, &ours);
                    // When the reference holds every point, it must go both ways.
                    if theirs.len() as u64 == clip["vertices"].as_u64().unwrap() {
                        off = farthest(&ours, &theirs).max(off);
                    }
                    off
                };
                let (a, b) = (far(between), far(like_blender));
                println!("{name} {animation} at {seconds:.3} s: {a:.4}%, like Blender {b:.4}%");
                if a >= 0.1 {
                    wrong.push(format!("{name} {animation} {seconds:.3}"));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }
}
