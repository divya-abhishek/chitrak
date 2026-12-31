//! Refuses what would take more memory or time than any picture needs.
//! Scenes and drawings may come from strangers.
use std::collections::HashMap;

use chitrak_scene::{Error, Kind, Object, Prop, Value};
use usvg::roxmltree::{Document, Node, NodeId};
use vello_cpu::kurbo::{BezPath, PathEl, Point, Rect};

use crate::Artist;
use crate::eval::Look;
use crate::picture::Problem;

/// The largest number in path data, the same as elsewhere in a scene.
const MOST: f64 = 1e6;
/// More dashes on one line than anybody can see.
const DASHES: f64 = 100_000.0;
/// Things inside things in an SVG file.
const LEVELS: usize = 64;
/// Parts of an SVG file, where every `use` counts as a copy.
const PARTS: u64 = 1_000_000;

fn points(e: PathEl) -> Vec<Point> {
    match e {
        PathEl::MoveTo(a) | PathEl::LineTo(a) => vec![a],
        PathEl::QuadTo(a, b) => vec![a, b],
        PathEl::CurveTo(a, b, c) => vec![a, b, c],
        PathEl::ClosePath => vec![],
    }
}

/// The longer side of the box around all points of a path, also those beside its curves.
pub fn extent(path: &BezPath) -> f64 {
    let mut all = path.iter().flat_map(points);
    let Some(first) = all.next() else { return 0.0 };
    let r = all.fold(Rect::from_points(first, first), |r, p| r.union_pt(p));
    r.width().max(r.height())
}

/// At least the length of a path: along the points that shape its curves.
fn length(path: &BezPath) -> f64 {
    let (mut start, mut at, mut sum) = (Point::ZERO, Point::ZERO, 0.0);
    for e in path.iter() {
        if let PathEl::MoveTo(p) = e {
            (start, at) = (p, p);
            continue;
        }
        let ends = if e == PathEl::ClosePath {
            vec![start]
        } else {
            points(e)
        };
        for p in ends {
            sum += at.distance(p);
            at = p;
        }
    }
    sum
}

/// Whether a line of this length would be cut into too many dashes.
fn too_fine(length: f64, dashes: &[f64]) -> bool {
    let period: f64 = dashes.iter().sum();
    period > 0.0 && length / period * (dashes.len() as f64 / 2.0) > DASHES
}

/// The same for a line in an SVG file.
pub fn dashes(path: &BezPath, dashes: &[f64]) -> Result<(), Problem> {
    if too_fine(length(path), dashes) {
        return Err((
            "has a line with more than 100000 dashes".into(),
            "Make the dashes longer, or draw the line without them".into(),
        ));
    }
    Ok(())
}

impl Artist {
    /// Looks at the paths and dashes of all objects.
    pub(crate) fn limits(&self, objects: &[Object], errors: &mut Vec<Error>) {
        for o in objects.iter().filter(|o| o.kind != Kind::World) {
            self.limits(&o.objects, errors);
            let path = match o.kind {
                Kind::Path => BezPath::from_svg(&o.content).unwrap_or_default(),
                _ => BezPath::new(),
            };
            let far = |p: Point| !(p.x.abs() <= MOST && p.y.abs() <= MOST);
            if path.iter().flat_map(points).any(far) {
                errors.push(Error::new(
                    o.line,
                    "this path has a number above 1000000",
                    "Use smaller numbers, and make the path larger with scale",
                ));
                continue;
            }
            let Some(Value::Pair(dash)) = o.set.get(&Prop::Dash) else {
                continue;
            };
            let dash = dash.map(|d| d.value);
            // Between two times of an animation nothing is longer than at both.
            let moving = [Prop::Size, Prop::Width, Prop::Height];
            let keys = moving.iter().filter_map(|p| o.animate.get(p)).flatten();
            let times = keys.map(|k| k.time.0 as f64 / 1e6).chain([0.0]);
            let zero = chitrak_scene::Moment::of_frame(0, self.scene().fps);
            let longest = times
                .map(|t| {
                    let look = self.look(o, zero.plus(t));
                    line(o, &path, &look)
                })
                .fold(0.0, f64::max);
            if too_fine(longest, &dash) {
                errors.push(Error::new(
                    o.line,
                    "this line would have more than 100000 dashes",
                    "Make the dashes longer, such as dash 24,14",
                ));
            }
        }
    }
}

/// About how long the line around an object is.
fn line(o: &Object, path: &BezPath, look: &Look) -> f64 {
    let size = look.number(Prop::Size, 16.0);
    match o.kind {
        Kind::Path => length(path),
        Kind::Box => look.sides().iter().flatten().sum::<f64>() * 2.0,
        Kind::Circle => size * std::f64::consts::PI,
        // The outline of a complicated letter is about eight times its size.
        Kind::Text => o.content.chars().count() as f64 * size * 8.0,
        _ => 0.0,
    }
}

type Size = (usize, u64);

struct Walk<'a, 'i> {
    ids: HashMap<&'a str, Node<'a, 'i>>,
    /// Levels and parts below a node. `None` while they are being counted.
    known: HashMap<NodeId, Option<Size>>,
}

/// Checks how deep and how large an SVG file becomes when all its references are followed.
pub fn drawing(document: &Document) -> Result<(), Problem> {
    let ids = document
        .descendants()
        .filter_map(|n| Some((n.attribute("id")?, n)))
        .collect();
    let mut walk = Walk {
        ids,
        known: HashMap::new(),
    };
    let (_, parts) = walk.size(document.root_element(), 1)?;
    if parts > PARTS {
        return Err((
            "becomes more than 1000000 parts".into(),
            "Use a simpler drawing, or save it as PNG".into(),
        ));
    }
    Ok(())
}

impl<'a, 'i> Walk<'a, 'i> {
    fn size(&mut self, node: Node<'a, 'i>, level: usize) -> Result<Size, Problem> {
        let deep = || {
            (
                format!("has more than {LEVELS} levels of things inside things"),
                "In your drawing program, ungroup its parts and save it again".to_string(),
            )
        };
        if level > LEVELS {
            return Err(deep());
        }
        match self.known.get(&node.id()) {
            Some(Some((levels, _))) if level + levels > LEVELS => return Err(deep()),
            Some(Some(size)) => return Ok(*size),
            // It contains itself. The SVG library leaves such a part out.
            Some(None) => return Ok((0, 0)),
            None => {}
        }
        self.known.insert(node.id(), None);
        let inside = node.children().filter(Node::is_element);
        let named = node.attributes().flat_map(|a| {
            let link = a.value().trim().strip_prefix('#');
            let link = link.filter(|_| a.name() == "href");
            let urls = a.value().split("url(").skip(1).filter_map(|u| {
                let id = u.split(')').next()?.trim_matches(['"', '\'', ' ']);
                id.strip_prefix('#')
            });
            link.into_iter().chain(urls).collect::<Vec<_>>()
        });
        let named: Vec<_> = named.filter_map(|id| self.ids.get(id).copied()).collect();
        let (mut levels, mut parts) = (0, 1u64);
        for next in inside.chain(named) {
            let (l, p) = self.size(next, level + 1)?;
            levels = levels.max(l + 1);
            parts = parts.saturating_add(p);
        }
        self.known.insert(node.id(), Some((levels, parts)));
        Ok((levels, parts))
    }
}
