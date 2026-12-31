//! Draws the 2D objects of a scene at any frame.
//!
//! A frame depends only on the scene and the frame number, so frames can be
//! drawn in any order and on any number of threads.
#![forbid(unsafe_code)]

mod blur;
mod cards;
mod eval;
mod limits;
mod picture;
mod seen;
mod solid;
mod text;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub use cards::{Card, Cards, is_solid};
use chitrak_scene::{Color, Error, Kind, Moment, Object, Paint, Prop, Scene, Stop, Value};
use eval::Look;
use picture::Picture;
pub use picture::{picture_size, pixels, svg_size};
pub use seen::Seen;
pub use solid::Solid;
use text::{Font, Laid, Texts};
pub use text::{FontFacts, font_facts};
use vello_cpu::color::HueDirection;
use vello_cpu::kurbo::{
    self, Affine, BezPath, Cap, Circle, Join, Point, Rect, RoundedRect, Shape, Stroke, Vec2,
};
use vello_cpu::peniko::color::{AlphaColor, Srgb};
use vello_cpu::peniko::{
    BlendMode, Brush, ColorStop, Compose, Gradient, ImageAlphaType, InterpolationAlphaSpace, Mix,
};
use vello_cpu::peniko::{ImageBrush, ImageQuality, ImageSampler};
use vello_cpu::{Glyph, ImageSource, PaintType, Pixmap, RenderContext, Resources};

/// Decoded pictures of one scene may use 2 GB.
const ROOM: u64 = 2 << 30;
/// Finer than a tenth of a pixel, so circles stay round.
const FINE: f64 = 0.05;

/// Reads a file that the scene names.
pub type Load<'a> = &'a dyn Fn(&str) -> Result<Vec<u8>, String>;

/// A scene with all its files loaded, ready to draw.
pub struct Artist {
    scene: Scene,
    fonts: HashMap<String, Font>,
    pictures: HashMap<String, Picture>,
}

/// Memory for drawing, one per thread.
pub struct Canvas {
    context: RenderContext,
    resources: Resources,
    texts: Texts,
    watch: seen::Watch,
}

impl Artist {
    /// Loads every font and picture, and checks that the fonts have every letter.
    pub fn new(scene: Scene, load: Load) -> Result<Artist, Vec<Error>> {
        Artist::with_room(scene, load, &mut ROOM.clone())
    }

    /// `room` is how many bytes of pixels may still be decoded.
    fn with_room(scene: Scene, load: Load, room: &mut u64) -> Result<Artist, Vec<Error>> {
        let mut artist = Artist {
            scene,
            fonts: HashMap::new(),
            pictures: HashMap::new(),
        };
        let mut errors = vec![];
        let objects = std::mem::take(&mut artist.scene.objects);
        artist.prepare(&objects, load, room, &mut HashSet::new(), &mut errors);
        let mut texts = Texts::new(&artist.fonts);
        artist.letters(&objects, &mut texts, &mut errors);
        artist.limits(&objects, &mut errors);
        artist.scene.objects = objects;
        errors.sort_by_key(|e| e.line);
        if errors.is_empty() {
            Ok(artist)
        } else {
            Err(errors)
        }
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Every frame whose time is before the scene's length.
    pub fn frames(&self) -> u32 {
        let [top, bottom] = self.scene.fps.map(i64::from);
        let second = bottom * 1_000_000;
        ((self.scene.length.0 * top + second - 1) / second) as u32
    }

    pub fn canvas(&self) -> Canvas {
        self.canvas_at(self.scene.size)
    }

    /// A canvas that shows the whole scene larger or smaller. Sides may be up to `MAX_SIDE`.
    pub fn canvas_at(&self, size: [u32; 2]) -> Canvas {
        let [w, h] = size.map(|s| f64::from(s).min(chitrak_scene::MAX_SIDE) as u16);
        Canvas {
            context: RenderContext::new(w, h),
            resources: Resources::new(),
            texts: Texts::new(&self.fonts),
            watch: seen::Watch::default(),
        }
    }

    /// From the scene to the pixels of a canvas.
    fn scale(&self, canvas: &Canvas) -> Affine {
        Affine::scale_non_uniform(
            f64::from(canvas.context.width()) / f64::from(self.scene.size[0]),
            f64::from(canvas.context.height()) / f64::from(self.scene.size[1]),
        )
    }

    /// The frame as red, green, blue and opacity, 8 bits each, not premultiplied.
    ///
    /// `world` is the 3D picture of this frame in the size of the canvas,
    /// premultiplied. Scenes without 3D need none.
    pub fn draw(&self, frame: u32, canvas: &mut Canvas, world: Option<&[u8]>) -> Vec<u8> {
        let [w, h] = [canvas.context.width(), canvas.context.height()];
        let scale = self.scale(canvas);
        let c = &mut canvas.context;
        c.reset();
        c.set_paint(Brush::Solid(solid(self.scene.background)));
        c.fill_rect(&Rect::new(0.0, 0.0, w.into(), h.into()));
        let time = Moment::of_frame(frame, self.scene.fps);
        for o in &self.scene.objects {
            if o.kind == Kind::World {
                self.world(canvas, o, time, world);
            } else {
                self.object(canvas, o, time, scale);
            }
        }
        canvas.context.flush();
        let mut pixels = Pixmap::new(w, h);
        canvas.context.render(&mut pixels, &mut canvas.resources);
        pixels.take_rgba8(ImageAlphaType::Alpha)
    }

    /// Whether anything 3D can be seen in this frame.
    pub fn shows_world(&self, frame: u32) -> bool {
        let time = Moment::of_frame(frame, self.scene.fps);
        let mut worlds = self.scene.objects.iter().filter(|o| o.kind == Kind::World);
        worlds.any(|o| {
            shown(o, time).is_some_and(|t| self.look(o, t).number(Prop::Opacity, 1.0) > 0.0)
        })
    }

    /// Lays the finished 3D picture over what is already drawn, pixel on pixel.
    fn world(&self, canvas: &mut Canvas, o: &Object, time: Moment, picture: Option<&[u8]>) {
        let [w, h] = [canvas.context.width(), canvas.context.height()];
        let mut photo = Pixmap::new(w, h);
        let Some(picture) = picture.filter(|p| p.len() == photo.data_as_u8_slice().len()) else {
            return;
        };
        let Some(time) = shown(o, time) else { return };
        let opacity = self.look(o, time).number(Prop::Opacity, 1.0) as f32;
        photo.data_as_u8_slice_mut().copy_from_slice(picture);
        let c = &mut canvas.context;
        c.push_layer(None, None, Some(opacity), None, None);
        c.set_transform(Affine::IDENTITY);
        c.set_paint(ImageBrush {
            image: ImageSource::Pixmap(Arc::new(photo)),
            sampler: ImageSampler::new().with_quality(ImageQuality::Low),
        });
        c.fill_rect(&Rect::new(0.0, 0.0, w.into(), h.into()));
        c.pop_layer();
    }

    fn prepare(
        &mut self,
        objects: &[Object],
        load: Load,
        room: &mut u64,
        failed: &mut HashSet<String>,
        errors: &mut Vec<Error>,
    ) {
        for o in objects {
            if o.kind == Kind::World {
                // chitrak-world loads and draws what is inside.
                continue;
            }
            self.prepare(&o.objects, load, room, failed, errors);
            let (name, is_font) = match (o.kind, o.set.get(&Prop::Font)) {
                (Kind::Image, _) => (&o.content, false),
                (Kind::Text, Some(Value::File(f))) => (f, true),
                _ => continue,
            };
            if failed.contains(name)
                || if is_font {
                    self.fonts.contains_key(name)
                } else {
                    self.pictures.contains_key(name)
                }
            {
                continue;
            }
            let read = load(name).map_err(|e| {
                (
                    format!("cannot be opened: {e}"),
                    "Check the name of the file".to_string(),
                )
            });
            let result = read.and_then(|data| {
                if is_font {
                    let font = Font::new(data).ok_or((
                        "is not a font this program can read".to_string(),
                        "Use a .ttf or .otf file".to_string(),
                    ))?;
                    self.fonts.insert(name.clone(), font);
                } else {
                    self.pictures
                        .insert(name.clone(), Picture::new(&data, room)?);
                }
                Ok(())
            });
            if let Err((message, fix)) = result {
                errors.push(Error::new(o.line, format!("{name} {message}"), fix));
                failed.insert(name.clone());
            }
        }
    }

    fn letters(&self, objects: &[Object], texts: &mut Texts, errors: &mut Vec<Error>) {
        for o in objects {
            self.letters(&o.objects, texts, errors);
            if o.kind != Kind::Text {
                continue;
            }
            let Some(laid) = texts.lay(&self.look(o, Moment::of_frame(0, self.scene.fps))) else {
                continue;
            };
            let missing = laid.missing(&o.content);
            if !missing.is_empty() {
                errors.push(Error::new(o.line, format!("the font of this text has no {missing}"), "Choose a font that has these letters, such as a Noto Sans font for that script"));
            } else if laid.false_bold() {
                errors.push(Error::new(
                    o.line,
                    "the font of this text does not have this weight",
                    "Use the bold file of the font, or a variable font",
                ));
            }
        }
    }

    fn look<'a>(&self, object: &'a Object, time: Moment) -> Look<'a> {
        Look {
            object,
            time,
            frame: self.scene.size.map(f64::from),
        }
    }

    fn object(&self, canvas: &mut Canvas, o: &Object, time: Moment, parent: Affine) {
        let Some(time) = shown(o, time) else { return };
        let look = self.look(o, time);
        let (opacity, scale, blur) = (
            look.number(Prop::Opacity, 1.0) as f32,
            look.number(Prop::Scale, 1.0),
            look.number(Prop::Blur, 0.0),
        );
        let hidden = canvas.watch.wordless && o.kind == Kind::Text;
        if opacity <= 0.0 || scale == 0.0 || hidden {
            return;
        }

        let laid = if o.kind == Kind::Text {
            canvas.texts.lay(&look)
        } else {
            None
        };
        let form = match (o.kind, &laid) {
            (Kind::Text, Some(laid)) => Form::Text(laid),
            (Kind::Text, None) => return,
            (Kind::Path, _) => Form::Path(BezPath::from_svg(&o.content).unwrap_or_default()),
            (Kind::Image, _) => match self.pictures.get(&o.content) {
                Some(p) => Form::Picture(p),
                None => return,
            },
            (Kind::Group, _) => Form::Group,
            (Kind::Box, _) => Form::Box,
            (Kind::Circle, _) => Form::Circle,
            // Only a world has the other kinds.
            _ => return,
        };
        let area = form.area(&look);
        let [x, y] = look.at();
        let pivot = match (look.get(Prop::Pivot), &form) {
            (Some(p), _) => Point::new(p[0], p[1]),
            (None, Form::Group) => Point::ZERO,
            (None, _) => area.center(),
        };
        let turn =
            Affine::rotate(look.number(Prop::Rotate, 0.0).to_radians()) * Affine::scale(scale);
        let transform = parent
            * Affine::translate((x, y))
            * Affine::translate(pivot.to_vec2())
            * turn
            * Affine::translate(-pivot.to_vec2());
        // Scales inside scales can grow beyond every number.
        if !transform.is_finite() {
            return;
        }

        let mask = o.objects.iter().find(|c| c.mask);
        canvas.watch.add(&look, &form, area, transform, opacity);
        if canvas.watch.found.is_some() {
            if matches!(form, Form::Group) {
                let own = canvas.watch.opacity;
                canvas.watch.opacity *= opacity;
                for child in o.objects.iter().filter(|c| !c.mask) {
                    self.object(canvas, child, time, transform);
                }
                canvas.watch.opacity = own;
            }
            return;
        }
        let layer = opacity < 1.0 || mask.is_some();
        if layer {
            canvas
                .context
                .push_layer(None, None, Some(opacity), None, None);
        }
        // A group has no size of its own, so its blur covers the whole canvas.
        let reach = (o.kind != Kind::Group).then(|| form.reach(&look, area));
        canvas.blurred(blur, transform, reach, |canvas, transform| {
            self.inside(canvas, &look, &form, area, mask, time, transform)
        });
        if layer {
            canvas.context.pop_layer();
        }
    }

    /// The object itself, without its opacity and blur.
    #[allow(clippy::too_many_arguments)]
    fn inside(
        &self,
        canvas: &mut Canvas,
        look: &Look,
        form: &Form,
        area: Rect,
        mask: Option<&Object>,
        time: Moment,
        transform: Affine,
    ) {
        let o = look.object;
        match form {
            Form::Group => {
                for child in o.objects.iter().filter(|c| !c.mask) {
                    self.object(canvas, child, time, transform);
                }
                if let Some(mask) = mask {
                    // Keeps the group only where the mask is solid.
                    canvas.context.push_layer(
                        None,
                        Some(BlendMode::new(Mix::Normal, Compose::DestIn)),
                        None,
                        None,
                        None,
                    );
                    let wordless = std::mem::take(&mut canvas.watch.wordless);
                    self.object(canvas, mask, time, transform);
                    canvas.watch.wordless = wordless;
                    canvas.context.pop_layer();
                }
            }
            Form::Picture(p) => {
                let frame =
                    RoundedRect::from_rect(area, look.number(Prop::Radius, 0.0)).to_path(FINE);
                p.draw(
                    &mut canvas.context,
                    transform,
                    fit(look, p.size(), area),
                    &frame,
                );
            }
            _ => painted(canvas, look, form, area, transform),
        }
    }
}

impl Canvas {
    /// Draws something and blurs it. `reach` is where it can be, before the transform; nothing means anywhere.
    fn blurred(
        &mut self,
        sigma: f64,
        transform: Affine,
        reach: Option<Rect>,
        draw: impl FnOnce(&mut Canvas, Affine),
    ) {
        // A wider blur leaves nothing to see in the largest frame.
        let sigma = (sigma * transform.determinant().abs().sqrt()).min(200_000.0);
        if sigma <= 0.0 {
            return draw(self, transform);
        }
        let screen = Rect::new(
            0.0,
            0.0,
            self.context.width().into(),
            self.context.height().into(),
        );
        let spread = sigma * blur::REACH + 1.0;
        let reach = reach.map_or(Rect::new(-1e9, -1e9, 1e9, 1e9), |r| {
            transform.transform_rect_bbox(r).inflate(1.0, 1.0)
        });
        // Where the result can be seen, and which part of the object that comes from.
        let shown = reach.inflate(spread, spread).intersect(screen).expand();
        if shown.is_zero_area() {
            return;
        }
        let by = blur::shrink(sigma);
        let k = f64::from(by);
        let margin = (spread / k).ceil() * k;
        let source = shown.inflate(margin, margin);
        let side = |length: f64| (length / k).ceil().min(f64::from(u16::MAX)) as u16;
        let mut small = Canvas {
            context: RenderContext::new(side(source.width()), side(source.height())),
            resources: Resources::new(),
            texts: std::mem::take(&mut self.texts),
            watch: seen::Watch {
                wordless: self.watch.wordless,
                ..Default::default()
            },
        };
        draw(
            &mut small,
            Affine::scale(1.0 / k) * Affine::translate(-source.origin().to_vec2()) * transform,
        );
        small.context.flush();
        let mut pixels = Pixmap::new(small.context.width(), small.context.height());
        small.context.render(&mut pixels, &mut small.resources);
        self.texts = small.texts;
        let done = blur::blur(
            &pixels,
            by,
            sigma,
            margin,
            [shown.width() as u16, shown.height() as u16],
        );
        self.context
            .set_transform(Affine::translate(shown.origin().to_vec2()));
        let sampler = ImageSampler::new().with_quality(ImageQuality::Low);
        self.context.set_paint(PaintType::Image(ImageBrush {
            image: ImageSource::Pixmap(Arc::new(done)),
            sampler,
        }));
        self.context.fill_rect(&(shown - shown.origin().to_vec2()));
    }
}

enum Form<'a> {
    Text(&'a Laid),
    Path(BezPath),
    Picture(&'a Picture),
    Group,
    Box,
    Circle,
}

impl Form<'_> {
    /// Where the object is, measured from its `at` point.
    fn area(&self, look: &Look) -> Rect {
        let [w, h] = match self {
            Form::Text(laid) => laid.size,
            Form::Path(p) => return p.bounding_box(),
            Form::Group => return Rect::ZERO,
            Form::Circle => [look.number(Prop::Size, 0.0); 2],
            Form::Box => look.sides().map(|s| s.unwrap_or(0.0)),
            Form::Picture(p) => {
                let [w, h] = p.size();
                match look.sides() {
                    [Some(a), Some(b)] => [a, b],
                    [Some(a), None] => [a, a * h / w],
                    [None, Some(b)] => [b * w / h, b],
                    [None, None] => [w, h],
                }
            }
        };
        let anchor = look.word(Prop::Anchor).unwrap_or(match self {
            Form::Text(_) => "left",
            Form::Circle => "center",
            _ => "top-left",
        });
        let across = if anchor.ends_with("left") {
            0.0
        } else if anchor.ends_with("right") {
            1.0
        } else {
            0.5
        };
        let down = if anchor.starts_with("top") {
            0.0
        } else if anchor.starts_with("bottom") {
            1.0
        } else {
            0.5
        };
        Rect::from_origin_size((-across * w, -down * h), (w, h))
    }

    /// Everything the object may touch: a stroke, a shadow and tall letters go past its area.
    fn reach(&self, look: &Look, area: Rect) -> Rect {
        let o = look.object;
        let mut past = if matches!(self, Form::Text(_)) {
            look.number(Prop::Size, 16.0)
        } else {
            0.0
        };
        if let Some(Value::Stroke(_, width)) = o.set.get(&Prop::Stroke) {
            // Sharp corners may stick out by four times half the width.
            past += width * 2.0;
        }
        let own = area.inflate(past, past);
        let Some(Value::Shadow(_, softness, _)) = o.set.get(&Prop::Shadow) else {
            return own;
        };
        let soft = softness / 2.0 * blur::REACH + 1.0;
        own.union((own + shadow_offset(look)).inflate(soft, soft))
    }

    fn outline(&self, look: &Look, area: Rect) -> BezPath {
        match self {
            Form::Box => RoundedRect::from_rect(area, look.number(Prop::Radius, 0.0)).to_path(FINE),
            Form::Circle => Circle::new(area.center(), area.width() / 2.0).to_path(FINE),
            Form::Path(p) => p.clone(),
            _ => BezPath::new(),
        }
    }
}

fn fit(look: &Look, [w, h]: [f64; 2], area: Rect) -> Rect {
    let (x, y) = (area.width() / w, area.height() / h);
    let scale = match look.word(Prop::Fit) {
        Some("stretch") => return area,
        Some("contain") => x.min(y),
        _ => x.max(y),
    };
    Rect::from_center_size(area.center(), (w * scale, h * scale))
}

fn shadow_offset(look: &Look) -> Vec2 {
    let Some(Value::Shadow([x, y], ..)) = look.object.set.get(&Prop::Shadow) else {
        return Vec2::ZERO;
    };
    let px = |l: &chitrak_scene::Length, side: f64| {
        if l.percent {
            l.value / 100.0 * side
        } else {
            l.value
        }
    };
    Vec2::new(px(x, look.frame[0]), px(y, look.frame[1]))
}

/// Shadow, fill and stroke of a text or shape.
fn painted(canvas: &mut Canvas, look: &Look, form: &Form, area: Rect, transform: Affine) {
    let path = form.outline(look, area);
    let o = look.object;
    if let Some(Value::Shadow(_, softness, color)) = o.set.get(&Prop::Shadow) {
        // CSS: the Gaussian's width is half of the softness.
        let place = transform * Affine::translate(shadow_offset(look));
        canvas.blurred(
            softness / 2.0,
            place,
            Some(form.reach(look, area)),
            |canvas, transform| {
                canvas.context.set_paint(Brush::Solid(solid(*color)));
                shape(canvas, form, &path, area, transform, false);
            },
        );
    }
    let plain_mask = o.mask
        && !o.set.contains_key(&Prop::Fill)
        && !o.animate.contains_key(&Prop::Fill)
        && !o.set.contains_key(&Prop::Stroke);
    if plain_mask {
        canvas.context.set_paint(Brush::Solid(AlphaColor::WHITE));
        shape(canvas, form, &path, area, transform, false);
    }
    let fill = match (o.animate.contains_key(&Prop::Fill), o.set.get(&Prop::Fill)) {
        (true, _) => look.get(Prop::Fill).map(|[r, g, b, a]| {
            let part = |v: f64| if a > 0.0 { (v / a) as f32 } else { 0.0 };
            (
                PaintType::Solid(AlphaColor::new([part(r), part(g), part(b), a as f32])),
                Affine::IDENTITY,
            )
        }),
        (_, Some(Value::Paint(p))) => Some(brush(p, area)),
        _ => None,
    };
    if let Some((paint, place)) = fill {
        // Glyphs are drawn from the corner of the text, so its paint is as well.
        let corner = if matches!(form, Form::Text(_)) {
            Affine::translate(-area.origin().to_vec2())
        } else {
            Affine::IDENTITY
        };
        canvas.context.set_paint_transform(corner * place);
        canvas.context.set_paint(paint);
        shape(canvas, form, &path, area, transform, false);
        canvas.context.reset_paint_transform();
    }
    if let Some(Value::Stroke(color, width)) = o.set.get(&Prop::Stroke) {
        let cap = match look.word(Prop::Cap) {
            Some("round") => Cap::Round,
            Some("square") => Cap::Square,
            _ => Cap::Butt,
        };
        let join = match look.word(Prop::Join) {
            Some("round") => Join::Round,
            Some("bevel") => Join::Bevel,
            _ => Join::Miter,
        };
        let mut stroke = Stroke::new(*width).with_caps(cap).with_join(join);
        if let Some(Value::Pair(dash)) = o.set.get(&Prop::Dash) {
            stroke = stroke.with_dashes(0.0, dash.map(|d| d.value));
        }
        canvas.context.set_stroke(stroke);
        canvas.context.set_paint(Brush::Solid(solid(*color)));
        shape(canvas, form, &path, area, transform, true);
    }
}

/// The largest distance between a curve and the lines it is drawn with, in
/// pixels. The drawing library alone allows 0.25, which shows on circles.
const CURVE_ERROR: f64 = 0.02;

fn curve_error(path: &BezPath, t: Affine) -> f64 {
    let [a, b, c, d, ..] = t.as_coeffs();
    let fine = CURVE_ERROR / a.hypot(b).max(c.hypot(d)).max(1e-6);
    // Shapes wider than 200,000 pixels on the screen get less, so that no curve
    // needs more than about a thousand lines.
    fine.max(limits::extent(path) * 1e-7)
}

/// The path as short lines, fine enough for where `t` places it.
fn smooth(path: &BezPath, t: Affine) -> BezPath {
    let mut out = BezPath::new();
    kurbo::flatten(path, curve_error(path, t), |e| out.push(e));
    out
}

/// The outline of a stroked path, to be filled.
fn line(path: &BezPath, style: &Stroke, t: Affine) -> BezPath {
    let edge = kurbo::stroke(
        path.iter(),
        style,
        &kurbo::StrokeOpts::default(),
        curve_error(path, t),
    );
    smooth(&edge, t)
}

/// Fills or strokes the object with the paint that is already set.
fn shape(
    canvas: &mut Canvas,
    form: &Form,
    path: &BezPath,
    area: Rect,
    transform: Affine,
    stroke: bool,
) {
    let Canvas {
        context, resources, ..
    } = canvas;
    let Form::Text(laid) = form else {
        context.set_transform(transform);
        if stroke {
            let edge = line(path, context.stroke(), transform);
            context.fill_path(&edge)
        } else {
            context.fill_path(&smooth(path, transform))
        }
        return;
    };
    context.set_transform(transform * Affine::translate(area.origin().to_vec2()));
    for glyphs in laid.glyph_runs() {
        let run = glyphs.run();
        let places = glyphs.positioned_glyphs().map(|g| Glyph {
            id: g.id,
            x: g.x,
            y: g.y,
        });
        let coords: Vec<i16> = run
            .normalized_coords()
            .iter()
            .map(|c| c.to_bits())
            .collect();
        // Hinting would make letters jump between pixels while they move.
        let builder = context
            .glyph_run(resources, run.font())
            .font_size(run.font_size())
            .hint(false)
            .normalized_coords(&coords);
        let done = if stroke {
            builder.stroke_glyphs(places)
        } else {
            builder.fill_glyphs(places)
        };
        debug_assert!(done.is_ok(), "{done:?}");
    }
}

fn solid(Color([r, g, b, a]): Color) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(r, g, b, a)
}

/// A paint for an object that fills `area`, and where the paint sits.
fn brush(paint: &Paint, area: Rect) -> (PaintType, Affine) {
    let (gradient, stops, place) = match paint {
        Paint::Solid(c) => return (PaintType::Solid(solid(*c)), Affine::IDENTITY),
        Paint::Angle(degrees, stops) => {
            // The CSS rule: the line is long enough for the corners to get the end colours.
            let (sin, cos) = degrees.to_radians().sin_cos();
            let reach = ((area.width() * sin).abs() + (area.height() * cos).abs()) / 2.0;
            let (mid, d) = (area.center(), Vec2::new(sin * reach, -cos * reach));
            (
                Gradient::new_linear(mid - d, mid + d),
                stops,
                Affine::IDENTITY,
            )
        }
        Paint::Line(ends, stops) => {
            let part = |l: chitrak_scene::Length, side: f64| {
                if l.percent {
                    l.value / 100.0 * side
                } else {
                    l.value
                }
            };
            let [a, b] =
                ends.map(|[x, y]| area.origin() + (part(x, area.width()), part(y, area.height())));
            (Gradient::new_linear(a, b), stops, Affine::IDENTITY)
        }
        Paint::Radial(stops) => {
            let place = Affine::translate(area.center().to_vec2())
                * Affine::scale_non_uniform(
                    area.width().max(1e-6) / 2.0,
                    area.height().max(1e-6) / 2.0,
                );
            (Gradient::new_radial(Point::ZERO, 1.0), stops, place)
        }
    };
    let mut gradient = gradient.with_stops(spread(stops).as_slice());
    gradient.interpolation_alpha_space = InterpolationAlphaSpace::Premultiplied;
    gradient.hue_direction = HueDirection::Shorter;
    (PaintType::Gradient(gradient), place)
}

/// Places the stops as CSS does: the first at 0%, the last at 100%, and those without a place evenly between their neighbours.
fn spread(stops: &[Stop]) -> Vec<ColorStop> {
    let last = stops.len() - 1;
    let known = |i: usize| {
        stops[i].at.or(if i == 0 {
            Some(0.0)
        } else if i == last {
            Some(100.0)
        } else {
            None
        })
    };
    let place = |i: usize| {
        known(i).unwrap_or_else(|| {
            let before = (0..i).rev().find(|j| known(*j).is_some()).unwrap_or(0);
            let after = (i..=last).find(|j| known(*j).is_some()).unwrap_or(last);
            let (a, b) = (known(before).unwrap_or(0.0), known(after).unwrap_or(100.0));
            a + (b - a) * (i - before) as f64 / (after - before) as f64
        })
    };
    stops
        .iter()
        .enumerate()
        .map(|(i, s)| ColorStop {
            offset: (place(i) / 100.0) as f32,
            color: solid(s.color).into(),
        })
        .collect()
}

/// The time since the object appeared, or `None` while it is not shown.
fn shown(o: &Object, time: Moment) -> Option<Moment> {
    let at = |p| match o.set.get(&p) {
        Some(Value::Time(t)) => Some(*t),
        _ => None,
    };
    if at(Prop::End).is_some_and(|end| !time.before(end)) {
        return None;
    }
    match at(Prop::Start) {
        Some(start) if time.before(start) => None,
        Some(start) => Some(time.minus(start)),
        None => Some(time),
    }
}
