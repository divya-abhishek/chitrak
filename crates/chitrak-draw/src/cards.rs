//! Texts and pictures that stand in a 3D world: drawn flat, for the world to place.
use std::collections::HashMap;

use chitrak_scene::{Color, Error, Kind, Length, Moment, Object, Paint, Prop, Scene, Time, Value};
use vello_cpu::kurbo::{Affine, BezPath, Point, Rect};
use vello_cpu::peniko::ImageAlphaType;
use vello_cpu::{Pixmap, RenderContext, Resources};

use crate::picture::Picture;
use crate::solid::{self, Solid};
use crate::text::Texts;
use crate::{Artist, Canvas, Form, Load, blur};

/// The 2D part draws in pixels. This many of them are a metre, before the size of the card is known.
const METRE: f64 = 1000.0;

/// A drawing with where it is around the zero point of its object.
pub struct Card {
    /// Left, bottom, right and top in metres.
    pub edges: [f64; 4],
    pub size: [u32; 2],
    /// Red, green, blue and opacity. The light of a pixel is multiplied with its
    /// opacity before it is written as sRGB, so that a GPU mixes pixels right.
    pub pixels: Vec<u8>,
}

/// The texts and images of a world with their files.
pub struct Cards {
    artist: Artist,
    texts: Texts,
    /// The lowest point of the letters of each text, and for which look.
    lowest: HashMap<usize, (Vec<u64>, f64)>,
}

impl Cards {
    /// `objects` are texts and images of a world. Later calls use their place in this list.
    pub fn new(objects: &[&Object], load: Load, room: &mut u64) -> Result<Cards, Vec<Error>> {
        let scene = Scene {
            size: [METRE as u32; 2],
            fps: [1, 1],
            length: Time(1),
            background: Color([0; 4]),
            objects: objects.iter().map(|o| flat(o)).collect(),
        };
        let artist = Artist::with_room(scene, load, room)?;
        let texts = Texts::new(&artist.fonts);
        let mut cards = Cards {
            artist,
            texts,
            lowest: HashMap::new(),
        };
        let mut errors = vec![];
        for (i, o) in objects.iter().enumerate().filter(|(_, o)| is_solid(o)) {
            let shapes = cards.outlines(i, Moment::of_frame(0, [1, 1]));
            let empty = shapes.is_some_and(|(s, _)| s.iter().all(BezPath::is_empty));
            if empty && !o.content.trim().is_empty() {
                errors.push(Error::new(
                    o.line,
                    "the font of this text has no outlines, so its letters cannot be solid",
                    "Remove depth to make the text flat, or use another font",
                ));
            }
        }
        if errors.is_empty() {
            Ok(cards)
        } else {
            Err(errors)
        }
    }

    /// The same at two moments when the drawing is the same.
    pub fn key(&self, i: usize, time: Moment) -> Vec<u64> {
        let o = &self.artist.scene.objects[i];
        let look = self.artist.look(o, time);
        let values = o.animate.keys().filter_map(|p| look.get(*p));
        values.flatten().map(f64::to_bits).collect()
    }

    /// Left, bottom, right and top of the lines of a text, or of an image, in metres.
    pub fn area(&mut self, i: usize, time: Moment) -> Option<[f64; 4]> {
        let Cards { artist, texts, .. } = self;
        formed(artist, texts, i, time, |_, area| metres(area))
    }

    /// The height of the lowest point of the letters, or of an image, in metres.
    pub fn bottom(&mut self, i: usize, time: Moment) -> Option<f64> {
        let key = self.key(i, time);
        if let Some((_, y)) = self.lowest.get(&i).filter(|(k, _)| *k == key) {
            return Some(*y);
        }
        let own = self
            .outlines(i, time)
            .and_then(|(shapes, corner)| Some(-(solid::lowest(&shapes)? + corner.y) / METRE));
        let y = own.or_else(|| Some(self.area(i, time)?[1]))?;
        self.lowest.insert(i, (key, y));
        Some(y)
    }

    /// The letters of a text as a body, in metres.
    pub fn solid(&mut self, i: usize, time: Moment) -> Option<Solid> {
        let (shapes, corner) = self.outlines(i, time)?;
        let look = self.artist.look(&self.artist.scene.objects[i], time);
        // Finer than a pixel for a letter that fills the picture.
        let fine = look.number(Prop::Size, 0.0) / 5000.0;
        let place = |p: Point| Point::new((p.x + corner.x) / METRE, -(p.y + corner.y) / METRE);
        let body = (fine > 0.0).then(|| solid::solid(&shapes, fine, place))?;
        (!body.corners.is_empty()).then_some(body)
    }

    /// The outlines of a text, and where the corner of its lines is.
    fn outlines(&mut self, i: usize, time: Moment) -> Option<(Vec<BezPath>, Point)> {
        let Cards { artist, texts, .. } = self;
        formed(artist, texts, i, time, |form, area| match form {
            Form::Text(laid) => Some((solid::outlines(laid), area.origin())),
            _ => None,
        })?
    }

    /// The drawing, with at most `most` pixels on its longer side. `None` if there is nothing to see.
    pub fn draw(&mut self, i: usize, time: Moment, most: u32) -> Option<Card> {
        let most = f64::from(most);
        let Cards { artist, texts, .. } = self;
        let look = artist.look(&artist.scene.objects[i], time);
        let blurred = look.number(Prop::Blur, 0.0) * blur::REACH;
        let (area, own) = formed(artist, texts, i, time, |form, area| {
            let own = match form {
                // More pixels than the photo has would show nothing more.
                Form::Picture(p @ Picture::Photo(_)) => {
                    let [w, h] = p.size();
                    Some((area.width() / w).max(area.height() / h))
                }
                Form::Picture(Picture::Drawing(_)) => Some(0.0),
                _ => None,
            };
            let past = if own.is_some() { 0.0 } else { blurred + 1.0 };
            (form.reach(&look, area).inflate(past, past), own)
        })?;
        let long = |r: Rect| r.width().max(r.height());
        if !(area.width() > 0.0 && area.height() > 0.0 && long(area).is_finite()) {
            return None;
        }
        let (area, step) = match own {
            Some(step) => (area, step.max(long(area) / most)),
            None => {
                // A small drawing shows which part has something in it.
                let step = long(area) / 256.0;
                let (small, [w, h]) = self.pixels(i, time, area, step);
                let mut found: Option<Rect> = None;
                for (n, _) in small.chunks(4).enumerate().filter(|(_, p)| p[3] > 0) {
                    let (x, y) = ((n % w) as f64, (n / w) as f64);
                    let pixel = Rect::new(x - 1.0, y - 1.0, x + 2.0, y + 2.0);
                    found = Some(found.map_or(pixel, |f| f.union(pixel)));
                }
                let part = [area.width() / w as f64, area.height() / h as f64];
                let found = found?;
                let area = Rect::new(
                    area.x0 + found.x0 * part[0],
                    area.y0 + found.y0 * part[1],
                    area.x0 + found.x1 * part[0],
                    area.y0 + found.y1 * part[1],
                );
                (area, long(area) / most)
            }
        };
        let (mut pixels, size) = self.pixels(i, time, area, step);
        multiply(&mut pixels);
        Some(Card {
            edges: metres(area),
            size: size.map(|s| s as u32),
            pixels,
        })
    }

    /// Draws `area` with pixels that are about `step` wide.
    fn pixels(&mut self, i: usize, time: Moment, area: Rect, step: f64) -> (Vec<u8>, [usize; 2]) {
        let side = |l: f64| (l / step).round().clamp(1.0, 16_384.0) as u16;
        let [w, h] = [side(area.width()), side(area.height())];
        let mut canvas = Canvas {
            context: RenderContext::new(w, h),
            resources: Resources::new(),
            texts: std::mem::take(&mut self.texts),
            watch: Default::default(),
        };
        let place =
            Affine::scale_non_uniform(f64::from(w) / area.width(), f64::from(h) / area.height())
                * Affine::translate(-area.origin().to_vec2());
        let o = &self.artist.scene.objects[i];
        self.artist.object(&mut canvas, o, time, place);
        canvas.context.flush();
        let mut pixels = Pixmap::new(w, h);
        canvas.context.render(&mut pixels, &mut canvas.resources);
        self.texts = canvas.texts;
        (
            pixels.take_rgba8(ImageAlphaType::Alpha),
            [w.into(), h.into()],
        )
    }
}

fn formed<T>(
    artist: &Artist,
    texts: &mut Texts,
    i: usize,
    time: Moment,
    then: impl FnOnce(&Form, Rect) -> T,
) -> Option<T> {
    let look = artist.look(&artist.scene.objects[i], time);
    let laid = texts.lay(&look);
    let form = match &laid {
        Some(laid) => Form::Text(laid),
        None => Form::Picture(artist.pictures.get(&look.object.content)?),
    };
    let area = form.area(&look);
    Some(then(&form, area))
}

fn metres(r: Rect) -> [f64; 4] {
    [r.x0, -r.y1, r.x1, -r.y0].map(|v| v / METRE)
}

/// Multiplies the light of each pixel with its opacity.
fn multiply(pixels: &mut [u8]) {
    const FINE: usize = 4096;
    let light: Vec<f32> = (0..256)
        .map(|i| {
            let c = i as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
        .collect();
    let code: Vec<u8> = (0..=FINE)
        .map(|i| {
            let l = i as f32 / FINE as f32;
            let c = if l <= 0.003_130_8 {
                l * 12.92
            } else {
                1.055 * l.powf(1.0 / 2.4) - 0.055
            };
            (c * 255.0).round() as u8
        })
        .collect();
    for p in pixels.as_chunks_mut::<4>().0 {
        if p[3] < 255 {
            let opacity = f32::from(p[3]) / 255.0;
            for c in &mut p[..3] {
                *c = code[(light[usize::from(*c)] * opacity * FINE as f32).round() as usize];
            }
        }
    }
}

/// Whether an object of a world is a text with depth.
pub fn is_solid(o: &Object) -> bool {
    o.kind == Kind::Text3
        && (o.set.contains_key(&Prop::Depth) || o.animate.contains_key(&Prop::Depth))
}

/// The same object for the 2D part: in pixels, around the zero point, without its place in the world.
fn flat(o: &Object) -> Object {
    use Prop::*;
    // The world paints a solid text itself.
    let painted = !is_solid(o);
    let look = |p: &Prop| {
        if *p == Fill && !painted {
            return false;
        }
        matches!(
            p,
            Size | Font
                | Weight
                | Wrap
                | Align
                | Line
                | Spacing
                | Fill
                | Stroke
                | Dash
                | Cap
                | Join
                | Shadow
                | Blur
        )
    };
    let mut out = Object {
        kind: if o.kind == Kind::Text3 {
            Kind::Text
        } else {
            Kind::Image
        },
        content: o.content.clone(),
        name: None,
        mask: false,
        set: Default::default(),
        animate: Default::default(),
        objects: vec![],
        line: o.line,
    };
    for (p, v) in o.set.iter().filter(|(p, _)| look(p)) {
        out.set.insert(*p, enlarged(*p, v));
    }
    for (p, keys) in o.animate.iter().filter(|(p, _)| look(p)) {
        let mut keys = keys.clone();
        keys.iter_mut()
            .for_each(|k| k.value = enlarged(*p, &k.value));
        out.animate.insert(*p, keys);
    }
    out.set.insert(Anchor, Value::Word("center"));
    out
}

fn enlarged(p: Prop, v: &Value) -> Value {
    let long = |l: Length| Length {
        value: if l.percent { l.value } else { l.value * METRE },
        ..l
    };
    match v {
        Value::Number(n) if matches!(p, Prop::Size | Prop::Wrap | Prop::Spacing | Prop::Blur) => {
            Value::Number(n * METRE)
        }
        Value::Dims(d) => Value::Dims(d.map(long)),
        Value::Pair(d) => Value::Pair(d.map(long)),
        Value::Stroke(c, w) => Value::Stroke(*c, w * METRE),
        Value::Shadow(d, soft, c) => Value::Shadow(d.map(long), soft * METRE, *c),
        Value::Paint(Paint::Line(ends, stops)) => {
            Value::Paint(Paint::Line(ends.map(|e| e.map(long)), stops.clone()))
        }
        v => v.clone(),
    }
}
