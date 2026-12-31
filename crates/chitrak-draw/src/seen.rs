//! Tells where the objects of a frame are, so that a program can judge the picture.
use chitrak_scene::{Kind, Moment, Object, Prop};
use vello_cpu::kurbo::{Affine, BezPath, Point, Rect, Shape};

use crate::eval::Look;
use crate::{Artist, Canvas, Form, solid};

/// Letters of one text that are looked at closely.
const LETTERS: usize = 60;
/// Places across and down each of these letters.
const PLACES: u32 = 9;

/// One visible object, measured in pixels of the canvas.
#[derive(Debug, Clone, PartialEq)]
pub struct Seen {
    /// The same in every frame of one artist.
    pub id: usize,
    pub line: usize,
    pub kind: Kind,
    /// The words of a text, or the name of a file.
    pub content: String,
    /// Left, top, right and bottom. A text has one for each line of letters.
    pub boxes: Vec<[f64; 4]>,
    /// Places inside the letters of a text with a fill, if they were asked for.
    pub points: Vec<[f64; 2]>,
    /// Together with the groups it is in.
    pub opacity: f32,
}

/// What a canvas does besides drawing.
#[derive(Default)]
pub(crate) struct Watch {
    /// Lists the objects instead of drawing them.
    pub found: Option<Vec<Seen>>,
    pub points: bool,
    pub opacity: f32,
    /// Leaves the texts out.
    pub wordless: bool,
}

impl Artist {
    /// Every 2D object that is shown in a frame, in the order in which they are drawn.
    pub fn seen(&self, frame: u32, canvas: &mut Canvas, points: bool) -> Vec<Seen> {
        canvas.watch = Watch {
            found: Some(vec![]),
            points,
            opacity: 1.0,
            wordless: false,
        };
        let time = Moment::of_frame(frame, self.scene.fps);
        let scale = self.scale(canvas);
        for o in self.scene.objects.iter().filter(|o| o.kind != Kind::World) {
            self.object(canvas, o, time, scale);
        }
        canvas.context.reset();
        std::mem::take(&mut canvas.watch).found.unwrap_or_default()
    }

    /// The same as `draw`, without texts. Texts that cut out a group still do.
    pub fn draw_wordless(&self, frame: u32, canvas: &mut Canvas, world: Option<&[u8]>) -> Vec<u8> {
        canvas.watch.wordless = true;
        let picture = self.draw(frame, canvas, world);
        canvas.watch.wordless = false;
        picture
    }
}

impl Watch {
    pub fn add(&mut self, look: &Look, form: &Form, area: Rect, to: Affine, opacity: f32) {
        let Some(found) = &mut self.found else { return };
        let o: &Object = look.object;
        if o.kind == Kind::Group {
            return;
        }
        let (mut boxes, mut points) = (vec![], vec![]);
        if let Form::Text(laid) = form {
            let to = to * Affine::translate(area.origin().to_vec2());
            let mut letters = solid::outlines(laid).into_iter();
            let mut all = vec![];
            for run in laid.glyph_runs() {
                let own = letters.by_ref().take(run.positioned_glyphs().count());
                let own: Vec<BezPath> = own.filter(|p| !p.is_empty()).collect();
                let line = own
                    .iter()
                    .map(|p| p.bounding_box())
                    .reduce(|a, b| a.union(b));
                boxes.extend(line.map(|r| to.transform_rect_bbox(r)));
                all.extend(own);
            }
            let filled = o.set.contains_key(&Prop::Fill) || o.animate.contains_key(&Prop::Fill);
            if self.points && filled {
                points = inside(&all, to);
            }
        }
        if boxes.is_empty() {
            boxes.push(to.transform_rect_bbox(area));
        }
        found.push(Seen {
            id: std::ptr::from_ref(o) as usize,
            line: o.line,
            kind: o.kind,
            content: o.content.clone(),
            boxes: boxes.iter().map(|r| [r.x0, r.y0, r.x1, r.y1]).collect(),
            points,
            opacity: self.opacity * opacity,
        });
    }
}

/// Places inside letters, away from their soft edges where the letters are thick enough.
fn inside(letters: &[BezPath], to: Affine) -> Vec<[f64; 2]> {
    let (mut deep, mut near) = (vec![], vec![]);
    for path in letters.iter().step_by(letters.len() / LETTERS + 1) {
        let path = to * path;
        let r = path.bounding_box();
        for i in 0..PLACES * PLACES {
            let part = |n: u32| (f64::from(n) + 0.5) / f64::from(PLACES);
            let p = Point::new(
                r.x0 + r.width() * part(i % PLACES),
                r.y0 + r.height() * part(i / PLACES),
            );
            // The middle of the pixel is what gets compared.
            let p = Point::new(p.x.floor() + 0.5, p.y.floor() + 0.5);
            if path.winding(p) == 0 {
                continue;
            }
            near.push([p.x, p.y]);
            let around = [(-0.7, -0.7), (0.7, -0.7), (-0.7, 0.7), (0.7, 0.7)];
            if around.iter().all(|d| path.winding(p + *d) != 0) {
                deep.push([p.x, p.y]);
            }
        }
    }
    if deep.is_empty() { near } else { deep }
}
