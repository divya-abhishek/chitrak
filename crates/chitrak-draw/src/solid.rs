//! Letters as solid bodies: their outlines cut into strips, with a front, a back and sides.
use skrifa::instance::{LocationRef, NormalizedCoord, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, GlyphId, MetadataProvider};
use vello_cpu::kurbo::{self, BezPath, PathEl, Point, Shape, Vec2};

use crate::text::Laid;

/// Triangles that show their front to the outside. The body goes from -0.5 to 0.5 in depth.
#[derive(Default)]
pub struct Solid {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub corners: Vec<u32>,
}

/// Edges that meet at a smaller angle (its cosine) are one round side.
const ROUND: f64 = 0.85;
/// A font may be made to cost time. More parts than this are left as they are.
const MOST: usize = 8192;

struct Pen {
    path: BezPath,
    at: Point,
}

impl Pen {
    fn place(&self, x: f32, y: f32) -> Point {
        Point::new(self.at.x + f64::from(x), self.at.y - f64::from(y))
    }
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to(self.place(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to(self.place(x, y));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.path.quad_to(self.place(a, b), self.place(x, y));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.path
            .curve_to(self.place(a, b), self.place(c, d), self.place(x, y));
    }
    fn close(&mut self) {
        self.path.close_path();
    }
}

/// The outline of every letter, as they lie in the layout.
pub fn outlines(laid: &Laid) -> Vec<BezPath> {
    let mut out = vec![];
    for run in laid.glyph_runs() {
        let r = run.run();
        let data = r.font();
        let Ok(font) = FontRef::from_index(data.data.as_ref(), data.index) else {
            continue;
        };
        let bits = r.normalized_coords().iter();
        let coords: Vec<_> = bits
            .map(|c| NormalizedCoord::from_bits(c.to_bits()))
            .collect();
        let glyphs = font.outline_glyphs();
        for g in run.positioned_glyphs() {
            let mut pen = Pen {
                path: BezPath::new(),
                at: Point::new(g.x.into(), g.y.into()),
            };
            let how = DrawSettings::unhinted(Size::new(r.font_size()), LocationRef::new(&coords));
            if let Some(glyph) = glyphs.get(GlyphId::new(g.id)) {
                // A damaged letter stays empty.
                if glyph.draw(how, &mut pen).is_err() {
                    pen.path = BezPath::new();
                }
            }
            out.push(pen.path);
        }
    }
    out
}

/// The lowest point of all letters, measured downwards.
pub fn lowest(outlines: &[BezPath]) -> Option<f64> {
    let full = outlines.iter().filter(|p| !p.is_empty());
    full.map(|p| p.bounding_box().y1).reduce(f64::max)
}

/// One straight piece of an outline, from its lower to its upper end.
struct Edge {
    ends: [Point; 2],
    /// Across the outline at both ends. Which side is outside is not known yet.
    across: [Vec2; 2],
    /// How the winding number changes from left to right.
    turn: i32,
}

impl Edge {
    /// How far up `y` is, from 0 to 1.
    fn part(&self, y: f64) -> f64 {
        let [a, b] = self.ends;
        if b.y > a.y {
            ((y - a.y) / (b.y - a.y)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    fn x(&self, y: f64) -> f64 {
        let [a, b] = self.ends;
        // Edges that share an end must agree on it exactly.
        match self.part(y) {
            1.0 => b.x,
            part => a.x + (b.x - a.x) * part,
        }
    }

    /// The direction across at some part of the edge, on the same side as `out`.
    fn normal(&self, part: f64, out: Vec2) -> Vec2 {
        let n = self.across[0] * (1.0 - part) + self.across[1] * part;
        let n = if n.dot(out) < 0.0 { -n } else { n };
        if n.dot(out) > 1e-9 {
            n.normalize()
        } else {
            out
        }
    }
}

/// The letters as bodies. `place` turns a point of the layout into metres, y up.
pub fn solid(outlines: &[BezPath], fine: f64, place: impl Fn(Point) -> Point) -> Solid {
    let mut out = Solid::default();
    for path in outlines {
        body(&edges(path, fine, &place), &mut out);
    }
    out
}

fn edges(path: &BezPath, fine: f64, place: &impl Fn(Point) -> Point) -> Vec<Edge> {
    let mut rings: Vec<Vec<Point>> = vec![];
    kurbo::flatten(path, fine, |e| match e {
        PathEl::MoveTo(p) => rings.push(vec![place(p)]),
        PathEl::LineTo(p) => {
            if let Some(ring) = rings.last_mut() {
                ring.push(place(p));
            }
        }
        _ => {}
    });
    let mut out = vec![];
    for mut ring in rings {
        ring.dedup();
        while ring.len() > 1 && ring.first() == ring.last() {
            ring.pop();
        }
        let n = ring.len();
        if n < 3 || ring.iter().any(|p| !p.is_finite()) {
            continue;
        }
        let ways: Vec<Vec2> = (0..n)
            .map(|i| (ring[(i + 1) % n] - ring[i]).normalize())
            .collect();
        for i in 0..n {
            let own = ways[i];
            let smooth = |other: Vec2| {
                if own.dot(other) > ROUND {
                    own + other
                } else {
                    own
                }
            };
            let across = |way: Vec2| Vec2::new(way.y, -way.x).normalize();
            let mut ends = [ring[i], ring[(i + 1) % n]];
            let mut sides = [
                across(smooth(ways[(i + n - 1) % n])),
                across(smooth(ways[(i + 1) % n])),
            ];
            let up = ends[1].y > ends[0].y;
            if !up {
                ends.reverse();
                sides.reverse();
            }
            out.push(Edge {
                ends,
                across: sides,
                turn: if up { 1 } else { -1 },
            });
        }
    }
    out
}

/// Cuts a letter into strips between all heights where its outline bends or
/// crosses itself. Inside is where the winding number is not 0, as in fonts.
fn body(edges: &[Edge], out: &mut Solid) {
    let mut heights: Vec<f64> = edges.iter().flat_map(|e| e.ends.map(|p| p.y)).collect();
    let (Some(low), Some(high)) = (
        heights.iter().copied().reduce(f64::min),
        heights.iter().copied().reduce(f64::max),
    ) else {
        return;
    };
    let tiny = (high - low) * 1e-7;
    crossings(edges, &mut heights);
    heights.sort_by(f64::total_cmp);
    let (level, mut slanted): (Vec<&Edge>, Vec<&Edge>) = edges
        .iter()
        .partition(|e| e.ends[1].y - e.ends[0].y <= tiny);
    slanted.sort_by(|a, b| a.ends[0].y.total_cmp(&b.ends[0].y));

    let mut bands: Vec<Band> = vec![];
    let (mut from, mut next, mut active) = (low, 0, Vec::<&Edge>::new());
    for to in heights {
        if to - from <= tiny {
            continue;
        }
        let middle = (from + to) / 2.0;
        active.retain(|e| e.ends[1].y > middle);
        while next < slanted.len() && slanted[next].ends[0].y < middle {
            if slanted[next].ends[1].y > middle {
                active.push(slanted[next]);
            }
            next += 1;
        }
        active.sort_by(|a, b| a.x(middle).total_cmp(&b.x(middle)));
        let (mut winding, mut left) = (0, None);
        let mut strips = vec![];
        for &e in &active {
            let before = winding;
            winding += e.turn;
            if before == 0 {
                left = Some(e);
            } else if winding == 0
                && let Some(l) = left.take()
            {
                strips.push([l, e]);
            }
        }
        bands.push(Band { from, to, strips });
        from = to;
    }
    // Strips above each other share every corner, so that no gap can open between them.
    let ends = |band: Option<&Band>, top: bool| -> Vec<[f64; 2]> {
        band.map_or(vec![], |b| {
            let y = if top { b.to } else { b.from };
            b.strips.iter().map(|s| s.map(|e| e.x(y))).collect()
        })
    };
    let mut under: Vec<f64> = vec![];
    for i in 0..=bands.len() {
        let below = i.checked_sub(1).and_then(|i| bands.get(i));
        let sides = [ends(below, true), ends(bands.get(i), false)];
        let mut xs: Vec<f64> = sides.iter().flatten().flatten().copied().collect();
        xs.sort_by(f64::total_cmp);
        xs.dedup();
        if let Some(b) = below {
            for [l, r] in &b.strips {
                strip(l, r, b, [&under, &xs], out);
            }
        }
        let y = below.map_or(low, |b| b.to);
        ledges(&sides, &xs, y, tiny, &level, out);
        under = xs;
    }
}

/// What lies between two heights: pairs of edges with the inside between them.
struct Band<'a> {
    from: f64,
    to: f64,
    strips: Vec<[&'a Edge; 2]>,
}

/// The heights where edges cross.
fn crossings(edges: &[Edge], heights: &mut Vec<f64>) {
    let mut order: Vec<&Edge> = edges.iter().take(MOST).collect();
    order.sort_by(|a, b| a.ends[0].y.total_cmp(&b.ends[0].y));
    let mut found = 0;
    for (i, a) in order.iter().enumerate() {
        let u = a.ends[1] - a.ends[0];
        for b in order[i + 1..]
            .iter()
            .take_while(|b| b.ends[0].y < a.ends[1].y)
        {
            let v = b.ends[1] - b.ends[0];
            let area = u.cross(v);
            if area == 0.0 {
                continue;
            }
            let gap = b.ends[0] - a.ends[0];
            let (s, t) = (gap.cross(v) / area, gap.cross(u) / area);
            if s > 0.0 && s < 1.0 && t > 0.0 && t < 1.0 {
                heights.push(a.ends[0].y + u.y * s);
                found += 1;
                if found == MOST {
                    return;
                }
            }
        }
    }
}

/// Front, back and both sides of a strip. `corners` are the places at its lower
/// and upper height where any strip or ledge has a corner.
fn strip(l: &Edge, r: &Edge, band: &Band, corners: [&[f64]; 2], out: &mut Solid) {
    let (from, to) = (band.from, band.to);
    let [a, b, c, d] = [
        Point::new(l.x(from), from),
        Point::new(r.x(from), from),
        Point::new(r.x(to), to),
        Point::new(l.x(to), to),
    ];
    let line = |p: Point, q: Point, xs: &[f64]| -> Vec<Point> {
        let first = xs.partition_point(|x| *x <= p.x);
        let between = xs[first..].iter().take_while(|x| **x < q.x);
        let between = between.map(|x| Point::new(*x, p.y));
        [p].into_iter().chain(between).chain([q]).collect()
    };
    let (low, high) = (line(a, b, corners[0]), line(d, c, corners[1]));
    for z in [0.5, -0.5] {
        let mut face = |t: [Point; 3]| {
            let t = if z > 0.0 { t } else { [t[0], t[2], t[1]] };
            out.triangle(t.map(|p| (p, z, [0.0, 0.0, z * 2.0])));
        };
        low.windows(2).for_each(|p| face([p[0], p[1], d]));
        high.windows(2).for_each(|p| face([b, p[1], p[0]]));
    }
    let side = |e: &Edge, left: bool| {
        let way = e.ends[1] - e.ends[0];
        let face = Vec2::new(way.y, -way.x).normalize();
        let face = if left { -face } else { face };
        [from, to].map(|y| flat(e.normal(e.part(y), face)))
    };
    let [low, high] = side(l, true);
    out.quad([
        (a, -0.5, low),
        (a, 0.5, low),
        (d, 0.5, high),
        (d, -0.5, high),
    ]);
    let [low, high] = side(r, false);
    out.quad([
        (b, 0.5, low),
        (b, -0.5, low),
        (c, -0.5, high),
        (c, 0.5, high),
    ]);
}

fn flat(n: Vec2) -> [f64; 3] {
    [n.x, n.y, 0.0]
}

/// Closes the body at a height where it is wider on one side than on the other.
fn ledges(
    [below, above]: &[Vec<[f64; 2]>; 2],
    xs: &[f64],
    y: f64,
    tiny: f64,
    level: &[&Edge],
    out: &mut Solid,
) {
    for (a, b) in xs.iter().zip(xs.iter().skip(1)) {
        let middle = (a + b) / 2.0;
        let inside = |s: &[[f64; 2]]| s.iter().any(|[l, r]| *l < middle && middle < *r);
        let up = match (inside(below), inside(above)) {
            (true, false) => 1.0,
            (false, true) => -1.0,
            _ => continue,
        };
        // The end of a round part may be level.
        let own = level.iter().find(|e| {
            let [p, q] = e.ends.map(|p| p.x);
            (e.ends[0].y - y).abs() <= tiny * 2.0 && p.min(q) < middle && middle < p.max(q)
        });
        let normal = |x: f64| {
            let face = Vec2::new(0.0, up);
            flat(own.map_or(face, |e| {
                let [p, q] = e.ends.map(|p| p.x);
                e.normal(((x - p) / (q - p)).clamp(0.0, 1.0), face)
            }))
        };
        let (p, q, n, m) = (Point::new(*a, y), Point::new(*b, y), normal(*a), normal(*b));
        let mut quad = [(p, -0.5, n), (q, -0.5, m), (q, 0.5, m), (p, 0.5, n)];
        if up > 0.0 {
            quad.reverse();
        }
        out.quad(quad);
    }
}

impl Solid {
    fn triangle(&mut self, corners: [(Point, f64, [f64; 3]); 3]) {
        for (p, z, n) in corners {
            self.corners.push(self.positions.len() as u32);
            self.positions.push([p.x, p.y, z].map(|v| v as f32));
            self.normals.push(n.map(|v| v as f32));
        }
    }

    fn quad(&mut self, corners: [(Point, f64, [f64; 3]); 4]) {
        let first = self.positions.len() as u32;
        for (p, z, n) in corners {
            self.positions.push([p.x, p.y, z].map(|v| v as f32));
            self.normals.push(n.map(|v| v as f32));
        }
        self.corners.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks that the body is closed, looks outwards, and holds `area`.
    fn holds(path: &str, area: f64) {
        let path = BezPath::from_svg(path).unwrap();
        let s = solid(&[path], 0.0005, |p| Point::new(p.x, -p.y));
        let (mut volume, mut faces) = (0.0, [0.0f64; 3]);
        for t in s.corners.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| s.positions[i as usize].map(f64::from));
            let sub = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|i| a[i] - b[i]);
            let cross = |a: [f64; 3], b: [f64; 3]| {
                [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ]
            };
            let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let face = cross(sub(b, a), sub(c, a));
            volume += dot(a, cross(b, c)) / 6.0;
            (0..3).for_each(|i| faces[i] += face[i]);
            for i in t {
                let n = s.normals[*i as usize].map(f64::from);
                assert!((dot(n, n) - 1.0).abs() < 1e-3, "{n:?}");
                assert!(dot(face, n) >= 0.0, "{face:?} against {n:?}");
            }
        }
        println!("volume {volume:.5}, expected {area:.5}, open by {faces:?}");
        assert!((volume - area).abs() < area * 0.002, "{volume}, not {area}");
        assert!(faces.iter().all(|f| f.abs() < 1e-4), "{faces:?}");
    }

    #[test]
    fn letters_become_closed_bodies() {
        let circle = "a1 1 0 0 1 2 0a1 1 0 0 1 -2 0z";
        let hole = "a.5 .5 0 0 0 1 0a.5 .5 0 0 0 -1 0z";
        let pi = std::f64::consts::PI;
        holds("M0 0h2v3h-2z", 6.0);
        holds("M0 0h3v1h-1v3h-1v-3h-1z", 6.0);
        holds("M0 0L2 0L1 3z", 3.0);
        holds(&format!("M0 0{circle}M.5 0{hole}"), pi * 0.75);
        // Parts that lie over each other count once, as in variable fonts.
        holds("M0 0h3v1h-3zM1 -1h1v3h-1z", 5.0);
        holds(&format!("M0 0{circle}M0 0{circle}"), pi);
        // A bow tie crosses itself.
        holds("M0 0L2 2L2 0L0 2z", 2.0);
    }
}
